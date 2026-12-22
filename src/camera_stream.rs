//! MJPEG streams (`multipart/x-mixed-replace`, e.g. mjpg-streamer's
//! `?action=stream`): one connection stays open and delivers picture after
//! picture. Only the newest one is projected onto the bed, so the display
//! does not fall behind the camera.
use crate::camera::{self, CameraError};
use crate::device::LaserDevice;
use image::RgbaImage;
use std::{
    io::{self, BufRead, BufReader, Read},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Largest accepted picture in bytes.
pub(crate) const MAX_PICTURE: u64 = 30 * 1024 * 1024;
/// Largest accepted header of one picture in bytes.
const MAX_HEADER: usize = 64 * 1024;
/// A connection lives this long and is then renewed; this also ends a thread
/// waiting for a camera that vanished without closing the connection.
const CONNECTION: Duration = Duration::from_secs(60);
/// Pause before a closed connection is renewed.
const RECONNECT: Duration = Duration::from_millis(500);
/// Without a new picture for this long the stream counts as broken.
const STALLED: Duration = Duration::from_secs(10);
/// So many unreadable pictures in a row end the stream.
const MAX_UNREADABLE: u32 = 10;

/// Whether the camera URL names mjpg-streamer's stream. Other streams are
/// only recognised by their answer.
pub fn is_stream_url(url: &str) -> bool {
    url.to_ascii_lowercase().contains("action=stream")
}

/// Boundary of a multipart answer (empty if it names none); `None` for a
/// single picture.
pub(crate) fn boundary(content_type: &str) -> Option<String> {
    let mut parts = content_type.split(';').map(str::trim);
    let kind = parts.next()?.to_ascii_lowercase();
    if !kind.starts_with("multipart/") {
        return None;
    }
    let name = parts
        .filter_map(|p| p.split_once('='))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case("boundary"))
        .map_or("", |(_, value)| value.trim().trim_matches('"'));
    // Some cameras already put the leading dashes into the name.
    Some(name.trim_start_matches('-').to_string())
}

/// Splits a multipart answer into its pictures.
pub(crate) struct Frames<R> {
    input: BufReader<R>,
    boundary: String,
    limit: u64,
    /// The boundary before the next picture was already read.
    at_header: bool,
}

impl<R: Read> Frames<R> {
    pub(crate) fn new(input: R, boundary: String, limit: u64) -> Self {
        Self {
            input: BufReader::new(input),
            boundary,
            limit,
            at_header: false,
        }
    }

    /// The next line with its line end, at most `limit` bytes of it.
    fn line(&mut self, limit: u64) -> io::Result<Vec<u8>> {
        let mut line = Vec::new();
        if (&mut self.input).take(limit).read_until(b'\n', &mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line)
    }

    fn is_boundary(&self, line: &[u8]) -> bool {
        let dashes = line.iter().take_while(|b| **b == b'-').count();
        dashes >= 2 && line[dashes..].starts_with(self.boundary.as_bytes())
    }

    /// Reads the next picture (still encoded).
    pub(crate) fn next_frame(&mut self) -> io::Result<Vec<u8>> {
        let too_large = || io::Error::new(io::ErrorKind::InvalidData, "MJPEG: > limit");
        loop {
            let mut header = 0;
            let mut header_line = |frames: &mut Self| {
                let line = frames.line(MAX_HEADER as u64)?;
                header += line.len();
                if header > MAX_HEADER {
                    return Err(too_large());
                }
                Ok(line)
            };
            while !self.at_header {
                let line = header_line(self)?;
                self.at_header = self.is_boundary(&line);
            }
            let mut length = None;
            loop {
                let line = header_line(self)?;
                let line = String::from_utf8_lossy(&line);
                if line.trim().is_empty() {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.trim().eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse::<u64>().ok();
                }
            }
            self.at_header = false;
            let picture = match length {
                Some(length) if length > self.limit => return Err(too_large()),
                Some(length) => {
                    let mut picture = vec![0; length as usize];
                    self.input.read_exact(&mut picture)?;
                    picture
                }
                None => self.until_boundary()?,
            };
            if !picture.is_empty() {
                return Ok(picture);
            }
        }
    }

    /// A picture without stated length ends at the next boundary.
    fn until_boundary(&mut self) -> io::Result<Vec<u8>> {
        let mut picture = Vec::new();
        loop {
            let left = (self.limit + 1).saturating_sub(picture.len() as u64);
            if left == 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "MJPEG: > limit"));
            }
            let line = self.line(left)?;
            if self.is_boundary(&line) {
                self.at_header = true;
                for end in [b'\n', b'\r'] {
                    if picture.last() == Some(&end) {
                        picture.pop();
                    }
                }
                return Ok(picture);
            }
            picture.extend_from_slice(&line);
        }
    }
}

