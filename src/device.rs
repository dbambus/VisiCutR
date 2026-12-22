//! Configured LTT iLaser 4000 installations. Other cutter drivers are not
//! supported; imports from VisiCut settings keep only LTT devices.
use crate::project::MachineSettings;
use crate::{i18n::tr, tr};
use serde::{Deserialize, Serialize};
use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

/// Why a device or device list is invalid or cannot be read.
#[derive(Debug)]
pub enum DeviceError {
    NameMissing,
    /// The device (by name) has no hostname or port.
    Address(String),
    Machine {
        device: String,
        error: crate::project::ProjectError,
    },
    CameraRefresh(String),
    CameraPointCount(String),
    CameraPoints(String),
    UnknownVersion,
    NoDevice,
    SelectedMissing,
    Duplicate(String),
    Damaged {
        path: std::path::PathBuf,
        error: serde_json::Error,
    },
    Io(std::io::Error),
    Json(serde_json::Error),
    Xml(roxmltree::Error),
    Svg(crate::svg::SvgError),
    InvalidValue(String),
    NotVisiCutDevice,
    NoCutter,
    /// Another driver (its class, or "unknown").
    UnsupportedDriver(Option<String>),
    /// Machine geometry that differs from the LTT iLaser 4000.
    Geometry {
        name: String,
        value: f64,
        expected: f64,
    },
    InvalidShift,
    ShiftCount,
    InvalidPort,
    NotText,
    Zip(zip::result::ZipError),
    Utf8(std::string::FromUtf8Error),
    Import(crate::import::ImportError),
    NoDevicesInArchive,
    /// No LTT device in the archive; the files skipped.
    NoLttInArchive(Vec<String>),
    Download(crate::camera::CameraError),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::NameMissing => tr("Gerätename fehlt").to_string(),
            Self::Address(device) => tr!(
                "{device}: Hostname und Port müssen gesetzt sein",
                device = device
            ),
            Self::Machine { device, error } => format!("{device}: {error}"),
            Self::CameraRefresh(device) => tr!(
                "{device}: Kamera-Aktualisierung muss 0 (aus) oder {min} ms bis 1 h sein",
                device = device,
                min = MIN_CAMERA_REFRESH_MS
            ),
            Self::CameraPointCount(device) => tr!(
                "{device}: Kamerakalibrierung benötigt 2 oder mindestens 4 Punktpaare",
                device = device
            ),
            Self::CameraPoints(device) => tr!(
                "{device}: Kamerapunkte müssen endlich sein",
                device = device
            ),
            Self::UnknownVersion => tr("Unbekannte Version der Geräteliste").to_string(),
            Self::NoDevice => tr("Mindestens ein Lasercutter muss eingerichtet sein").to_string(),
            Self::SelectedMissing => tr("Ausgewählter Lasercutter existiert nicht").to_string(),
            Self::Duplicate(name) => {
                tr!("Gerätename „{name}“ ist doppelt vorhanden", name = name)
            }
            Self::Damaged { path, error } => tr!(
                "Geräteliste {path} ist beschädigt: {error}",
                path = path.display(),
                error = error
            ),
            Self::Io(error) => error.to_string(),
            Self::Json(error) => error.to_string(),
            Self::Xml(error) => error.to_string(),
            Self::Svg(error) => error.to_string(),
            Self::InvalidValue(name) => tr!("Ungültiger Wert für {name}", name = name),
            Self::NotVisiCutDevice => tr("Keine VisiCut-Gerätedatei").to_string(),
            Self::NoCutter => tr("Gerätedatei ohne Lasercutter").to_string(),
            Self::UnsupportedDriver(driver) => tr!(
                "Nur der LTT iLaser 4000 wird unterstützt (Treiber: {driver})",
                driver = driver.as_deref().unwrap_or(tr("unbekannt"))
            ),
            Self::Geometry {
                name,
                value,
                expected,
            } => tr!(
                "{name} = {value} weicht vom LTT iLaser 4000 ab ({expected}); nicht unterstützt",
                name = name,
                value = value,
                expected = expected
            ),
            Self::InvalidShift => tr("Ungültiger Wert in engraveShiftList").to_string(),
            Self::ShiftCount => {
                tr("engraveShiftList braucht zehn Werte (10 % … 100 %)").to_string()
            }
            Self::InvalidPort => tr("Ungültiger Port").to_string(),
            Self::NotText => tr("Datei ist kein Text").to_string(),
            Self::Zip(error) => error.to_string(),
            Self::Utf8(error) => error.to_string(),
            Self::Import(error) => error.to_string(),
            Self::NoDevicesInArchive => tr("Archiv enthält keine VisiCut-Geräte").to_string(),
            Self::NoLttInArchive(skipped) => tr!(
                "Archiv enthält keinen LTT iLaser 4000 (übersprungen: {skipped})",
                skipped = skipped.join(", ")
            ),
            Self::Download(error) => error.to_string(),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for DeviceError {}

impl From<std::io::Error> for DeviceError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<crate::svg::SvgError> for DeviceError {
    fn from(error: crate::svg::SvgError) -> Self {
        Self::Svg(error)
    }
}

impl From<zip::result::ZipError> for DeviceError {
    fn from(error: zip::result::ZipError) -> Self {
        Self::Zip(error)
    }
}

impl From<crate::import::ImportError> for DeviceError {
    fn from(error: crate::import::ImportError) -> Self {
        Self::Import(error)
    }
}

impl From<crate::camera::CameraError> for DeviceError {
    fn from(error: crate::camera::CameraError) -> Self {
        Self::Download(error)
    }
}

impl From<DeviceError> for String {
    fn from(error: DeviceError) -> Self {
        error.to_string()
    }
}

const LTT_CLASS: &str = "de.thomas_oster.liblasercut.drivers.LaserToolsTechnicsCutter";
const STORE_FILE: &str = "devices.json";
/// Shortest pause between camera pictures (VisiCut's default `cameraTiming`).
pub const MIN_CAMERA_REFRESH_MS: u32 = 50;

/// Pause between two camera pictures of new devices and when the automatic
/// refresh is switched on.
pub const AUTO_CAMERA_REFRESH_MS: u32 = 1000;

/// Camera correspondences as in VisiCut: bed positions in mm and the pixel
/// positions where the markers appear in the camera image.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraCalibration {
    pub reference_points: Vec<[f64; 2]>,
    pub view_points: Vec<[f64; 2]>,
    /// Bed positions (mm) of the fiducial markers seen while calibrating;
    /// later pictures are re-aligned on them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marker_points: Vec<[f64; 2]>,
    /// Radial lens distortion of the camera; view points are distorted
    /// pixels, the homography works on undistorted ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens: Option<Lens>,
    /// Width and height (px) of the pictures the view points were taken in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_size: Option<[u32; 2]>,
}