struct State {
    stop: bool,
    /// Newest picture of the camera, still encoded.
    received: Option<Vec<u8>>,
    received_at: Instant,
    /// Projected picture until it is taken.
    ready: Option<RgbaImage>,
    failed: Option<CameraError>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits at most `time`; `true` when the stream was stopped meanwhile.
    fn stopped_within(&self, time: Duration) -> bool {
        self.changed
            .wait_timeout_while(self.lock(), time, |state| !state.stop)
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .stop
    }

    fn fail(&self, error: CameraError) {
        let mut state = self.lock();
        state.failed.get_or_insert(error);
        state.stop = true;
        self.changed.notify_all();
    }
}

/// A running camera stream; dropping it ends it.
pub struct Stream {
    shared: Arc<Shared>,
    projector: JoinHandle<()>,
}

impl Stream {
    /// Opens the stream of `device` and projects its pictures onto the bed.
    /// Two pictures are at least `pause` apart; `notify` is called whenever [`Stream::take`] has something new.
    pub fn start(
        device: LaserDevice,
        bed_mm: [f64; 2],
        pause: Duration,
        notify: impl Fn() + Clone + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                stop: false,
                received: None,
                received_at: Instant::now(),
                ready: None,
                failed: None,
            }),
            changed: Condvar::new(),
        });
        let (camera, target, wake) = (device.clone(), shared.clone(), notify.clone());
        std::thread::spawn(move || {
            if let Err(error) = receive(&camera, &target) {
                target.fail(error);
                wake();
            }
        });
        let target = shared.clone();
        let projector = std::thread::spawn(move || {
            if let Err(error) = project(&device, bed_mm, pause, &target, &notify) {
                target.fail(error);
                notify();
            }
        });
        Self { shared, projector }
    }

    /// The next picture, projected onto the bed, or why the stream ended;
    /// `None` while there is nothing new.
    pub fn take(&self) -> Option<Result<RgbaImage, CameraError>> {
        let mut state = self.shared.lock();
        if let Some(picture) = state.ready.take() {
            self.shared.changed.notify_all();
            return Some(Ok(picture));
        }
        if let Some(error) = state.failed.take() {
            return Some(Err(error));
        }
        (state.received_at.elapsed() > STALLED || self.projector.is_finished())
            .then_some(Err(CameraError::StreamEnded))
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.changed.notify_all();
    }
}

/// Keeps the newest picture of the camera in `shared` until it is stopped.
/// A connection that delivered pictures is renewed when it ends.
fn receive(device: &LaserDevice, shared: &Shared) -> Result<(), CameraError> {
    loop {
        let mut frames = camera::open_stream(device, CONNECTION)?;
        let mut any = false;
        loop {
            match frames.next_frame() {
                Ok(picture) => {
                    any = true;
                    let mut state = shared.lock();
                    if state.stop {
                        return Ok(());
                    }
                    state.received = Some(picture);
                    state.received_at = Instant::now();
                    shared.changed.notify_all();
                }
                Err(_) if any => break,
                Err(error) => return Err(CameraError::Io(error)),
            }
        }
        if shared.stopped_within(RECONNECT) {
            return Ok(());
        }
    }
}