impl CameraCalibration {
    /// Picture size the view points belong to: stored since the camera
    /// change to v3, before that the lens centre (always the picture centre)
    /// tells it; unknown for calibrations without lens (e.g. from VisiCut).
    pub fn calibrated_size(&self) -> Option<[u32; 2]> {
        self.picture_size.or_else(|| {
            let c = self.lens.as_ref()?.center;
            let size = [(c[0] * 2.0).round(), (c[1] * 2.0).round()];
            (size.iter().all(|v| *v >= 1.0 && *v <= u32::MAX as f64))
                .then(|| size.map(|v| v as u32))
        })
    }
}

/// Radial lens distortion (Brown model without tangential terms) in camera
/// pixels: `undistorted = center + d · (1 + k1·r² + k2·r⁴)` with `d` the
/// offset of the distorted pixel from `center` and `r = |d| / focal`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lens {
    /// Lens profile the values started from („rpi-v3“, „generic“; ältere Kalibrierungen „rpi-v2“).
    pub profile: String,
    pub center: [f64; 2],
    pub focal: f64,
    pub k1: f64,
    pub k2: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LaserDevice {
    pub name: String,
    pub description: String,
    pub hostname: String,
    pub port: u16,
    pub rotary_axis: bool,
    /// Checklist shown after sending, e.g. focus and air assist. The LTT
    /// protocol has no commands for them; they are set at the machine.
    pub job_sent_text: String,
    pub camera_url: String,
    /// Optional HTTP authentication for the camera URL (VisiCut `URLUser`,
    /// `URLPassword`); sent only when both are set. The password is stored
    /// in `devices.json`, which only the user may read (mode 0600 on Linux
    /// and macOS; on Windows the profile folder is private), and is left
    /// out of exports.
    pub camera_user: String,
    pub camera_password: String,
    /// Pause in ms between two camera pictures while the picture is shown
    /// (VisiCut `cameraTiming`); 0: only when shown and on request. Lists
    /// from before this field stay at 0.
    #[serde(default)]
    pub camera_refresh_ms: u32,
    pub camera_calibration: Option<CameraCalibration>,
    /// Bed positions (mm) of the fiducial markers on the frame, kept apart
    /// from the calibration: they do not depend on the camera, so after a
    /// camera change they place the calibration crosses in the new picture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub camera_markers: Vec<[f64; 2]>,
    /// Coordinates are shown from the bottom left corner of the bed (VisiCut
    /// `originBottomLeft`): rulers and Y count upwards. Display only; the
    /// job output does not change.
    pub origin_bottom_left: bool,
    /// Engrave shift table, curve acceleration and contour start dwell.
    pub machine: MachineSettings,
}

impl Default for LaserDevice {
    fn default() -> Self {
        Self {
            name: "LTT iLaser 4000".into(),
            description: String::new(),
            hostname: "lasercutter2".into(),
            port: 9100,
            rotary_axis: false,
            job_sent_text: String::new(),
            camera_url: String::new(),
            camera_user: String::new(),
            camera_password: String::new(),
            camera_refresh_ms: AUTO_CAMERA_REFRESH_MS,
            camera_calibration: None,
            camera_markers: Vec::new(),
            origin_bottom_left: false,
            machine: MachineSettings::default(),
        }
    }
}

impl LaserDevice {
    /// The FAU FabLab configuration shipped with VisiCut settings, with the
    /// current camera (Raspberry Pi Camera v3) and its calibration.
    pub fn fau() -> Self {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Camera {
            camera_url: String,
            camera_calibration: CameraCalibration,
            camera_markers: Vec<[f64; 2]>,
        }
        let mut device = from_visicut_xml(include_str!("../reference/FAU-LTT-iLaser-4000.xml"))
            .expect("mitgeliefertes FAU-Gerät ist lesbar");
        let camera: Camera = serde_json::from_str(include_str!("../resources/fau-camera.json"))
            .expect("mitgelieferte FAU-Kamera ist lesbar");
        device.description = "FAU FabLab".into();
        device.camera_url = camera.camera_url;
        device.camera_calibration = Some(camera.camera_calibration);
        device.camera_markers = camera.camera_markers;
        device
    }

    pub fn validate(&self) -> Result<(), DeviceError> {
        if self.name.trim().is_empty() {
            return Err(DeviceError::NameMissing);
        }
        if self.hostname.trim().is_empty() || self.port == 0 {
            return Err(DeviceError::Address(self.name.clone()));
        }
        self.machine
            .validate()
            .map_err(|error| DeviceError::Machine {
                device: self.name.clone(),
                error,
            })?;
        if self.camera_refresh_ms != 0
            && !(MIN_CAMERA_REFRESH_MS..=3_600_000).contains(&self.camera_refresh_ms)
        {
            return Err(DeviceError::CameraRefresh(self.name.clone()));
        }
        if let Some(c) = &self.camera_calibration {
            if c.reference_points.len() != c.view_points.len()
                || !(c.reference_points.len() == 2 || c.reference_points.len() >= 4)
            {
                return Err(DeviceError::CameraPointCount(self.name.clone()));
            }
            let finite = |p: &[f64; 2]| p.iter().all(|v| v.is_finite());
            if !c.reference_points.iter().chain(&c.view_points).all(finite) {
                return Err(DeviceError::CameraPoints(self.name.clone()));
            }
        }
        if !self
            .camera_markers
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite()))
        {
            return Err(DeviceError::CameraPoints(self.name.clone()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceStore {
    pub format_version: u32,
    pub devices: Vec<LaserDevice>,
    pub selected: usize,
}

impl Default for DeviceStore {
    fn default() -> Self {
        Self {
            format_version: 1,
            devices: vec![LaserDevice::fau()],
            selected: 0,
        }
    }
}

impl DeviceStore {
    pub fn validate(&self) -> Result<(), DeviceError> {
        if self.format_version != 1 {
            return Err(DeviceError::UnknownVersion);
        }
        if self.devices.is_empty() {
            return Err(DeviceError::NoDevice);
        }
        if self.selected >= self.devices.len() {
            return Err(DeviceError::SelectedMissing);
        }
        for (i, device) in self.devices.iter().enumerate() {
            device.validate()?;
            if self.devices[..i].iter().any(|d| d.name == device.name) {
                return Err(DeviceError::Duplicate(device.name.clone()));
            }
        }
        Ok(())
    }

    /// Adds devices, renaming duplicates as VisiCut does for copies.
    pub fn merge(&mut self, devices: Vec<LaserDevice>) -> usize {
        let count = devices.len();
        for mut device in devices {
            let base = device.name.clone();
            let mut n = 2;
            while self.devices.iter().any(|d| d.name == device.name) {
                device.name = format!("{base} ({n})");
                n += 1;
            }
            self.devices.push(device);
        }
        count
    }

    /// Geräte eines FabLabs: ersetzt gleichnamige, die übrigen kommen ans
    /// Ende. Liefert, wie viele ersetzt wurden.
    pub fn replace(&mut self, devices: Vec<LaserDevice>) -> usize {
        let mut replaced = 0;
        for device in devices {
            match self.devices.iter_mut().find(|d| d.name == device.name) {
                Some(existing) => {
                    *existing = keep_local(existing, device);
                    replaced += 1;
                }
                None => self.devices.push(device),
            }
        }
        replaced
    }

    /// Backup of an unreadable device list (`devices.json.bak`), so that the
    /// next save does not overwrite it; `None` if there is nothing to keep.
    pub fn backup_damaged(dir: &Path) -> Option<PathBuf> {
        let path = dir.join(STORE_FILE);
        let backup = dir.join(format!("{STORE_FILE}.bak"));
        std::fs::copy(&path, &backup).ok().map(|_| backup)
    }

    /// Kopie des Geräts `index` unter einem freien Namen am Ende der Liste;
    /// liefert ihre Position.
    pub fn duplicate(&mut self, index: usize) -> usize {
        self.merge(vec![self.devices[index].clone()]);
        self.devices.len() - 1
    }

    /// Entfernt das Gerät `index`, solange danach noch eines bleibt. Das aktive
    /// Gerät bleibt dasselbe; war es das entfernte, wird das davor aktiv.
    /// Liefert die Position, die danach in der Liste gewählt ist.
    pub fn remove(&mut self, index: usize) -> Option<usize> {
        if self.devices.len() < 2 || index >= self.devices.len() {
            return None;
        }
        self.devices.remove(index);
        if self.selected >= index && self.selected > 0 {
            self.selected -= 1;
        }
        Some(index.min(self.devices.len() - 1))
    }

    pub fn load(dir: &Path) -> Result<Self, DeviceError> {
        let path = dir.join(STORE_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let source = std::fs::read_to_string(&path)?;
        // Lists of older versions were readable by everyone (camera passwords).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(&path)
                && meta.permissions().mode() & 0o077 != 0
            {
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
        }
        let store: Self =
            serde_json::from_str(&source).map_err(|error| DeviceError::Damaged { path, error })?;
        store.validate()?;
        Ok(store)
    }

    /// The same list without camera passwords (for exports).
    pub fn without_passwords(&self) -> Self {
        let mut store = self.clone();
        for device in &mut store.devices {
            device.camera_password.clear();
        }
        store
    }

    pub fn save(&self, dir: &Path) -> Result<(), DeviceError> {
        self.validate()?;
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(DeviceError::Json)?;
        // Readable only by the user (camera passwords).
        Ok(crate::atomic::write(
            &dir.join(STORE_FILE),
            json.as_bytes(),
            true,
        )?)
    }
}

/// A FabLab device replacing a local one of the same name. What exports
/// leave out or only this computer knows stays: camera login (same camera
/// host), camera calibration and an own engrave shift calibration.
fn keep_local(local: &LaserDevice, mut incoming: LaserDevice) -> LaserDevice {
    let host = |url: &str| {
        let rest = url.trim().split_once("://").map_or(url, |(_, rest)| rest);
        rest.split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    if incoming.camera_password.is_empty()
        && incoming.camera_user.is_empty()
        && host(&incoming.camera_url) == host(&local.camera_url)
    {
        incoming.camera_user = local.camera_user.clone();
        incoming.camera_password = local.camera_password.clone();
    }
    // The own calibration belongs to this camera; the archive's only fills a gap.
    if local.camera_calibration.is_some() {
        incoming.camera_calibration = local.camera_calibration.clone();
    }
    if incoming.camera_markers.is_empty() {
        incoming.camera_markers = local.camera_markers.clone();
    }
    let default_shift = MachineSettings::default().engrave_shift;
    if incoming.machine.engrave_shift == default_shift {
        incoming.machine.engrave_shift = local.machine.engrave_shift;
    }
    incoming
}

/// Per-user settings directory; `VISICUTR_CONFIG_DIR` overrides it (tests).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VISICUTR_CONFIG_DIR") {
        return dir.into();
    }
    let (base, name, _) = config_location();
    base.join(name)
}

/// Ordner der Einstellungen, ihr Name und der Name vor der Umbenennung von
/// VisiCutRust in VisiCutR.
fn config_location() -> (PathBuf, &'static str, &'static str) {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") {
        (
            home().join("Library/Application Support"),
            "VisiCutR",
            "VisiCutRust",
        )
    } else if cfg!(windows) {
        (
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()),
            "VisiCutR",
            "VisiCutRust",
        )
    } else {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".config"));
        (base, "visicutr", "visicut-rust")
    }
}