/// Projects the newest picture whenever the last one was taken.
fn project(
    device: &LaserDevice,
    [width, height]: [f64; 2],
    pause: Duration,
    shared: &Shared,
    notify: &impl Fn(),
) -> Result<(), CameraError> {
    let mut unreadable = 0;
    loop {
        let picture = {
            let mut state = shared
                .changed
                .wait_while(shared.lock(), |s| {
                    !s.stop && (s.received.is_none() || s.ready.is_some())
                })
                .unwrap_or_else(PoisonError::into_inner);
            if state.stop {
                return Ok(());
            }
            state.received.take().unwrap_or_default()
        };
        let started = Instant::now();
        match camera::decode(&picture).and_then(|p| camera::on_bed(device, &p, width, height)) {
            Ok(picture) => {
                unreadable = 0;
                shared.lock().ready = Some(picture);
                notify();
            }
            // A single damaged picture is skipped.
            Err(CameraError::Unreadable(_) | CameraError::Io(_)) if unreadable < MAX_UNREADABLE => {
                unreadable += 1;
            }
            Err(error) => return Err(error),
        }
        if shared.stopped_within(pause.saturating_sub(started.elapsed())) {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::CameraCalibration;
    use std::io::Write;

    #[test]
    fn boundary_is_read_from_the_content_type() {
        assert_eq!(boundary("image/jpeg"), None);
        let name = |text| boundary(text).unwrap();
        assert_eq!(
            name("multipart/x-mixed-replace;boundary=boundarydonotcross"),
            "boundarydonotcross"
        );
        assert_eq!(
            name("Multipart/X-Mixed-Replace; Boundary=\"--frame\""),
            "frame"
        );
        assert_eq!(name("multipart/x-mixed-replace"), "");
    }

    #[test]
    fn frames_with_and_without_length_are_split() {
        let data = b"\r\n--b\r\nContent-Type: image/jpeg\r\ncontent-length: 7\r\n\r\na\n--b\r\n\
            \r\n--b\r\nContent-Type: image/jpeg\r\n\r\nx\r\n-y\n\r\n--b\r\n\r\nz\r\n--b--\r\n";
        let mut frames = Frames::new(&data[..], "b".into(), 100);
        // The stated length counts, even if the picture contains a boundary.
        assert_eq!(frames.next_frame().unwrap(), b"a\n--b\r\n");
        assert_eq!(frames.next_frame().unwrap(), b"x\r\n-y\n");
        assert_eq!(frames.next_frame().unwrap(), b"z");
        assert_eq!(
            frames.next_frame().unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn oversized_frames_are_refused() {
        for data in [
            &b"--b\r\nContent-Length: 99999999999\r\n\r\n"[..],
            &b"--b\r\n\r\n0123456789\n0123456789\r\n--b\r\n"[..],
        ] {
            let mut frames = Frames::new(data, "b".into(), 15);
            assert_eq!(
                frames.next_frame().unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        let endless = io::repeat(b'x');
        assert!(Frames::new(endless, "b".into(), 15).next_frame().is_err());
    }

    /// Camera whose n-th connection sends `pictures[n]` and is then closed.
    fn server(pictures: Vec<Vec<Vec<u8>>>) -> (LaserDevice, JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let points = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]];
        let device = LaserDevice {
            camera_url: format!("http://{}/?action=stream", listener.local_addr().unwrap()),
            camera_calibration: Some(CameraCalibration {
                reference_points: points.clone(),
                view_points: points,
                ..Default::default()
            }),
            ..Default::default()
        };
        let thread = std::thread::spawn(move || {
            for pictures in pictures {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while request.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                write!(
                    stream,
                    "HTTP/1.0 200 OK\r\nContent-Type: multipart/x-mixed-replace;boundary=b\r\n\r\n--b\r\n"
                )
                .unwrap();
                for picture in pictures {
                    let head = format!("Content-Length: {}\r\n\r\n", picture.len());
                    let part = [head.as_bytes(), &picture, b"\r\n--b\r\n"].concat();
                    // The client may hang up once it has its picture.
                    if stream.write_all(&part).is_err() {
                        break;
                    }
                }
            }
        });
        (device, thread)
    }

    fn picture(gray: u8) -> Vec<u8> {
        camera::encode_png(&RgbaImage::from_pixel(
            100,
            60,
            image::Rgba([gray, gray, gray, 255]),
        ))
        .unwrap()
    }

    fn wait(stream: &Stream) -> Result<RgbaImage, CameraError> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if let Some(result) = stream.take() {
                return result;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("kein Bild");
    }

    #[test]
    fn a_stream_url_delivers_its_first_picture_like_a_snapshot() {
        let (device, server) = server(vec![vec![picture(10), picture(20)]]);
        let (image, live) = camera::background_image(&device, 100.0, 60.0).unwrap();
        assert!(live);
        assert_eq!(image.get_pixel(50, 30).0[0], 10);
        server.join().unwrap();
    }

    #[test]
    fn stream_shows_the_newest_picture_and_renews_the_connection() {
        let damaged = b"kein Bild".to_vec();
        let (device, server) = server(vec![
            vec![picture(10), damaged, picture(30)],
            vec![picture(40)],
        ]);
        let stream = Stream::start(device, [100.0, 60.0], Duration::ZERO, || {});
        let mut seen = Vec::new();
        while seen.last() != Some(&40) {
            seen.push(wait(&stream).unwrap().get_pixel(50, 30).0[0]);
        }
        assert!(seen.contains(&30), "{seen:?}");
        server.join().unwrap();
        // The camera is gone: renewing fails and says so.
        assert!(matches!(wait(&stream), Err(CameraError::Http { .. })));
    }

    #[test]
    fn a_wrong_picture_size_ends_the_stream() {
        let (mut device, server) = server(vec![vec![picture(10)]]);
        device.camera_calibration.as_mut().unwrap().picture_size = Some([200, 120]);
        let stream = Stream::start(device, [100.0, 60.0], Duration::ZERO, || {});
        assert!(matches!(
            wait(&stream),
            Err(CameraError::PictureSize { .. })
        ));
        server.join().unwrap();
    }
}