/// Übernimmt beim ersten Start nach der Umbenennung den Einstellungsordner
/// von VisiCutRust (Geräte, Materialien, Zwischenstände). Liefert alten und
/// neuen Ordner, wenn er verschoben wurde.
pub fn migrate_legacy_config() -> Option<(PathBuf, PathBuf)> {
    if std::env::var_os("VISICUTR_CONFIG_DIR").is_some() {
        return None;
    }
    let (base, name, legacy) = config_location();
    move_legacy(&base.join(legacy), &base.join(name))
}

fn move_legacy(old: &Path, new: &Path) -> Option<(PathBuf, PathBuf)> {
    if new.exists() || !old.is_dir() {
        return None;
    }
    std::fs::rename(old, new).ok()?;
    Some((old.to_owned(), new.to_owned()))
}

fn child<'a>(node: roxmltree::Node<'a, 'a>, name: &str) -> Option<roxmltree::Node<'a, 'a>> {
    node.children().find(|n| n.has_tag_name(name))
}

fn text(node: roxmltree::Node, name: &str) -> Option<String> {
    child(node, name).map(|n| n.text().unwrap_or_default().to_string())
}

fn number(node: roxmltree::Node, name: &str) -> Result<Option<f64>, DeviceError> {
    text(node, name)
        .map(|t| {
            t.trim()
                .parse()
                .map_err(|_| DeviceError::InvalidValue(name.into()))
        })
        .transpose()
}

fn points(node: Option<roxmltree::Node>) -> Result<Vec<[f64; 2]>, DeviceError> {
    let Some(node) = node else {
        return Ok(Vec::new());
    };
    node.children()
        .filter(|n| n.is_element())
        // XStream omits fields that are 0.0, e.g. a marker at x = 0.
        .map(|p| {
            Ok([
                number(p, "x")?.unwrap_or(0.0),
                number(p, "y")?.unwrap_or(0.0),
            ])
        })
        .collect()
}

/// Reads a VisiCut `LaserDevice` XML file. Only LTT iLaser 4000 devices with the
/// machine geometry of the Rust driver are accepted.
pub fn from_visicut_xml(source: &str) -> Result<LaserDevice, DeviceError> {
    crate::svg::check_nesting(source)?;
    let doc = roxmltree::Document::parse(source).map_err(DeviceError::Xml)?;
    let root = doc.root_element();
    if !root.has_tag_name("laserDevice") {
        return Err(DeviceError::NotVisiCutDevice);
    }
    let cutter = child(root, "laserCutter").ok_or(DeviceError::NoCutter)?;
    if cutter.attribute("class") != Some(LTT_CLASS) {
        return Err(DeviceError::UnsupportedDriver(
            cutter.attribute("class").map(str::to_string),
        ));
    }
    for (name, expected) in [
        ("bedWidth", 1000.0),
        ("bedHeight", 600.0),
        ("maxDPI", 4000.0),
    ] {
        if let Some(value) = number(cutter, name)?
            && (value - expected).abs() > 0.01
        {
            return Err(DeviceError::Geometry {
                name: name.into(),
                value,
                expected,
            });
        }
    }
    let defaults = LaserDevice::default();
    let camera_calibration = match child(root, "cameraHomography") {
        Some(h) => Some(CameraCalibration {
            reference_points: points(child(h, "referencePoints"))?,
            view_points: points(child(h, "viewPoints"))?,
            marker_points: Vec::new(),
            lens: None,
            picture_size: None,
        }),
        None => None,
    };
    let mut machine = MachineSettings::default();
    if let Some(list) = child(cutter, "engraveShiftList") {
        let values = list
            .children()
            .filter(|n| n.is_element())
            .map(|n| {
                n.text()
                    .unwrap_or_default()
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| DeviceError::InvalidShift)
            })
            .collect::<Result<Vec<_>, _>>()?;
        machine.engrave_shift = values.try_into().map_err(|_| DeviceError::ShiftCount)?;
    }
    if text(cutter, "useTangentCurves").as_deref() != Some("false")
        && let Some(value) = number(cutter, "tangentCurveMaxAcceleration")?
    {
        machine.curve_acceleration_mm_s2 = value;
    }
    let device = LaserDevice {
        name: text(root, "name")
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(defaults.name),
        description: text(root, "description").unwrap_or_default(),
        hostname: text(cutter, "hostname").unwrap_or(defaults.hostname),
        port: match text(cutter, "port") {
            Some(p) => p.trim().parse().map_err(|_| DeviceError::InvalidPort)?,
            None => defaults.port,
        },
        rotary_axis: text(cutter, "rotaryAxisSupported").as_deref() == Some("true"),
        job_sent_text: text(root, "jobSentText").unwrap_or_default(),
        camera_url: text(root, "cameraURL").unwrap_or_default(),
        camera_user: text(root, "URLUser").unwrap_or_default(),
        camera_password: text(root, "URLPassword").unwrap_or_default(),
        // VisiCut refreshes every 50 ms at 0; here the usual pause applies.
        camera_refresh_ms: match number(root, "cameraTiming")? {
            Some(ms) if ms > 0.0 => (ms.round() as u32).max(MIN_CAMERA_REFRESH_MS),
            _ => defaults.camera_refresh_ms,
        },
        camera_calibration,
        camera_markers: Vec::new(),
        origin_bottom_left: text(root, "originBottomLeft").as_deref() == Some("true"),
        machine,
    };
    device.validate()?;
    Ok(device)
}

/// Imports LTT devices from a VisiCut device XML, a `.vcsettings`/GitHub
/// settings archive, or a VisiCutR device export (JSON).
pub fn import_bytes(bytes: &[u8]) -> Result<Vec<LaserDevice>, DeviceError> {
    let mut devices = import_unchecked(bytes)?;
    // The camera is only fetched over HTTP; a path from someone else's
    // settings would be opened as a file (on Windows a UNC share).
    for device in &mut devices {
        let url = device.camera_url.trim();
        if !url.is_empty() && !url.starts_with("http://") && !url.starts_with("https://") {
            device.camera_url.clear();
        }
    }
    Ok(devices)
}

fn import_unchecked(bytes: &[u8]) -> Result<Vec<LaserDevice>, DeviceError> {
    if bytes.starts_with(b"PK") {
        return import_archive(bytes);
    }
    let source = std::str::from_utf8(bytes).map_err(|_| DeviceError::NotText)?;
    if source.trim_start().starts_with('{') {
        let store: DeviceStore = serde_json::from_str(source).map_err(DeviceError::Json)?;
        store.validate()?;
        return Ok(store.devices);
    }
    Ok(vec![from_visicut_xml(source)?])
}

fn import_archive(bytes: &[u8]) -> Result<Vec<LaserDevice>, DeviceError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut devices = Vec::new();
    let mut skipped = Vec::new();
    let mut budget = crate::import::ZipBudget::new(50 * 1024 * 1024);
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let name = file.name()?.to_string();
        // Settings archives keep devices in devices/, GitHub adds a top folder.
        let in_devices = name.split('/').rev().nth(1) == Some("devices");
        if !in_devices || !name.ends_with(".xml") || file.size() > 5 * 1024 * 1024 {
            continue;
        }
        let Some(source) = budget.read(&mut file, 5 * 1024 * 1024)? else {
            continue;
        };
        let source = String::from_utf8(source).map_err(DeviceError::Utf8)?;
        match from_visicut_xml(&source) {
            Ok(device) => devices.push(device),
            Err(_) => skipped.push(name.rsplit('/').next().unwrap_or(&name).to_string()),
        }
    }
    if devices.is_empty() {
        return Err(if skipped.is_empty() {
            DeviceError::NoDevicesInArchive
        } else {
            DeviceError::NoLttInArchive(skipped)
        });
    }
    Ok(devices)
}

/// Writes the devices for sharing; camera passwords stay out. Returns
/// whether a password was left out.
pub fn export(path: &Path, devices: &[LaserDevice]) -> Result<bool, DeviceError> {
    let store = DeviceStore {
        format_version: 1,
        devices: devices.to_vec(),
        selected: 0,
    };
    store.validate()?;
    let omitted = devices.iter().any(|d| !d.camera_password.is_empty());
    let json =
        serde_json::to_string_pretty(&store.without_passwords()).map_err(DeviceError::Json)?;
    std::fs::write(path, json)?;
    Ok(omitted)
}

/// Lab settings published for VisiCut (LabSettings.java). Only LTT devices
/// in these archives can be imported.
pub const LAB_SETTINGS: &[(&str, &str)] = &[
    (
        "France, Chemillé en Anjou : FabLab le Boc@l",
        "https://github.com/bocal-chemille/Visicut/raw/master/config_laser_bocal.vcsettings",
    ),
    (
        "France, Le Mans: HAUM Hackerspace",
        "https://github.com/haum/visicut-settings/archive/master.zip",
    ),
    (
        "France, Roche aux Fées: FabLabs La Fabrique",
        "https://github.com/LaFabrique35/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Aachen: FabLab RWTH Aachen",
        "https://github.com/renebohne/zing6030-visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Berlin: Fab Lab Berlin",
        "https://github.com/FabLabBerlin/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Berlin: xHain Hack+Makespace",
        "https://github.com/xHain-hackspace/visicut-settings/raw/refs/heads/main/master.zip",
    ),
    (
        "Germany, Dresden: Konglomerat e.V.",
        "https://github.com/konglomerat/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Dresden: Makerspace Dresden",
        "https://github.com/Makerspace-Dresden/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Erlangen: FAU FabLab",
        "https://github.com/fau-fablab/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Erlangen: ZAM",
        "https://github.com/zam-haus/visicut-settings/archive/refs/heads/main.zip",
    ),
    (
        "Germany, Gunzenhausen: FabLab Altmühlfranken",
        "https://git.fablab-altmuehlfranken.de/fablab/visicut-settings/archive/main.zip",
    ),
    (
        "Germany, Hamburg: Fab Lab Fabulous St. Pauli",
        "https://github.com/Fab-Lab-Fabulous-St-Pauli/visicut-settings/archive/main.zip",
    ),
    (
        "Germany, Heidelberg: Heidelberg Makerspace",
        "https://github.com/heidelberg-makerspace/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Karlsruhe: SPE Innovationswerkstatt",
        "https://github.com/spe-khe/visicut_settings/archive/main.zip",
    ),
    (
        "Germany, Nuremberg: Fab lab Region Nürnberg e.V.",
        "https://github.com/fablabnbg/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Paderborn: FabLab Paderborn e.V.",
        "https://github.com/fablab-paderborn/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Reutlingen: INNOPORT / MakeRTreff",
        "https://github.com/InnoportReutlingen/VisiCut-Settings/archive/main.zip",
    ),
    (
        "Germany, Veitsbronn: FabLab Landkreis Fürth e.V.",
        "https://github.com/falafue/visicut-settings/archive/master.zip",
    ),
    (
        "Germany, Ansbach: FabLab Ansbach e.V.",
        "https://github.com/FabLab-Ansbach/visicut-settings/archive/main.zip",
    ),
    (
        "India, Bangalore: Makerspace BLR",
        "https://github.com/pallavagarwal07/Makerspace-BLR-Visicut-Settings/archive/master.zip",
    ),
    (
        "Netherlands, Amersfoort: FabLab",
        "https://github.com/Fablab-Amersfoort/visicut-settings/archive/master.zip",
    ),
    (
        "Netherlands, Enschede: TkkrLab",
        "https://github.com/TkkrLab/visicut-settings/archive/master.zip",
    ),
    (
        "United Kingdom, Leeds: Hackspace",
        "https://github.com/leedshackspace/visicut-settings/archive/master.zip",
    ),
    (
        "United Kingdom, Manchester: HacMan",
        "https://github.com/HACManchester/visicut-settings/archive/master.zip",
    ),
    (
        "United States, Seattle: Fremont Hangar",
        "https://github.com/hghile/visicut-settings/archive/master.zip",
    ),
    (
        "United States, Seattle: SLU Makerspace",
        "https://github.com/hghile/visicut-settings-slu/archive/master.zip",
    ),
];

pub fn download(url: &str) -> Result<Vec<LaserDevice>, DeviceError> {
    import_bytes(&crate::camera::fetch(url, 50 * 1024 * 1024)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_lists_are_kept_and_old_ones_made_private() {
        let dir = std::env::temp_dir().join(format!("visicutr-devbak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(STORE_FILE), "{\"unknown\": 1}").unwrap();
        assert!(DeviceStore::load(&dir).is_err());
        let backup = DeviceStore::backup_damaged(&dir).unwrap();
        assert_eq!(std::fs::read(backup).unwrap(), b"{\"unknown\": 1}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            DeviceStore::default().save(&dir).unwrap();
            let path = dir.join(STORE_FILE);
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            DeviceStore::load(&dir).unwrap();
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn fablab_devices_keep_what_only_this_computer_knows() {
        let mut local = LaserDevice::fau();
        local.camera_user = "laser".into();
        local.camera_password = "geheim".into();
        local.machine.engrave_shift[0] += 3.0;
        // An own calibration, while the FabLab file brings its homography.
        let calibration = local.camera_calibration.as_mut().unwrap();
        calibration.view_points[0][0] += 5.0;
        calibration.picture_size = Some([4608, 2592]);
        let mut store = DeviceStore {
            devices: vec![local.clone()],
            ..DeviceStore::default()
        };
        let mut incoming = LaserDevice::fau();
        assert!(incoming.camera_calibration.is_some());
        incoming.hostname = "neu".into();
        assert_eq!(store.replace(vec![incoming]), 1);
        let merged = &store.devices[0];
        assert_eq!(merged.hostname, "neu");
        assert_eq!(merged.camera_password, "geheim");
        assert_eq!(merged.camera_calibration, local.camera_calibration);
        assert_eq!(merged.machine.engrave_shift, local.machine.engrave_shift);
        // Another camera host does not get the login.
        let mut other = LaserDevice::fau();
        other.camera_url = "http://192.0.2.9/image".into();
        store.replace(vec![other]);
        assert!(store.devices[0].camera_password.is_empty());
    }

    #[test]
    fn imported_devices_keep_only_http_camera_urls() {
        let mut store = DeviceStore::default();
        store.devices[0].camera_url = r"\\attacker.example\s\a.jpg".into();
        let json = serde_json::to_vec(&store).unwrap();
        assert!(import_bytes(&json).unwrap()[0].camera_url.is_empty());
        store.devices[0].camera_url = "https://cam.example/image".into();
        let json = serde_json::to_vec(&store).unwrap();
        assert_eq!(
            import_bytes(&json).unwrap()[0].camera_url,
            "https://cam.example/image"
        );
    }

    #[test]
    fn legacy_settings_folder_moves_once() {
        let base = std::env::temp_dir().join(format!("visicutr-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("VisiCutRust"), base.join("VisiCutR"));
        std::fs::create_dir_all(old.join("cache")).unwrap();
        std::fs::write(old.join("devices.json"), "{}").unwrap();
        assert_eq!(move_legacy(&old, &new), Some((old.clone(), new.clone())));
        assert!(new.join("devices.json").exists() && new.join("cache").is_dir() && !old.exists());
        // Ein vorhandener neuer Ordner wird nie überschrieben.
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(move_legacy(&old, &new), None);
        assert!(old.exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn camera_login_and_refresh_come_from_visicut_and_stay_out_of_exports() {
        let xml = include_str!("../reference/FAU-LTT-iLaser-4000.xml")
            .replace("<cameraTiming>0</cameraTiming>", "<cameraTiming>500</cameraTiming><URLUser>laser</URLUser><URLPassword>geheim</URLPassword>");
        let device = from_visicut_xml(&xml).unwrap();
        assert_eq!(
            (device.camera_user.as_str(), device.camera_password.as_str()),
            ("laser", "geheim")
        );
        assert_eq!(device.camera_refresh_ms, 500);
        // VisiCut's 0 (every 50 ms) becomes the default pause.
        assert_eq!(LaserDevice::fau().camera_refresh_ms, AUTO_CAMERA_REFRESH_MS);
        // Switched off stays off.
        let mut off = device.clone();
        off.camera_refresh_ms = 0;
        let text = serde_json::to_string(&off).unwrap();
        assert_eq!(serde_json::from_str::<LaserDevice>(&text).unwrap(), off);
        let path = std::env::temp_dir().join(format!(
            "visicutr-devices-{}.vcrdevices",
            std::process::id()
        ));
        assert!(export(&path, std::slice::from_ref(&device)).unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(!text.contains("geheim") && text.contains("laser"));
        let mut invalid = device.clone();
        invalid.camera_refresh_ms = 10;
        assert!(invalid.validate().is_err());
        // Older device lists without the fields still load.
        let mut value = serde_json::to_value(LaserDevice::default()).unwrap();
        for key in ["camera_user", "camera_password", "camera_refresh_ms"] {
            value.as_object_mut().unwrap().remove(key);
        }
        let old: LaserDevice = serde_json::from_value(value).unwrap();
        assert_eq!(old.camera_refresh_ms, 0);
    }

    #[test]
    fn fau_reference_device_is_imported_with_camera_and_rotary() {
        let device = LaserDevice::fau();
        assert_eq!(device.name, "LTT iLaser 4000");
        assert_eq!(
            (device.hostname.as_str(), device.port),
            ("lasercutter2", 9100)
        );
        assert!(device.rotary_axis);
        assert!(device.job_sent_text.contains("Autofokus"));
        assert_eq!(
            device.camera_url,
            "http://lasercam.lab.fablab.uni-erlangen.de:8080/?action=snapshot"
        );
        device.validate().unwrap();
        let calibration = device.camera_calibration.unwrap();
        assert_eq!(calibration.reference_points.len(), 13);
        assert_eq!(calibration.picture_size, Some([4608, 2592]));
        assert_eq!(calibration.lens.unwrap().profile, "rpi-v3");
        assert_eq!(device.camera_markers, calibration.marker_points);
        // The VisiCut file itself still carries the old camera.
        let visicut =
            from_visicut_xml(include_str!("../reference/FAU-LTT-iLaser-4000.xml")).unwrap();
        assert_eq!(visicut.camera_url, "https://marvin.fablab.fau.de/image");
        let calibration = visicut.camera_calibration.unwrap();
        assert_eq!(calibration.reference_points.len(), 6);
        assert_eq!(calibration.reference_points[0], [200.0, 120.0]);
        assert_eq!(calibration.view_points[1], [1994.0, 1759.0]);
    }

    #[test]
    fn machine_settings_come_from_the_visicut_driver() {
        let device = LaserDevice::fau();
        assert_eq!(device.machine, MachineSettings::default());
        assert_eq!(device.machine.engrave_shift[9], -23.0);
        let xml = include_str!("../reference/FAU-LTT-iLaser-4000.xml")
            .replace("<int>-23</int>", "<int>-11</int>")
            .replace(
                "<tangentCurveMaxAcceleration>2000.0",
                "<tangentCurveMaxAcceleration>981.0",
            );
        let device = from_visicut_xml(&xml).unwrap();
        assert_eq!(device.machine.engrave_shift[9], -11.0);
        assert_eq!(device.machine.curve_acceleration_mm_s2, 981.0);
        let short = xml.replace("<int>-11</int>", "");
        assert!(matches!(
            from_visicut_xml(&short),
            Err(DeviceError::ShiftCount)
        ));
        let mut bad = LaserDevice::fau();
        bad.machine.curve_acceleration_mm_s2 = 100.0;
        assert!(matches!(
            bad.validate(),
            Err(DeviceError::Machine {
                error: crate::project::ProjectError::CurveAcceleration,
                ..
            })
        ));
    }

    #[test]
    fn rejects_other_drivers_and_geometry() {
        let xml = include_str!("../reference/FAU-LTT-iLaser-4000.xml");
        let epilog = xml.replace(LTT_CLASS, "de.thomas_oster.liblasercut.drivers.EpilogZing");
        assert!(matches!(
            from_visicut_xml(&epilog),
            Err(DeviceError::UnsupportedDriver(Some(_)))
        ));
        let wide = xml.replace("<bedWidth>1000.0</bedWidth>", "<bedWidth>1200.0</bedWidth>");
        assert!(matches!(
            from_visicut_xml(&wide),
            Err(DeviceError::Geometry { name, .. }) if name == "bedWidth"
        ));
    }

    #[test]
    fn archive_import_keeps_only_ltt_devices() {
        use std::io::Write;
        let xml = include_str!("../reference/FAU-LTT-iLaser-4000.xml");
        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("visicut-settings-master/devices/LTT.xml", options)
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.start_file("visicut-settings-master/devices/Epilog.xml", options)
                .unwrap();
            zip.write_all(xml.replace(LTT_CLASS, "Other").as_bytes())
                .unwrap();
            zip.start_file("visicut-settings-master/materials/LTT.xml", options)
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let devices = import_bytes(&bytes).unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].hostname, "lasercutter2");
    }

    #[test]
    fn store_roundtrip_merge_and_validation() {
        let dir = std::env::temp_dir().join(format!("visicut-devices-{}", std::process::id()));
        let mut store = DeviceStore::load(&dir).unwrap();
        assert_eq!(store.devices.len(), 1);
        assert_eq!(store.merge(vec![LaserDevice::fau()]), 1);
        assert_eq!(store.devices[1].name, "LTT iLaser 4000 (2)");
        store.selected = 1;
        store.devices[1].camera_password = "geheim".into();
        store.save(&dir).unwrap();
        assert_eq!(DeviceStore::load(&dir).unwrap(), store);
        // Camera passwords: readable only by the user.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(STORE_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(
            std::fs::read_dir(&dir).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp"))
        );
        let export = dir.join("export.json");
        // Exports leave the camera passwords out.
        export_and_reimport(&export, &store.without_passwords().devices);
        store.devices[1].name = store.devices[0].name.clone();
        assert!(matches!(store.save(&dir), Err(DeviceError::Duplicate(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_and_remove_keep_names_and_active_device() {
        let named = |name: &str| LaserDevice {
            name: name.into(),
            ..LaserDevice::fau()
        };
        let mut store = DeviceStore {
            devices: vec![named("A"), named("B"), named("C")],
            selected: 1,
            ..DeviceStore::default()
        };
        // Kopien bekommen freie Namen und landen am Ende.
        assert_eq!(store.duplicate(0), 3);
        assert_eq!(store.duplicate(0), 4);
        let names: Vec<_> = store.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "A (2)", "A (3)"]);
        assert_eq!(store.devices[3].hostname, store.devices[0].hostname);
        // Ein Gerät vor dem aktiven: das aktive (B) rückt nach.
        assert_eq!(store.remove(0), Some(0));
        assert_eq!(
            (store.selected, store.devices[store.selected].name.as_str()),
            (0, "B")
        );
        // Das letzte dahinter: das aktive bleibt, die Auswahl rückt auf das
        // neue letzte.
        assert_eq!(store.remove(3), Some(2));
        assert_eq!(store.devices[store.selected].name, "B");
        // Das aktive selbst: das davor wird aktiv, an Position 0 das nächste.
        assert_eq!(store.remove(0), Some(0));
        assert_eq!((store.selected, store.devices[0].name.as_str()), (0, "C"));
        // Das letzte in der Liste: die Auswahl rückt auf das neue letzte.
        assert_eq!(store.remove(1), Some(0));
        // Das einzige Gerät bleibt; ungültige Positionen ändern nichts.
        assert_eq!(store.remove(0), None);
        assert_eq!(store.remove(5), None);
        assert_eq!(store.devices.len(), 1);
    }

    fn export_and_reimport(path: &Path, devices: &[LaserDevice]) {
        export(path, devices).unwrap();
        assert_eq!(
            import_bytes(&std::fs::read(path).unwrap()).unwrap(),
            devices
        );
    }
}

#[cfg(test)]
mod network_tests {
    /// Needs internet access: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn downloads_fau_lab_settings() {
        let devices = super::download(
            super::LAB_SETTINGS
                .iter()
                .find(|l| l.0.contains("FAU"))
                .unwrap()
                .1,
        )
        .unwrap();
        assert!(
            devices.iter().any(|d| d.hostname == "lasercutter2"),
            "{devices:?}"
        );
    }
}
