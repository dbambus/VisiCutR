// Protocol port from LibLaserCut LaserToolsTechnicsCutter, LGPL-3.0-or-later.
// Original driver: Maximilian Gaukler; portions by Thomas Oster.
// Provenance and deliberate limitations: ../../docs/LTT-Protokoll.md.
mod error;
mod order;
mod vector;

pub use error::LttError;

use crate::{
    geometry,
    i18n::tr,
    project::{CutOrder, MachineSettings, Operation, ParameterSet, Project},
    raster::{Raster, RasterSettings},
    timeline::{MotionKind, Program, Timeline},
    tr,
};
use resvg::{tiny_skia, usvg};
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

const MACHINE_DPI: f64 = 4000.0;
const RASTER_DPI: f64 = 500.0;
const BED_HEIGHT: f64 = 600.0;
const BED_WIDTH: f64 = 1000.0;
/// The LTT homes at the top right corner of the bed while job coordinates
/// count from the top left; every job starts there.
pub const HOME_MM: [f64; 2] = [BED_WIDTH, 0.0];
/// Cutting speed at 100 % (FAU device profile, nominalCuttingSpeed).
const NOMINAL_CUT_SPEED: f64 = 338.677;
/// Full engrave speed relative to full cutting speed, only for the time
/// estimate. The controller divides the vector speed by `vspeedfactor` = 6
/// (iLaser 4000 configuration) and not the raster speed; the Java driver
/// estimated 6.4.
const ENGRAVE_SPEED_FACTOR: f64 = 6.0;

fn raw(mm: f64) -> u32 {
    (mm * MACHINE_DPI / 25.4).round() as u32
}
fn px(mm: f64) -> i32 {
    (mm * RASTER_DPI / 25.4) as i32
}
fn word(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_be_bytes());
}
fn dword(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_be_bytes());
}

// Rotary engraving: steps per full turn, an approximation in LibLaserCut.
const ROTARY_STEPS_PER_REVOLUTION: f64 = 6400.0;
/// Highest raw Y of the XY bed (Java `yMax`, truncated like its int cast).
const MAX_RAW_Y: i32 = (BED_HEIGHT * MACHINE_DPI / 25.4) as i32;
/// Java limits the rotary axis to 100 revolutions.
const MAX_ROTARY_STEPS: i32 = 100 * ROTARY_STEPS_PER_REVOLUTION as i32;

/// Device Y axis of a job. XY jobs count from the bottom edge of the bed;
/// rotary jobs use the cylinder rotation, counted from the top, unmirrored.
#[derive(Clone, Copy)]
struct Axis {
    rotary_radius_mm: Option<f64>,
}

impl Axis {
    fn of(project: &Project) -> Self {
        Self {
            rotary_radius_mm: project
                .rotary_axis
                .then_some(project.rotary_diameter_mm as f64 / 2.0),
        }
    }
    #[cfg(test)]
    fn xy() -> Self {
        Self {
            rotary_radius_mm: None,
        }
    }
    fn rotary(radius_mm: f64, mm: f64) -> i32 {
        (mm / (radius_mm * 2.0 * std::f64::consts::PI) * ROTARY_STEPS_PER_REVOLUTION).round() as i32
    }
    /// Java prescalingY: vector Y is scaled by this factor while planning
    /// speeds, so one acceleration limit fits both axes on the rotary axis.
    fn prescale(self) -> f64 {
        match self.rotary_radius_mm {
            Some(r) => (Self::rotary(r, 254.0) as f64 / 40000.0).abs(),
            None => 1.0,
        }
    }
    /// Absolute position of a (prescaled) 500-DPI coordinate.
    fn absolute_scaled(self, y: i32, scale: f64) -> i32 {
        let y = y as f64 / scale;
        match self.rotary_radius_mm {
            Some(r) => Self::rotary(r, y * 25.4 / RASTER_DPI),
            None => MAX_RAW_Y - (y * 8.0).round() as i32,
        }
    }
    /// Relative move by `dy` (prescaled) 500-DPI rows.
    fn relative_scaled(self, dy: i32, scale: f64) -> i32 {
        let dy = dy as f64 / scale;
        match self.rotary_radius_mm {
            Some(r) => Self::rotary(r, dy * 25.4 / RASTER_DPI),
            None => -(dy * 8.0).round() as i32,
        }
    }
    /// Absolute position of raster row `y` in pixels of `pitch` machine
    /// steps; with pitch 8 (500 DPI) the same as
    /// `absolute_scaled(y, 1.0)`.
    fn absolute_raster(self, y: i32, pitch: i32) -> i32 {
        match self.rotary_radius_mm {
            Some(r) => Self::rotary(r, y as f64 * 25.4 / (MACHINE_DPI / pitch as f64)),
            None => MAX_RAW_Y - y * pitch,
        }
    }
    /// [`Self::absolute_raster`] as sent, or `None` for a row outside the
    /// axis: like Java `yPxToDeviceCoordinate`, which asserts `y >= 0` and
    /// `yRaw <= yMax`.
    fn raster_row(self, y: i32, pitch: i32) -> Option<u32> {
        let rows = y.checked_mul(pitch)?;
        if y < 0 || (self.rotary_radius_mm.is_none() && rows > MAX_RAW_Y) {
            return None;
        }
        let raw = self.absolute_raster(y, pitch);
        if self.rotary_radius_mm.is_some() && raw > MAX_ROTARY_STEPS {
            return None;
        }
        u32::try_from(raw).ok()
    }
    #[cfg(test)]
    fn relative(self, dy: i32) -> i32 {
        self.relative_scaled(dy, 1.0)
    }
    /// Unmirrored bounding-box coordinate in mm.
    fn bounding(self, mm: f64) -> u32 {
        match self.rotary_radius_mm {
            Some(r) => Self::rotary(r, mm.max(0.0)).clamp(0, MAX_ROTARY_STEPS) as u32,
            None => raw(mm.clamp(0.0, BED_HEIGHT)),
        }
    }
}

#[cfg(test)]
fn pair(out: &mut Vec<u8>, axis: Axis, x: i32, y: i32) {
    raster_pair(out, axis, x, y, 8).unwrap();
}

/// Start of a raster line given in pixels of `pitch` machine steps; rows
/// outside the bed are refused instead of wrapping around.
fn raster_pair(out: &mut Vec<u8>, axis: Axis, x: i32, y: i32, pitch: i32) -> Result<(), LttError> {
    let x = x
        .checked_mul(pitch)
        .and_then(|x| u32::try_from(x).ok())
        .filter(|x| *x <= raw(BED_WIDTH));
    match (x, axis.raster_row(y, pitch)) {
        (Some(x), Some(y)) => {
            dword(out, x);
            dword(out, y);
            Ok(())
        }
        _ => Err(LttError::TooCloseToEdge),
    }
}

#[derive(Clone, serde::Serialize)]
pub struct PreparedStep {
    pub operation: Operation,
    pub name: String,
    pub description: String,
    pub estimated_seconds: f64,
    pub power_percent: f32,
    pub speed_percent: f32,
    pub passes: u32,
    pub parameter_sets: usize,
}

#[derive(Clone, serde::Serialize)]
pub struct OutputJob {
    pub name: String,
    pub operation: Operation,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct PreparedJob {
    pub jobs: Vec<OutputJob>,
    pub description: String,
    pub estimated_seconds: f64,
    pub preview_png: Vec<u8>,
    pub steps: Vec<PreparedStep>,
    pub timeline: Timeline,
    /// Instructions the operator must follow at the machine.
    pub warnings: Vec<String>,
}

/// Objects of one processing step with its parameter sets.
struct Part {
    operation: Operation,
    svg: String,
    raster: RasterSettings,
    sets: Vec<ParameterSet>,
    /// Extra engrave shift in pixels (test pattern).
    shift_px: i32,
    /// Index of the project part (see `Project::part_view`) it comes from.
    source: usize,
    /// Cut or mark only the boundary of the covered area (`useOutline`).
    outline: bool,
}

impl Part {
    /// Vector paths in mm: the contours, or with `outline` the boundary of
    /// the area the objects cover.
    fn vector_paths(&self, source: &Project) -> Result<Vec<geometry::Contour>, LttError> {
        let paths = if self.outline {
            geometry::outline_contours(source)?
        } else {
            geometry::contours(source)?
        };
        Ok(paths)
    }
}

/// Area of the bed the preview image covers (all parts), in mm.
#[derive(Clone, Copy)]
struct Frame {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

fn overscan(operation: Operation, speed_percent: f32) -> f32 {
    if operation.is_raster() {
        3.5_f32.max(35.0 * (speed_percent / 100.0).powi(2))
    } else {
        0.0
    }
}

/// Every project part on its own (shared settings plus that part), in list
/// order, and the objects of each processing step; their steps are merged
/// into one LTT job per operation.
fn collect_parts(project: &Project) -> Result<(Vec<Project>, Vec<Part>), LttError> {
    let (views, parts) = assigned_parts(project)?;
    if parts.is_empty() {
        return Err(LttError::NothingSelected);
    }
    Ok((views, parts))
}

/// Like [`collect_parts`], but nothing to process is no error.
fn assigned_parts(project: &Project) -> Result<(Vec<Project>, Vec<Part>), LttError> {
    let views: Vec<Project> = project
        .all_parts()
        .iter()
        .map(|part| project.part_view(part))
        .collect();
    let mut parts = Vec::new();
    for (source, view) in views.iter().enumerate() {
        view.validate().map_err(|error| {
            if views.len() > 1 {
                LttError::InvalidPart {
                    part: view.part_name.clone(),
                    error,
                }
            } else {
                LttError::Project(error)
            }
        })?;
        if view.steps.is_empty() {
            parts.push(Part {
                operation: view.operation,
                svg: view.svg.clone(),
                raster: view.raster,
                sets: vec![ParameterSet {
                    power_percent: view.power_percent,
                    speed_percent: view.speed_percent,
                    passes: view.passes,
                }],
                shift_px: 0,
                source,
                outline: false,
            });
        } else {
            let selections = crate::mapping::resolve(view)?;
            for (step, selected) in view.steps.iter().zip(selections) {
                if selected.is_empty() {
                    continue;
                }
                parts.push(Part {
                    operation: step.operation,
                    svg: crate::selection::filter(&view.svg, &selected)?,
                    raster: step.raster,
                    sets: step.parameters(),
                    shift_px: step.engrave_shift_px,
                    source,
                    outline: step.outline && !step.operation.is_raster(),
                });
            }
        }
    }
    Ok((views, parts))
}

/// The objects in the colours of their processing without preparing the
/// job: cut and mark as outlines, engravings as drawn (what the raster
/// burns). Objects no rule selects are dashed in grey, they are not lasered.
/// Shown on the canvas while assigning; covers `Project::bounds`
/// like `preview_png`.
pub fn processing_preview(project: &Project) -> Result<Vec<u8>, LttError> {
    processing_preview_sized(project, 1600.0, 2.0)
}

/// Wie `processing_preview`, aber mit der längeren Bildseite `max_px`. Bei
/// Anzeige nahe der Bildpunktgröße bleiben auch dünne Linien sichtbar, statt
/// beim starken Verkleinern der Textur zu Punkten zu zerfallen.
pub fn processing_preview_sized(
    project: &Project,
    max_px: f32,
    min_line_px: f32,
) -> Result<Vec<u8>, LttError> {
    let (views, parts) = assigned_parts(project)?;
    let unmatched: Vec<Vec<usize>> = views.iter().map(crate::mapping::unmatched).collect();
    if parts.is_empty() && unmatched.iter().all(Vec::is_empty) {
        return Err(LttError::NothingSelected);
    }
    let [x, y, width, height] = project.bounds();
    let frame = Frame {
        x,
        y,
        width,
        height,
    };
    let scale = max_px / frame.width.max(frame.height);
    let mut preview = tiny_skia::Pixmap::new(
        (frame.width * scale).ceil().max(1.0) as u32,
        (frame.height * scale).ceil().max(1.0) as u32,
    )
    .ok_or(LttError::PreviewFailed)?;
    // Not lasered: below everything else.
    for (view, objects) in views.iter().zip(&unmatched) {
        if objects.is_empty() {
            continue;
        }
        let mut source = view.clone();
        source.steps.clear();
        source.ignore_filters.clear();
        source.svg = crate::selection::filter(&view.svg, objects)?;
        match geometry::contours(&source) {
            Ok(paths) => draw_contours(
                &mut preview,
                frame,
                &paths,
                UNMATCHED,
                (0.35 * scale).max(min_line_px),
                Some(3.0 * min_line_px.max(1.0)),
            ),
            // Pictures and effects have no contours.
            Err(_) => draw_area(&mut preview, frame, &source, UNMATCHED_AREA)?,
        }
    }
    // Areas first, outlines on top.
    let ordered = parts
        .iter()
        .filter(|p| p.operation.is_raster())
        .chain(parts.iter().filter(|p| !p.operation.is_raster()));
    for part in ordered {
        let mut source = views[part.source].clone();
        source.steps.clear();
        source.svg = part.svg.clone();
        if part.operation.is_raster() {
            draw_area(
                &mut preview,
                frame,
                &source,
                operation_color(part.operation),
            )?;
        } else {
            // Kräftig genug, um auch auf einer Gravurfläche erkennbar zu sein.
            draw_contours(
                &mut preview,
                frame,
                &part.vector_paths(&source)?,
                operation_color(part.operation),
                (0.35 * scale).max(min_line_px),
                None,
            );
        }
    }
    preview
        .encode_png()
        .map_err(|e| LttError::PreviewEncoding(e.to_string()))
}

/// What an engraving would burn, tinted in the operation colour: the darker
/// a pixel, the more opaque.
fn draw_area(
    preview: &mut tiny_skia::Pixmap,
    frame: Frame,
    source: &Project,
    color: [u8; 3],
) -> Result<(), LttError> {
    let tree = usvg::Tree::from_str(&source.svg, &crate::svg::options())?;
    let size = tree.size();
    let sx = preview.width() as f32 / frame.width;
    let sy = preview.height() as f32 / frame.height;
    // Canvas units → mm on the bed → preview pixels.
    let transform = tiny_skia::Transform::from_row(
        source.width_mm / size.width() * sx,
        0.0,
        0.0,
        source.height_mm / size.height() * sy,
        (source.x_mm - frame.x) * sx,
        (source.y_mm - frame.y) * sy,
    );
    let mut layer =
        tiny_skia::Pixmap::new(preview.width(), preview.height()).ok_or(LttError::PreviewFailed)?;
    resvg::render(&tree, transform, &mut layer.as_mut());
    for pixel in layer.data_mut().chunks_exact_mut(4) {
        let a = u32::from(pixel[3]);
        if a == 0 {
            continue;
        }
        // Premultiplied: unpremultiply for the brightness.
        let luma =
            (299 * u32::from(pixel[0]) + 587 * u32::from(pixel[1]) + 114 * u32::from(pixel[2]))
                / 1000
                * 255
                / a;
        let alpha = a * (255 - luma.min(255)) / 255;
        pixel.copy_from_slice(&[
            (u32::from(color[0]) * alpha / 255) as u8,
            (u32::from(color[1]) * alpha / 255) as u8,
            (u32::from(color[2]) * alpha / 255) as u8,
            alpha as u8,
        ]);
    }
    preview.draw_pixmap(
        0,
        0,
        layer.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        tiny_skia::Transform::identity(),
        None,
    );
    Ok(())
}

/// Name eines Verfahrens in Meldungen.
fn operation_name(operation: Operation) -> &'static str {
    match operation {
        Operation::Cut => tr("Schneiden"),
        Operation::Engrave => tr("Gravieren"),
        Operation::Engrave3d => tr("3D-Gravur"),
        Operation::Mark => tr("Markieren"),
    }
}

/// Vor Vorschau, Export und Senden: Ohne gewähltes Material fehlen die
/// Laserparameter; die Meldung sagt das statt einer Leistungsgrenze.
pub fn require_material(project: &Project) -> Result<(), LttError> {
    if project.material.trim().is_empty() {
        return Err(LttError::MaterialMissing);
    }
    Ok(())
}

pub fn prepare(project: &Project) -> Result<PreparedJob, LttError> {
    prepare_with(project, false)
}

/// Like `prepare`; with `single_job` all operations go into one LTT job
/// (one file, one transfer) instead of one per operation.
pub fn prepare_with(project: &Project, single_job: bool) -> Result<PreparedJob, LttError> {
    project.validate()?;
    let frame = job_frame(project)?;
    let (views, parts) = collect_parts(project)?;
    let mut jobs = Vec::new();
    let mut total_bytes: usize = 0;
    let scale = 1600.0 / frame.width.max(frame.height);
    let mut preview = tiny_skia::Pixmap::new(
        (frame.width * scale).ceil().max(1.0) as u32,
        (frame.height * scale).ceil().max(1.0) as u32,
    )
    .ok_or(LttError::PreviewFailed)?;
    let mut steps = Vec::new();
    let mut timeline = Timeline::default();
    let mut warnings = job_warnings(project, &views, &parts, frame);
    for group in job_groups(&parts, single_job) {
        let mut job = JobOutput {
            body: Vec::new(),
            state: DeviceState::new(project),
            preview: &mut preview,
            frame,
            timeline: &mut timeline,
            warnings: &mut warnings,
        };
        let Some(output) = write_job(&mut job, project, &views, &group, single_job, &mut steps)?
        else {
            // Everything of this job lies past the bed edge.
            continue;
        };
        total_bytes = total_bytes.saturating_add(output.bytes.len());
        if total_bytes > 256 * 1024 * 1024 {
            return Err(LttError::OrderTooLarge);
        }
        jobs.push(output);
    }
    if jobs.is_empty() {
        return Err(LttError::NothingSelected);
    }
    Ok(PreparedJob {
        jobs,
        description: steps
            .iter()
            .map(|s| s.description.as_str())
            .collect::<Vec<_>>()
            .join(" · "),
        estimated_seconds: timeline.duration_seconds,
        preview_png: preview
            .encode_png()
            .map_err(|e| LttError::PreviewEncoding(e.to_string()))?,
        steps,
        timeline,
        warnings,
    })
}

/// Bed checks and the area of the bed the job covers.
fn job_frame(project: &Project) -> Result<Frame, LttError> {
    if (project.bed_width_mm - BED_WIDTH as f32).abs() > 0.01
        || (project.bed_height_mm - BED_HEIGHT as f32).abs() > 0.01
    {
        return Err(LttError::WrongBed);
    }
    // All parts together: the preview covers their bounding box, rotary
    // limits apply to the whole layout.
    let [frame_x, frame_y, frame_width, frame_height] = project.bounds();
    let frame = Frame {
        x: frame_x,
        y: frame_y,
        width: frame_width,
        height: frame_height,
    };
    // The drawing counts, not the page: it may reach past the page frame
    // (audit 1.0.3, M5). What lies off the bed is refused or cut off.
    let content_height = project
        .content_extent()
        .map(|[_, top, _, bottom]| bottom.min(project.bed_height_mm) - top.max(0.0))
        .unwrap_or(0.0);
    if project.rotary_axis
        && frame.height.max(content_height)
            > std::f32::consts::PI * project.rotary_diameter_mm + 0.001
    {
        return Err(LttError::TallerThanCircumference {
            diameter_mm: project.rotary_diameter_mm,
        });
    }
    Ok(frame)
}

/// Largest overscan of the parts' parameter sets.
fn max_overscan<'a>(parts: impl IntoIterator<Item = &'a Part>) -> f32 {
    parts
        .into_iter()
        .flat_map(|p| {
            p.sets
                .iter()
                .map(|s| overscan(p.operation, s.speed_percent))
        })
        .fold(0.0, f32::max)
}

/// Hints for the whole order: rotary clearance, experimental settings.
fn job_warnings(project: &Project, views: &[Project], parts: &[Part], frame: Frame) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(hazard) = crate::materials::hazard(&project.material) {
        warnings.push(format!("{}: {hazard}", project.material));
    }
    for view in views {
        let count = crate::mapping::unmatched(view).len();
        if count > 0 {
            let hint = crate::mapping::unmatched_hint(count);
            warnings.push(if views.len() > 1 && !view.part_name.is_empty() {
                format!("{}: {hint}", view.part_name)
            } else {
                hint
            });
        }
    }
    if project.cuts_off() {
        warnings.push(
            tr("Das Motiv ist größer als der Bauraum: Nur der Teil auf dem Bett wird gelasert, der Rest wird abgeschnitten.")
                .into(),
        );
    }
    if project.rotary_axis {
        let overscan = max_overscan(parts);
        let left = frame.width / 2.0 + overscan.min(frame.x);
        let right = frame.width / 2.0 + overscan.min(BED_WIDTH as f32 - frame.x - frame.width);
        warnings.push(tr!(
            "Rotationseinheit aktiv: Am Gerät mit „Adjust rotary temp“ die Mitte der Gravur einstellen. \
             Der Laserkopf muss {left} mm nach links und {right} mm nach rechts \
             kollisionsfrei fahren können (inklusive Bremsweg).",
            left = format!("{left:.0}"),
            right = format!("{right:.0}")
        ));
    }
    if project.machine.experimental_curves() && parts.iter().any(|p| !p.operation.is_raster()) {
        warnings.push(tr!(
            "Experimentelle Kurvenbeschleunigung {acceleration} mm/s² (LibLaserCut: 2000): Kurven und Kreise werden anders geplant als in VisiCut; den ersten Auftrag beaufsichtigen",
            acceleration = format!("{:.0}", project.machine.curve_acceleration_mm_s2)
        ));
    }
    if let Some(part) = parts
        .iter()
        .find(|p| p.operation.is_raster() && p.raster.dpi != 500)
    {
        warnings.push(tr!(
            "Gravur mit {dpi} DPI: Nur 500 DPI ist am Gerät erprobt; den ersten Auftrag beaufsichtigen",
            dpi = part.raster.dpi
        ));
    }
    if parts.iter().any(|p| p.shift_px != 0) {
        warnings.push(
            tr("Zeilenversatz-Testmuster: einzelne Schritte haben einen zusätzlichen Versatz")
                .into(),
        );
    }
    warnings
}

/// The parts of each LTT file, never empty.
fn job_groups(parts: &[Part], single_job: bool) -> Vec<Vec<&Part>> {
    // Finishing operations first, cutting last; one LTT file per operation
    // holding its steps in order.
    // One job per operation, or (`single_job`) one job with all of them:
    // engravings first like Java, then marking and cutting (Java keeps the
    // mapping order of marking and cutting; cutting last is deliberate).
    let ordered: Vec<&Part> = Operation::ALL
        .iter()
        .flat_map(|operation| parts.iter().filter(move |p| p.operation == *operation))
        .collect();
    if single_job {
        vec![ordered]
    } else {
        Operation::ALL
            .iter()
            .map(|operation| {
                ordered
                    .iter()
                    .copied()
                    .filter(|p| p.operation == *operation)
                    .collect()
            })
            .filter(|group: &Vec<&Part>| !group.is_empty())
            .collect()
    }
}

/// One LTT file (Java `sendJob`): the parts of `group`, then the header with
/// their bounds and the checksum.
fn write_job(
    job: &mut JobOutput,
    project: &Project,
    views: &[Project],
    group: &[&Part],
    single_job: bool,
    steps: &mut Vec<PreparedStep>,
) -> Result<Option<OutputJob>, LttError> {
    let operation = group[0].operation;
    let name = if single_job {
        device_job_name("Job", &project.name)
    } else {
        device_job_name(operation.prefix(), &project.name)
    };
    // One `ESC D` per file: all engravings of a job share the resolution.
    let pitches: std::collections::BTreeSet<i32> = group
        .iter()
        .filter(|p| p.operation.is_raster())
        .map(|p| p.raster.pitch())
        .collect();
    if pitches.len() > 1 {
        return Err(LttError::MixedResolutions);
    }
    let pitch = pitches.first().copied().unwrap_or(8);
    let overscan = max_overscan(group.iter().copied());
    // The header holds the bounds of the actual content (LaserJob
    // .getBoundingBox in Java), so it is written after the parts.
    let mut bounds: Option<Bounds> = None;
    job.timeline.start_job(HOME_MM);
    for part in group {
        let (step, part_bounds) = match append_part(job, &views[part.source], part, &name) {
            Err(LttError::ClippedAway) => {
                job.warnings.push(tr!(
                    "{operation}: Ein Schritt liegt ganz außerhalb des Bauraums und entfällt",
                    operation = operation_name(part.operation)
                ));
                continue;
            }
            result => result?,
        };
        steps.push(step);
        bounds = Some(bounds.map_or(part_bounds, |b| b.union(part_bounds)));
    }
    let Some(bounds) = bounds else {
        return Ok(None);
    };
    // Last check on what the commands actually cover: more than one turn
    // would burn over what is already done.
    if project.rotary_axis
        && bounds.max[1] - bounds.min[1]
            > std::f64::consts::PI * f64::from(project.rotary_diameter_mm) + 0.001
    {
        return Err(LttError::TallerThanCircumference {
            diameter_mm: project.rotary_diameter_mm,
        });
    }
    let body = std::mem::take(&mut job.body);
    let mut out = header(project, overscan, &name, bounds, pitch);
    out.extend(body);
    finish(&mut out)?;
    Ok(Some(OutputJob {
        name,
        operation,
        bytes: out,
    }))
}

/// Like VisiCut's job name: one output character per UTF-16 unit, so an
/// emoji counts twice; anything but ASCII letters, digits, `-` and `_`
/// becomes `_`.
fn device_job_name(prefix: &str, name: &str) -> String {
    format!("{prefix}_{name}")
        .encode_utf16()
        .take(15)
        .map(|unit| {
            char::from_u32(u32::from(unit))
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .unwrap_or('_')
        })
        .collect()
}

fn finish(out: &mut Vec<u8>) -> Result<(), LttError> {
    out.extend([0x1b, 0x42, 0x59, 0x45]);
    let checksum = out
        .iter()
        .fold(0u16, |sum, byte| sum.wrapping_add(*byte as u16));
    let length = u32::try_from(out.len() + 6).map_err(|_| LttError::FileTooLarge)?;
    word(out, checksum);
    dword(out, length);
    Ok(())
}

/// Speed and power last sent in a job; the Java driver resets them to -1 at
/// the start of a job and sends each only when it changes.
#[derive(Clone, Copy)]
struct DeviceState {
    speed: f32,
    power: f32,
    /// Job mode (`ESC M`) as last sent; the header sets one bit per pixel.
    job_mode: u8,
    /// PPI divisor (`ESC P`) sent; like Java `setFrequency` only once per job.
    ppi: bool,
}

impl DeviceState {
    fn new(project: &Project) -> Self {
        Self {
            speed: -1.0,
            power: -1.0,
            job_mode: if project.rotary_axis { 0x10 } else { 0 },
            ppi: false,
        }
    }

    /// Bits per raster pixel like Java `setJobMode`: sent only on a change,
    /// so one file can hold normal and 3D engravings.
    fn raster_mode(&mut self, out: &mut Vec<u8>, bits_per_pixel: u8) {
        let mode = (self.job_mode & !0x0f) | if bits_per_pixel == 8 { 0x02 } else { 0 };
        if mode != self.job_mode {
            out.extend([0x1b, 0x4d, mode]);
            self.job_mode = mode;
        }
    }
}

impl DeviceState {
    /// setCurrentProperty: speed, then power, each only when changed.
    fn set(&mut self, out: &mut Vec<u8>, speed: f32, power: f32) {
        if speed != self.speed {
            out.extend([0x1b, 0x53]);
            word(out, ((speed * 10.0) as i32).clamp(1, 1000) as u16);
            self.speed = speed;
        }
        if power != self.power {
            out.extend([0x1b, 0x4a]);
            word(out, ((power * 10.0) as i32).clamp(1, 1000) as u16);
            self.power = power;
        }
    }
}

/// What the parts of one LTT file write to: its body and the device state
/// sent so far, plus the preview, timeline and warnings of the whole order.
struct JobOutput<'a> {
    body: Vec<u8>,
    state: DeviceState,
    preview: &'a mut tiny_skia::Pixmap,
    /// Area of the bed `preview` covers.
    frame: Frame,
    timeline: &'a mut Timeline,
    warnings: &'a mut Vec<String>,
}

/// What one part adds to its step: description, estimated time and the
/// extent of its commands.
struct PartOutput {
    description: String,
    estimated_seconds: f64,
    bounds: Bounds,
}

fn append_part(
    job: &mut JobOutput,
    project: &Project,
    part: &Part,
    name: &str,
) -> Result<(PreparedStep, Bounds), LttError> {
    if part.sets.iter().any(|s| s.power_percent <= 0.0) {
        return Err(LttError::ZeroPower(part.operation));
    }
    // The cutter takes power in 0.1 % steps; like Java (at least 1 step)
    // smaller values such as the FAU profiles' 0.01 % for marking paper
    // are sent as 0.1 %.
    if part.sets.iter().any(|s| s.power_percent < 0.1) {
        job.warnings.push(tr!(
            "{operation}: Leistung unter 0,1 % wird wie in VisiCut mit 0,1 % gesendet",
            operation = operation_name(part.operation)
        ));
    }
    let mut source = project.clone();
    source.svg = part.svg.clone();
    source.steps.clear();
    let output = match part.operation {
        Operation::Cut | Operation::Mark => append_vector_part(job, project, part, &source)?,
        Operation::Engrave | Operation::Engrave3d => {
            append_raster_part(job, project, part, &source)?
        }
    };
    let first = &part.sets[0];
    let step = PreparedStep {
        operation: part.operation,
        name: name.to_string(),
        description: output.description,
        estimated_seconds: output.estimated_seconds,
        power_percent: first.power_percent,
        speed_percent: first.speed_percent,
        passes: first.passes,
        parameter_sets: part.sets.len(),
    };
    Ok((step, output.bounds))
}

/// Contours of a cut or mark part and the duplicate lines removed from them.
struct VectorPaths {
    /// The part's LaserScript, if it has one.
    script: Option<Vec<geometry::ScriptPath>>,
    paths: Vec<geometry::Contour>,
    duplicates: crate::overlap::Removed,
}

/// The contours of a cut or mark part: of its LaserScript if it has one,
/// otherwise of its shapes, optionally without duplicate lines.
fn vector_part_paths(
    project: &Project,
    part: &Part,
    source: &Project,
) -> Result<VectorPaths, LttError> {
    // A LaserScript part goes out as VisiCut runs the script for the
    // job: in script order, with its own power and speed, on whole pixels.
    let mut script = if part.outline {
        None
    } else {
        geometry::laser_script(source)?
    };
    let mut paths = match &mut script {
        Some(script) => {
            for path in script.iter_mut() {
                snap_to_bed(&mut path.points);
            }
            script.iter().map(|p| p.points.clone()).collect()
        }
        None => {
            let mut paths = part.vector_paths(source)?;
            paths.iter_mut().for_each(snap_to_bed);
            paths
        }
    };
    // Accepted overflow: only what lies on the bed is cut.
    let clip_to_bed = project.clips();
    let script = match script {
        Some(script) if clip_to_bed => {
            let clipped = clip_script(script);
            paths = clipped.iter().map(|p| p.points.clone()).collect();
            Some(clipped)
        }
        script => {
            if clip_to_bed {
                paths = paths
                    .iter()
                    .flat_map(|path| geometry::clip_to_rect(path, BED_RECT))
                    .collect();
            }
            script
        }
    };
    if clip_to_bed && paths.is_empty() {
        return Err(LttError::ClippedAway);
    }
    // Optional: parts that run along an earlier line of this step are
    // cut once (passes and parameter sets still repeat everything).
    let (paths, duplicates) = if project.remove_duplicate_lines && script.is_none() {
        crate::overlap::remove_duplicates(paths)
    } else {
        (paths, crate::overlap::Removed::default())
    };
    if paths.is_empty() {
        return Err(LttError::NothingLeftAfterDuplicates);
    }
    Ok(VectorPaths {
        script,
        paths,
        duplicates,
    })
}

/// The bed in mm as `[left, top, right, bottom]`.
const BED_RECT: [f64; 4] = [0.0, 0.0, BED_WIDTH, BED_HEIGHT];

/// Farthest a point may lie past the bed edge and still count as on it
/// (mm): a fifth of a laser step (500 DPI). Positions are rounded, so a
/// motif moved right up to the edge lies a hair past it.
const EDGE_ROUNDING_MM: f64 = 0.01;

/// Puts points that lie past the bed edge only by rounding onto the edge.
fn snap_to_bed(path: &mut geometry::Contour) {
    let snap = |value: &mut f64, bed: f64| {
        if (-EDGE_ROUNDING_MM..=bed + EDGE_ROUNDING_MM).contains(value) {
            *value = value.clamp(0.0, bed);
        }
    };
    for point in path {
        snap(&mut point[0], BED_WIDTH);
        snap(&mut point[1], BED_HEIGHT);
    }
}

/// A LaserScript cut off at the bed edge: a line split there continues as
/// a new path after a move; the `set` calls of a line that lies entirely
/// past the edge go to the next line, its final ones to the last line.
fn clip_script(script: Vec<geometry::ScriptPath>) -> Vec<geometry::ScriptPath> {
    let mut clipped: Vec<geometry::ScriptPath> = Vec::new();
    let mut pending = Vec::new();
    for path in script {
        let pieces = geometry::clip_to_rect(&path.points, BED_RECT);
        pending.extend(path.sets);
        if pieces.is_empty() {
            if let Some(last) = clipped.last_mut() {
                last.after.extend(path.after);
            }
            continue;
        }
        let count = pieces.len();
        for (index, points) in pieces.into_iter().enumerate() {
            let joined = index == 0
                && path.joined
                && clipped.last().and_then(|p| p.points.last()) == points.first();
            clipped.push(geometry::ScriptPath {
                points,
                sets: std::mem::take(&mut pending),
                after: if index + 1 == count {
                    path.after.clone()
                } else {
                    Vec::new()
                },
                joined,
            });
        }
    }
    clipped
}

/// Size limit and bed check of the vector paths; draws them into the preview.
fn check_vector_paths(
    job: &mut JobOutput,
    part: &Part,
    paths: &[geometry::Contour],
) -> Result<(), LttError> {
    let passes: usize = part.sets.iter().map(|s| s.passes as usize).sum();
    let estimated_bytes = paths
        .iter()
        .map(Vec::len)
        .sum::<usize>()
        .saturating_mul(passes)
        .saturating_mul(12);
    if estimated_bytes > 256 * 1024 * 1024 {
        return Err(LttError::VectorJobTooLarge);
    }
    draw_contours(
        job.preview,
        job.frame,
        paths,
        operation_color(part.operation),
        1.6,
        None,
    );
    for point in paths.iter().flatten() {
        if !point[0].is_finite()
            || !point[1].is_finite()
            || point[0] < 0.0
            || point[1] < 0.0
            || point[0] > BED_WIDTH
            || point[1] > BED_HEIGHT
        {
            return Err(LttError::OutsideBed);
        }
    }
    Ok(())
}

/// Start of a `VectorPart`: vector mode, pulse mode, colour code and (once
/// per job) the PPI divisor.
fn start_vector_part(job: &mut JobOutput) {
    let out = &mut job.body;
    out.extend([0x1b, 0x56]); // vector mode
    out.extend([0x1b, 0x45, 0, 0, 0, 0, 0, 0, 0]); // pulse mode off
    out.extend([0x1b, 0x4e, 1]); // colour code red
    out.extend(b"PS");
    if !job.state.ppi {
        out.extend([0x1b, 0x50, 0, 4]); // PPI divisor
        job.state.ppi = true;
    }
}

/// The laser properties of a vector part and its shapes once per property,
/// in pixels; `joined` marks LaserScript paths that continue without a move.
fn vector_elements(
    project: &Project,
    part: &Part,
    paths: &VectorPaths,
    joined: &mut Vec<bool>,
) -> (Vec<order::SetKey>, Vec<order::Element>) {
    // As in VisiCut's VectorProfile, the shapes are added once per
    // LaserProperty and every pass is one more property; the optimizer
    // then orders all of them together (see order::inner_first).
    // VisiCut adds the material thickness to the focus of each property.
    let mut keys = Vec::new();
    for set in &part.sets {
        for _ in 0..set.passes {
            keys.push(order::SetKey {
                power: set.power_percent,
                speed: set.speed_percent,
                focus: project.thickness_mm,
            });
        }
    }
    if let Some(script) = &paths.script {
        return script_elements(script, &keys, joined);
    }
    // The shapes in pixels as VisiCut's ShapeConverter adds them.
    let shapes: Vec<([f64; 2], Vec<[f64; 2]>)> = paths
        .paths
        .iter()
        .filter_map(|path| shape_converter(path))
        .collect();
    let elements = (0..keys.len())
        .flat_map(|set| {
            shapes.iter().map(move |(start, moves)| order::Element {
                set,
                start: *start,
                moves: moves.clone(),
            })
        })
        .collect();
    (keys, elements)
}

/// LaserJob.getBoundingBox: extent of the commands, px2mm per point.
fn vector_bounds(elements: &[order::Element], joined: &[bool]) -> Result<Bounds, LttError> {
    Bounds::of_points(
        elements
            .iter()
            .enumerate()
            // Not the property changes of a LaserScript.
            .filter(|(i, e)| !(joined.get(*i).copied().unwrap_or(false) && e.moves.is_empty()))
            .flat_map(|(_, e)| std::iter::once(&e.start).chain(&e.moves))
            .map(|p| [p[0] / RASTER_DPI * 25.4, p[1] / RASTER_DPI * 25.4]),
    )
    .ok_or(LttError::NoVectorPaths)
}

/// The elements in the cut order of the project.
fn order_vector_elements(
    job: &mut JobOutput,
    project: &Project,
    is_script: bool,
    elements: Vec<order::Element>,
    keys: &[order::SetKey],
) -> Vec<order::Element> {
    match project.cut_order {
        // VisiCut does not optimise a LaserScript.
        _ if is_script => elements,
        CutOrder::VisiCut => order::inner_first(elements, keys),
        CutOrder::File => elements,
        CutOrder::Nearest => order::nearest(elements, keys),
        CutOrder::SmallestFirst => order::smallest_first(elements),
        CutOrder::ShortestTravel => order::shortest_travel(
            order::inner_first(elements, keys),
            job.timeline.position().map(|v| v / 25.4 * RASTER_DPI),
        )
        .unwrap_or_else(|o| {
            job.warnings.push(
                tr("Zu viele Vektorpfade für „Kürzeste Leerfahrten“; dieser Schritt nutzt die klassische Reihenfolge")
                    .into(),
            );
            o
        }),
    }
}

/// The commands of the ordered elements (Java `generateVectorGCode`);
/// returns the number of circle and curve commands.
fn encode_vector_part(
    job: &mut JobOutput,
    project: &Project,
    part: &Part,
    (ordered, keys, joined): (&[order::Element], &[order::SetKey], &[bool]),
    program: &mut Program,
) -> Result<(usize, usize), LttError> {
    let axis = Axis::of(project);
    // Java prescales Y only while generating the commands.
    let scale_y = axis.prescale();
    let kind = if part.operation == Operation::Mark {
        MotionKind::Mark
    } else {
        MotionKind::Cut
    };
    let state = &mut job.state;
    let mut encoder = vector::Encoder::new(
        &mut job.body,
        axis,
        state.speed,
        state.power,
        Some(program),
        kind,
    );
    encoder.curve_acceleration = project.machine.curve_acceleration_mm_s2;
    encoder.pierce_delay = project.machine.pierce_delay_ms / 1000.0;
    let mut current: Option<order::SetKey> = None;
    for (index, element) in ordered.iter().enumerate() {
        let key = keys[element.set];
        if !current.is_some_and(|c| c.same(key)) {
            encoder.set_speed(key.speed);
            encoder.set_power(key.power);
            current = Some(key);
        }
        let polyline: Vec<(f64, f64)> = element
            .moves
            .iter()
            .map(|p| (p[0], p[1] * scale_y))
            .collect();
        if !joined.get(index).copied().unwrap_or(false) {
            encoder.move_to(element.start[0], element.start[1] * scale_y);
        }
        encoder.polyline(&polyline)?;
    }
    encoder.finish()?;
    (state.speed, state.power) = (encoder.speed, encoder.power);
    Ok((encoder.circles, encoder.curves))
}

/// Step description of a vector part.
fn vector_description(part: &Part, paths: &VectorPaths, circles: usize, curves: usize) -> String {
    let mut text = tr!(
        "{paths} Vektorpfade · {passes} Durchgänge",
        paths = paths.paths.len(),
        passes = part.sets[0].passes
    );
    if part.outline {
        text += " · ";
        text += tr("Nur Umriss");
    }
    if circles + curves > 0 {
        text += " · ";
        text += &tr!(
            "{circles} Kreisbefehle · {curves} Kurven",
            circles = circles,
            curves = curves
        );
    }
    let duplicates = &paths.duplicates;
    if duplicates.pieces > 0 {
        text += " · ";
        text += &tr!(
            "{pieces} doppelte Abschnitte ({length} mm) entfernt",
            pieces = duplicates.pieces,
            length = format!("{:.0}", duplicates.length_mm)
        );
    }
    text
}

/// A cut or mark part (Java `VectorPart`).
fn append_vector_part(
    job: &mut JobOutput,
    project: &Project,
    part: &Part,
    source: &Project,
) -> Result<PartOutput, LttError> {
    let paths = vector_part_paths(project, part, source)?;
    check_vector_paths(job, part, &paths.paths)?;
    start_vector_part(job);
    // Paths of a LaserScript that continue without a move.
    let mut joined = Vec::new();
    let (keys, elements) = vector_elements(project, part, &paths, &mut joined);
    let bounds = vector_bounds(&elements, &joined)?;
    let ordered = order_vector_elements(job, project, paths.script.is_some(), elements, &keys);
    let mut program = Program::new(part.operation);
    let (circles, curves) =
        encode_vector_part(job, project, part, (&ordered, &keys, &joined), &mut program)?;
    // Passes are interleaved per path like in Java, so the timeline
    // holds the whole sequence once.
    let estimated_seconds = job.timeline.append(program, 1);
    Ok(PartOutput {
        description: vector_description(part, &paths, circles, curves),
        estimated_seconds,
        bounds,
    })
}

/// Extra pixels at the right edge: a line is sent in whole bytes, so its
/// last byte may reach up to 7 pixels past the last dark one.
const RASTER_BYTE_SPARE: f64 = 8.0;

/// Pixels an engraving keeps free at the left and right bed edge: the
/// line shift of its largest set, as the encoder checks it (`raster_code`).
fn raster_spare_px(
    machine: &MachineSettings,
    sets: &[ParameterSet],
    shift_px: i32,
    dpi: f64,
) -> f64 {
    sets.iter()
        .map(|set| {
            let offset = engrave_shift_pixels(machine, set.speed_percent, dpi);
            let shift = engrave_shift_px_at(machine, set.speed_percent, shift_px, dpi);
            (offset.abs().ceil() as i32).max(shift.abs())
        })
        .max()
        .unwrap_or(0) as f64
}

/// Room `[left, right]` (mm) the engravings of one part (see
/// `Project::part_view`) keep free at the bed edges, or `None` without
/// engraving. The head shifts every engrave line by a speed-dependent
/// offset, so an engraving cannot start right at the edge.
pub fn part_engrave_margin_mm(view: &Project) -> Option<[f32; 2]> {
    let steps: Vec<(RasterSettings, Vec<ParameterSet>, i32)> = if view.steps.is_empty() {
        vec![(
            view.raster,
            vec![ParameterSet {
                power_percent: view.power_percent,
                speed_percent: view.speed_percent,
                passes: view.passes,
            }],
            0,
        )]
        .into_iter()
        .filter(|_| view.operation.is_raster())
        .collect()
    } else {
        view.steps
            .iter()
            .filter(|step| step.operation.is_raster())
            .map(|step| (step.raster, step.parameters(), step.engrave_shift_px))
            .collect()
    };
    steps
        .iter()
        .map(|(raster, sets, shift_px)| {
            let dpi = MACHINE_DPI / raster.pitch() as f64;
            let spare = raster_spare_px(&view.machine, sets, *shift_px, dpi);
            let mm = |px: f64| (px * 25.4 / dpi) as f32;
            // Right: plus the pixel the bed width is rounded down by.
            [mm(spare), mm(spare + RASTER_BYTE_SPARE + 1.0)]
        })
        .reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1])])
}

/// [`part_engrave_margin_mm`] for all parts together, the larger of left
/// and right (0 without engraving).
pub fn engrave_margin_mm(project: &Project) -> f32 {
    project
        .all_parts()
        .iter()
        .filter_map(|part| part_engrave_margin_mm(&project.part_view(part)))
        .flatten()
        .fold(0.0, f32::max)
}

/// Distance from the bed edge an engraving that is too close is moved to.
pub const EDGE_DISTANCE_MM: f32 = 1.0;

/// An engraving on the bed that lies too close to its left or right edge
/// for the line shift (the job would fail with `TooCloseToEdge`).
pub struct EdgeEngraving {
    /// Position of the part in list order.
    pub index: usize,
    pub name: String,
    /// Horizontal move (mm) to [`EDGE_DISTANCE_MM`] from the edge, or
    /// `None` when the engraving is too wide for that.
    pub shift_mm: Option<f32>,
}

/// Engravings of parts without accepted cutting off that lie on the bed
/// but within the room the line shift needs at the left or right edge.
/// Uses everything processed of the part (see [`trimmed_engravings`]).
pub fn engravings_at_edge(project: &Project) -> Vec<EdgeEngraving> {
    let width = project.bed_width_mm;
    project
        .all_parts()
        .iter()
        .enumerate()
        .filter(|(_, part)| !project.part_clips(part))
        .filter_map(|(index, part)| {
            let [margin_left, margin_right] = part_engrave_margin_mm(&project.part_view(part))?;
            let [left, _, right, _] = project.part_content(part);
            // Past the bed: the question about cutting off comes first.
            let on_bed = left >= -0.001 && right <= width + 0.001;
            let at_left = left < margin_left;
            let at_right = right > width - margin_right;
            if !on_bed || !(at_left || at_right) {
                return None;
            }
            let room = width - 2.0 * EDGE_DISTANCE_MM;
            let shift_mm = (right - left <= room).then_some(if at_left {
                EDGE_DISTANCE_MM - left
            } else {
                width - EDGE_DISTANCE_MM - right
            });
            Some(EdgeEngraving {
                index,
                name: part.name.clone(),
                shift_mm,
            })
        })
        .collect()
}

/// An engraving that is cut off because its part may be cut off at the
/// bed edge: it reaches past the bed or into the room at the left and
/// right edge that the line shift needs.
pub struct TrimmedEngraving {
    pub name: String,
    /// Areas on the bed where the engraving is left out, `[left, top,
    /// right, bottom]` in mm (the parts past the bed are not included).
    pub margins: Vec<[f32; 4]>,
}

/// The engravings of parts with accepted cutting off that lose some of
/// their drawing. Uses everything processed of the part, so one with an
/// engraving and a cut also counts when only the cut reaches that far.
pub fn trimmed_engravings(project: &Project) -> Vec<TrimmedEngraving> {
    let (width, height) = (project.bed_width_mm, project.bed_height_mm);
    project
        .all_parts()
        .iter()
        .filter(|part| project.part_clips(part))
        .filter_map(|part| {
            let [margin_left, margin_right] = part_engrave_margin_mm(&project.part_view(part))?;
            let [left, top, right, bottom] = project.part_content(part);
            if left >= margin_left
                && right <= width - margin_right
                && top >= 0.0
                && bottom <= height
            {
                return None;
            }
            let (top, bottom) = (top.max(0.0), bottom.min(height));
            let margins = [
                [left.max(0.0), top, right.min(margin_left), bottom],
                [
                    left.max(width - margin_right),
                    top,
                    right.min(width),
                    bottom,
                ],
            ]
            .into_iter()
            .filter(|[l, t, r, b]| r > l && b > t)
            .collect();
            Some(TrimmedEngraving {
                name: part.name.clone(),
                margins,
            })
        })
        .collect()
}

/// An engraving or 3D engraving (Java `RasterPart` / `Raster3dPart`).
fn append_raster_part(
    job: &mut JobOutput,
    project: &Project,
    part: &Part,
    source: &Project,
) -> Result<PartOutput, LttError> {
    let pitch = part.raster.pitch();
    // Accepted overflow: only the bed is rendered, minus the room the
    // engrave line shift needs at the left and right edge.
    let clip = project.clips().then(|| {
        let dpi = MACHINE_DPI / pitch as f64;
        let spare = raster_spare_px(&project.machine, &part.sets, part.shift_px, dpi);
        let px = |mm: f64| (mm * dpi / 25.4).floor();
        [
            spare,
            0.0,
            px(BED_WIDTH) - spare - RASTER_BYTE_SPARE,
            px(BED_HEIGHT) - 1.0,
        ]
    });
    let (pixmap, area) = render_raster(source, part.operation, pitch, clip)?;
    // RasterizableJobPart: start point plus image size, px2mm.
    let mm = |px: i32| area.mm(px);
    let bounds = Bounds {
        min: [mm(area.x), mm(area.y)],
        max: [
            mm(area.x + pixmap.width() as i32),
            mm(area.y + pixmap.height() as i32),
        ],
    };
    let raster = if part.operation == Operation::Engrave3d {
        Raster::engrave_3d(&pixmap, &part.raster)
    } else {
        Raster::engrave(&pixmap, &part.raster)
    };
    drop(pixmap);
    let color = operation_color(part.operation);
    draw_raster(job.preview, job.frame, &raster, area, color);
    let raster_png = raster_preview(&raster, color)?;
    let out = &mut job.body;
    let state = &mut job.state;
    // Job mode: one or eight bits per pixel ("engrave 3D").
    state.raster_mode(out, raster.bits_per_pixel);
    let mut estimated_seconds = 0.0;
    let mut lines = 0;
    for set in &part.sets {
        let mut program = Program::new(part.operation);
        let encoded;
        (encoded, lines) = raster_code(project, area, part, &raster, set, &mut program)?;
        // Java adds one RasterPart per pass; each sends the colour
        // code and its settings and starts again to the right.
        for _ in 0..set.passes {
            out.extend([0x1b, 0x4e, 0]); // colour code black
            state.set(out, set.speed_percent, set.power_percent);
            out.extend(&encoded);
        }
        program.raster_preview_png = raster_png.clone();
        program.raster_bounds_mm = Some([
            mm(area.x),
            mm(area.y),
            area.mm(raster.width as i32),
            area.mm(raster.height as i32),
        ]);
        estimated_seconds += job.timeline.append(program, set.passes);
    }
    if lines == 0 {
        return Err(LttError::NoDarkPixels);
    }
    Ok(PartOutput {
        description: raster_description(part, lines),
        estimated_seconds,
        bounds,
    })
}

/// Step description of an engraving.
fn raster_description(part: &Part, lines: usize) -> String {
    tr!(
        "{lines} Gravurzeilen · {dpi} DPI · {dithering} · {direction} · {passes} Durchgänge",
        lines = lines,
        dpi = part.raster.dpi,
        dithering = if part.operation == Operation::Engrave3d {
            tr("Graustufen (3D)")
        } else {
            part.raster.dithering.title()
        },
        direction = if part.raster.bidirectional {
            tr("bidirektional")
        } else {
            tr("einseitig")
        },
        passes = part.sets[0].passes
    )
}

/// Area of the job content on the bed in mm, Y downwards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Bounds {
    min: [f64; 2],
    max: [f64; 2],
}

impl Bounds {
    fn of_points(points: impl IntoIterator<Item = [f64; 2]>) -> Option<Self> {
        points.into_iter().fold(None, |b: Option<Self>, p| {
            Some(b.map_or(Self { min: p, max: p }, |b| {
                b.union(Self { min: p, max: p })
            }))
        })
    }
    fn union(self, other: Self) -> Self {
        Self {
            min: [self.min[0].min(other.min[0]), self.min[1].min(other.min[1])],
            max: [self.max[0].max(other.max[0]), self.max[1].max(other.max[1])],
        }
    }
}

/// `ShapeConverter.addShape` for one contour in mm: points in 500-DPI pixels
/// (`mm × dpi2dpmm(500)`), dropping line ends whose truncated pixel equals that
/// of the last kept point. The closing segment of a closed contour (Java
/// `SEG_CLOSE`) is always kept. `None` when no line remains.
fn shape_converter(path: &[geometry::Point]) -> Option<([f64; 2], Vec<[f64; 2]>)> {
    let px = |p: &geometry::Point| [p[0] * geometry::PX_PER_MM, p[1] * geometry::PX_PER_MM];
    let start = px(path.first()?);
    let closed = path.len() > 2 && path.first() == path.last();
    let truncated = |p: [f64; 2]| (p[0] as i32, p[1] as i32);
    let mut last = truncated(start);
    let mut moves = Vec::new();
    for (i, point) in path.iter().enumerate().skip(1) {
        let point = px(point);
        if closed && i == path.len() - 1 {
            moves.push(start);
        } else if truncated(point) != last {
            moves.push(point);
            last = truncated(point);
        }
    }
    (!moves.is_empty()).then_some((start, moves))
}

/// Objects that are not lasered because no rule selects them.
const UNMATCHED: [u8; 3] = [140, 140, 140];
const UNMATCHED_AREA: [u8; 3] = [205, 205, 205];

fn operation_color(operation: Operation) -> [u8; 3] {
    match operation {
        Operation::Cut => [220, 52, 52],
        Operation::Engrave => [35, 113, 210],
        Operation::Engrave3d => [222, 140, 30],
        Operation::Mark => [20, 130, 60],
    }
}

/// Engraved pixels in the operation colour, opacity = laser power.
fn raster_pixmap(raster: &Raster, color: [u8; 3]) -> Result<tiny_skia::Pixmap, LttError> {
    let mut mask = tiny_skia::Pixmap::new(raster.width.max(1) as u32, raster.height.max(1) as u32)
        .ok_or(LttError::RasterPreviewFailed)?;
    let width = raster.width;
    for (i, pixel) in mask.data_mut().chunks_exact_mut(4).enumerate() {
        let a = raster.intensity(i % width, i / width) as u32;
        // tiny-skia stores premultiplied colours.
        pixel.copy_from_slice(&[
            (color[0] as u32 * a / 255) as u8,
            (color[1] as u32 * a / 255) as u8,
            (color[2] as u32 * a / 255) as u8,
            a as u8,
        ]);
    }
    Ok(mask)
}

fn draw_raster(
    preview: &mut tiny_skia::Pixmap,
    frame: Frame,
    raster: &Raster,
    area: RasterArea,
    color: [u8; 3],
) {
    let Ok(mask) = raster_pixmap(raster, color) else {
        return;
    };
    // Raster pixels → mm on the bed → preview pixels of the motif.
    let px_per_mm = area.dpi() / 25.4;
    let scale_x = preview.width() as f64 / frame.width as f64 / px_per_mm;
    let scale_y = preview.height() as f64 / frame.height as f64 / px_per_mm;
    let transform = tiny_skia::Transform::from_row(
        scale_x as f32,
        0.0,
        0.0,
        scale_y as f32,
        ((area.x as f64 - frame.x as f64 * px_per_mm) * scale_x) as f32,
        ((area.y as f64 - frame.y as f64 * px_per_mm) * scale_y) as f32,
    );
    preview.draw_pixmap(
        0,
        0,
        mask.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        transform,
        None,
    );
}

/// Raster image for the timeline, at most 1600 pixels wide or high.
fn raster_preview(raster: &Raster, color: [u8; 3]) -> Result<Vec<u8>, LttError> {
    let mask = raster_pixmap(raster, color)?;
    let scale = (1600.0 / mask.width().max(mask.height()) as f32).min(1.0);
    let mut small = tiny_skia::Pixmap::new(
        ((mask.width() as f32 * scale).ceil() as u32).max(1),
        ((mask.height() as f32 * scale).ceil() as u32).max(1),
    )
    .ok_or(LttError::RasterPreviewFailed)?;
    let paint = tiny_skia::PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear,
        ..Default::default()
    };
    small.draw_pixmap(
        0,
        0,
        mask.as_ref(),
        &paint,
        tiny_skia::Transform::from_scale(scale, scale),
        None,
    );
    small
        .encode_png()
        .map_err(|e| LttError::PreviewEncoding(e.to_string()))
}

fn draw_contours(
    preview: &mut tiny_skia::Pixmap,
    frame: Frame,
    paths: &[geometry::Contour],
    [r, g, b]: [u8; 3],
    width_px: f32,
    dash_px: Option<f32>,
) {
    let sx = preview.width() as f32 / frame.width;
    let sy = preview.height() as f32 / frame.height;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint.anti_alias = true;
    let dash = dash_px.and_then(|d| tiny_skia::StrokeDash::new(vec![d, d], 0.0));
    for path in paths {
        let mut builder = tiny_skia::PathBuilder::new();
        for (i, point) in path.iter().enumerate() {
            let x = (px(point[0]) as f32 * 25.4 / RASTER_DPI as f32 - frame.x) * sx;
            let y = (px(point[1]) as f32 * 25.4 / RASTER_DPI as f32 - frame.y) * sy;
            if i == 0 {
                builder.move_to(x, y);
            } else {
                builder.line_to(x, y);
            }
        }
        if let Some(path) = builder.finish() {
            preview.stroke_path(
                &path,
                &paint,
                &tiny_skia::Stroke {
                    width: width_px,
                    dash: dash.clone(),
                    ..Default::default()
                },
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }
}

#[cfg(test)]
fn settings(out: &mut Vec<u8>, power: f32, speed: f32) {
    out.extend([0x1b, 0x53]);
    word(out, (speed * 10.0).clamp(1.0, 1000.0) as u16);
    out.extend([0x1b, 0x4a]);
    word(out, (power * 10.0).clamp(1.0, 1000.0) as u16);
}

fn header(project: &Project, overscan: f32, name: &str, bounds: Bounds, pitch: i32) -> Vec<u8> {
    let mut out = b"LTT\x1bv\x01\x01\x02\x1bF".to_vec();
    // Prefix is part of the actual controller name, within its 15-byte limit.
    out.push(name.len() as u8);
    out.extend(name.as_bytes());
    let axis = Axis::of(project);
    if project.rotary_axis {
        out.extend([0x1b, 0x61, 0x15]); // temporary reference point: centre, stay
        out.extend([0x1b, 0x4d, 0x10]); // rotary axis, one bit per raster pixel
    } else {
        out.extend([0x1b, 0x61, 0]); // temporary reference point off
        out.extend([0x1b, 0x4d, 0]); // XY, one bit per raster pixel
    }
    out.extend([0x1b, 0x6c]);
    // Content bounds, then with engrave overscan as in Java setBoundingBox.
    for margin in [0.0, overscan as f64] {
        let xmin = (bounds.min[0] - margin).max(0.0);
        let xmax = (bounds.max[0] + margin).min(BED_WIDTH);
        let [ymin, ymax] = [bounds.min[1], bounds.max[1]];
        dword(&mut out, raw(xmin));
        dword(&mut out, axis.bounding(ymin));
        dword(&mut out, raw(xmax).saturating_sub(raw(xmin)));
        dword(
            &mut out,
            axis.bounding(ymax).saturating_sub(axis.bounding(ymin)),
        );
    }
    out.extend([0x1b, 0x6e, 0, 0, 0x5d, 0xcf, 0, 0, 0x69, 0x56]);
    out.extend([0x1b, 0x4f, 0]); // no autorun
    out.extend([0x1b, 0x51, 0, 0]);
    // Raster resolution as divisor of 4000 DPI (8: 500 DPI); raster lines only.
    out.extend([0x1b, 0x44, pitch as u8]);
    // Material radius in 0.01 mm; LibLaserCut sends 42 mm for XY jobs.
    out.extend([0x1b, 0x52]);
    let radius = if project.rotary_axis {
        project.rotary_diameter_mm / 2.0
    } else {
        42.0
    };
    word(&mut out, (radius as f64 / 0.01) as u16);
    out.extend([0x1b, 0x43, 0xc0]);
    out.extend([0x1b, 0x54]);
    out.extend((0..=15).map(|i| i * 0x11));
    out
}

/// Raster area of an engraving on the bed, in pixels of `pitch` machine
/// steps (8: 500 DPI).
#[derive(Clone, Copy, Debug, PartialEq)]
struct RasterArea {
    x: i32,
    y: i32,
    pitch: i32,
}

impl RasterArea {
    fn dpi(self) -> f64 {
        MACHINE_DPI / self.pitch as f64
    }
    fn mm(self, px: i32) -> f64 {
        px as f64 / self.dpi() * 25.4
    }
    fn px(self, mm: f64) -> i32 {
        (mm * self.dpi() / 25.4) as i32
    }
}

/// Renders the objects like VisiCut's RasterProfile/Raster3dProfile: only
/// their bounding box including strokes (`Helper.toRect`, which truncates x,
/// y, width and height separately), on white, without anti-aliasing for
/// engraving and with it for 3D engraving.
fn render_raster(
    project: &Project,
    operation: Operation,
    pitch: i32,
    clip: Option<[f64; 4]>,
) -> Result<(tiny_skia::Pixmap, RasterArea), LttError> {
    let smooth = operation == Operation::Engrave3d;
    let options = usvg::Options {
        shape_rendering: if smooth {
            usvg::ShapeRendering::GeometricPrecision
        } else {
            usvg::ShapeRendering::CrispEdges
        },
        text_rendering: if smooth {
            usvg::TextRendering::GeometricPrecision
        } else {
            usvg::TextRendering::OptimizeSpeed
        },
        // Java2D draws images with nearest-neighbour interpolation.
        image_rendering: usvg::ImageRendering::OptimizeSpeed,
        ..crate::svg::options()
    };
    let tree = usvg::Tree::from_str(&project.svg, &options)?;
    let size = tree.size();
    let sx = f64::from(project.width_mm) / f64::from(size.width());
    let sy = f64::from(project.height_mm) / f64::from(size.height());
    let f = MACHINE_DPI / pitch as f64 / 25.4;
    let to_px_x = |u: f32| (sx * f64::from(u) + f64::from(project.x_mm)) * f;
    let to_px_y = |u: f32| (sy * f64::from(u) + f64::from(project.y_mm)) * f;
    let bbox = content_bounds(tree.root()).ok_or(LttError::NoDarkPixels)?;
    let (mut x0, mut y0) = (to_px_x(bbox.left()), to_px_y(bbox.top()));
    let (mut x1, mut y1) = (to_px_x(bbox.right()), to_px_y(bbox.bottom()));
    // Cut off at the bed edge (`[left, top, right, bottom]` in pixels).
    if let Some([left, top, right, bottom]) = clip {
        (x0, y0) = (x0.max(left), y0.max(top));
        (x1, y1) = (x1.min(right), y1.min(bottom));
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return Err(LttError::ClippedAway);
        }
    }
    let area = RasterArea {
        x: x0 as i32,
        y: y0 as i32,
        pitch,
    };
    let (width, height) = ((x1 - x0) as i32, (y1 - y0) as i32);
    if width <= 0 || height <= 0 {
        return Err(LttError::NoDarkPixels);
    }
    if width as u64 * height as u64 > 40_000_000 {
        return Err(LttError::TooManyRasterPixels);
    }
    let mut pixmap =
        tiny_skia::Pixmap::new(width as u32, height as u32).ok_or(LttError::RenderFailed)?;
    pixmap.fill(tiny_skia::Color::WHITE);
    // translate(-bb) · mm2laserPx · (translate(x, y) · scale(document → mm))
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(
            (sx * f) as f32,
            0.0,
            0.0,
            (sy * f) as f32,
            (f64::from(project.x_mm) * f - f64::from(area.x)) as f32,
            (f64::from(project.y_mm) * f - f64::from(area.y)) as f32,
        ),
        &mut pixmap.as_mut(),
    );
    Ok((pixmap, area))
}

/// Union of the objects' bounding boxes with strokes in document units, like
/// VisiCut's GraphicSet.getBoundingBox. usvg counts the position of an image
/// twice in its bounding box, so images use their size and transform.
fn content_bounds(group: &usvg::Group) -> Option<tiny_skia::Rect> {
    // Clip paths count: a drawing clipped to its canvas is not rendered
    // beyond it, so the engraving area does not reach there either.
    crate::svg::visible_union(group, &|node| match node {
        usvg::Node::Image(image) => {
            tiny_skia::Rect::from_xywh(0.0, 0.0, image.size().width(), image.size().height())
                .and_then(|r| r.transform(image.abs_transform()))
        }
        node => Some(node.abs_stroke_bounding_box()),
    })
}

/// VisiCut's `VectorPartScriptInterface`: the script once per pass (every
/// pass is one LaserProperty, set at its start), its points truncated to
/// whole pixels, every `set` a property change over the values of the pass.
/// Returns the parameter sets and the elements in script order; `joined`
/// gets whether each element continues the previous one without a move. A
/// property change alone is a joined element without moves.
fn script_elements(
    script: &[geometry::ScriptPath],
    passes: &[order::SetKey],
    joined: &mut Vec<bool>,
) -> (Vec<order::SetKey>, Vec<order::Element>) {
    let px = |p: &[f64; 2]| {
        [
            (p[0] / 25.4 * RASTER_DPI).trunc(),
            (p[1] / 25.4 * RASTER_DPI).trunc(),
        ]
    };
    let (mut keys, mut elements) = (Vec::new(), Vec::new());
    for pass in passes {
        let key = |(power, speed): geometry::ScriptSetting| order::SetKey {
            power: power.unwrap_or(pass.power),
            speed: speed.unwrap_or(pass.speed),
            focus: pass.focus,
        };
        let mut push =
            |key: order::SetKey, element: Option<(&[f64; 2], &[[f64; 2]])>, continues: bool| {
                keys.push(key);
                let (start, moves) = element.map_or(([0.0, 0.0], Vec::new()), |(first, rest)| {
                    (px(first), rest.iter().map(px).collect())
                });
                elements.push(order::Element {
                    set: keys.len() - 1,
                    start,
                    moves,
                });
                joined.push(element.is_none() || continues);
            };
        let mut current = (None, None);
        push(key(current), None, true);
        for path in script {
            for set in &path.sets {
                current = *set;
                push(key(current), None, true);
            }
            if let Some((first, rest)) = path.points.split_first() {
                push(key(current), Some((first, rest)), path.joined);
            }
            for set in &path.after {
                current = *set;
                push(key(current), None, true);
            }
        }
    }
    (keys, elements)
}

/// getEngraveShiftPixels: line offset in raster pixels for the given speed.
fn engrave_shift_pixels(machine: &MachineSettings, speed: f32, dpi: f64) -> f64 {
    machine.engrave_shift_at(speed) as f64 * dpi / MACHINE_DPI + 0.5
}

/// Whole pixels every engrave line is moved against its travel direction:
/// the Java driver's truncated offset plus the extra shift of a step.
/// Negative values move the line in travel direction.
pub fn engrave_shift_px(machine: &MachineSettings, speed: f32, extra: i32) -> i32 {
    engrave_shift_px_at(machine, speed, extra, RASTER_DPI)
}

/// [`engrave_shift_px`] for pixels of `dpi`; the table is in 1/4000 inch.
fn engrave_shift_px_at(machine: &MachineSettings, speed: f32, extra: i32, dpi: f64) -> i32 {
    (-engrave_shift_pixels(machine, speed, dpi)).trunc() as i32 + extra
}

/// The raster lines of one RasterPart and their count.
fn raster_code(
    project: &Project,
    area: RasterArea,
    part: &Part,
    raster: &Raster,
    set: &ParameterSet,
    program: &mut Program,
) -> Result<(Vec<u8>, usize), LttError> {
    let (operation, options, extra_shift_px) = (part.operation, &part.raster, part.shift_px);
    let speed = set.speed_percent;
    let dpi = area.dpi();
    let offset = engrave_shift_pixels(&project.machine, speed, dpi);
    let per_byte = (8 / raster.bits_per_pixel) as i32;
    // Shift by whole pixels for 3D rows so power values stay intact; for
    // 1-bit rows this equals the Java driver's bit shift.
    let shift_px = engrave_shift_px_at(&project.machine, speed, extra_shift_px, dpi);
    let shift = shift_px * raster.bits_per_pixel as i32;
    let spare = (offset.abs().ceil() as i32).max(shift_px.abs());
    let (origin_x, origin_y) = (area.x, area.y);
    let max_x = area.px(BED_WIDTH);
    let overscan_bytes = (area.px(overscan(operation, speed) as f64) + per_byte - 1) / per_byte;
    let axis = Axis::of(project);
    let raster_speed = speed as f64 * ENGRAVE_SPEED_FACTOR;
    let mut count = 0;
    let mut encoded = Vec::new();
    let mut right = true;
    let rows: Box<dyn Iterator<Item = usize>> = if options.bottom_up {
        Box::new((0..raster.height).rev())
    } else {
        Box::new(0..raster.height)
    };
    for y in rows {
        let row = &raster.rows[y];
        let Some(first) = row.iter().position(|b| *b != 0) else {
            continue;
        };
        let last = row.iter().rposition(|b| *b != 0).unwrap();
        let mut start_x = origin_x + first as i32 * per_byte;
        let left = overscan_bytes.min(((start_x - spare) / per_byte).max(0)) as usize;
        start_x -= left as i32 * per_byte;
        let mut data = vec![0; left];
        data.extend_from_slice(&row[first..=last]);
        // Java adds bytes while the end stays below max_x - per_byte, so the
        // last one may reach past that line (rounding up, not down).
        let room = max_x - spare - per_byte - start_x - data.len() as i32 * per_byte;
        let right_bytes = overscan_bytes.min((room.max(0) + per_byte - 1) / per_byte) as usize;
        data.resize(data.len() + right_bytes, 0);
        let pixels = data.len() as i32 * per_byte;
        if start_x < spare || start_x + pixels > max_x - spare {
            return Err(LttError::TooCloseToEdge);
        }
        let row_mm = area.mm(origin_y + y as i32);
        let left_mm = area.mm(start_x);
        let right_mm = area.mm(start_x + pixels);
        let (from, to) = if right {
            (left_mm, right_mm)
        } else {
            (right_mm, left_mm)
        };
        program.travel([from, row_mm]);
        program.dwell(0.1);
        program.line_timed(
            MotionKind::Raster,
            [to, row_mm],
            vector::cutting_time_mm(right_mm - left_mm, raster_speed),
        );
        if !right {
            // Right to left: reverse pixel order (bit order for 1-bit rows).
            data.reverse();
            if raster.bits_per_pixel == 1 {
                data.iter_mut().for_each(|b| *b = b.reverse_bits());
            }
        }
        if shift >= 0 {
            left_shift(&mut data, shift as usize);
        } else {
            right_shift(&mut data, shift.unsigned_abs() as usize);
        }
        let compressed = compress(&data);
        encoded.extend(if right { [0x1b, 0x30] } else { [0x1b, 0x31] });
        dword(&mut encoded, compressed.len() as u32 + 8);
        raster_pair(
            &mut encoded,
            axis,
            start_x + if right { 0 } else { pixels },
            origin_y + y as i32,
            area.pitch,
        )?;
        encoded.extend(compressed);
        count += 1;
        if options.bidirectional {
            right = !right;
        }
    }
    if encoded.len().saturating_mul(set.passes as usize) > 256 * 1024 * 1024 {
        return Err(LttError::RasterJobTooLarge);
    }
    Ok((encoded, count))
}

/// Shift towards the end, filling with zeros (custom shift tables).
fn right_shift(bytes: &mut [u8], bits: usize) {
    let whole = (bits / 8).min(bytes.len());
    bytes.rotate_right(whole);
    bytes[..whole].fill(0);
    let bits = bits % 8;
    if bits == 0 {
        return;
    }
    for i in (0..bytes.len()).rev() {
        let carry = if i == 0 {
            0
        } else {
            bytes[i - 1] << (8 - bits)
        };
        bytes[i] = (bytes[i] >> bits) | carry;
    }
}

/// ByteArrayList.leftShiftBits: shift towards the start, filling with zeros.
fn left_shift(bytes: &mut [u8], bits: usize) {
    let whole = (bits / 8).min(bytes.len());
    bytes.rotate_left(whole);
    let n = bytes.len();
    bytes[n - whole..].fill(0);
    let bits = bits % 8;
    if bits == 0 {
        return;
    }
    for i in 0..bytes.len() {
        bytes[i] = (bytes[i] << bits) | (bytes.get(i + 1).copied().unwrap_or(0) >> (8 - bits));
    }
}

fn compress(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let value = bytes[i];
        let mut run = 1;
        while i + run < bytes.len() && bytes[i + run] == value && run < 63 {
            run += 1;
        }
        if run > 1 || value >= 0xc0 {
            out.push(0xc0 + run as u8);
        }
        out.push(value);
        i += run;
    }
    out
}

/// After a file that is followed by another one: how long to wait at most
/// for the laser to close the connection. Only then has it read the whole
/// file; a new connection while it still reads made it abort the first
/// file with "Bad length" and drop the second.
const CLOSE_WAIT: Duration = Duration::from_secs(30);
/// Pause before each further file of an order, so the controller can store
/// the previous one.
const BETWEEN_FILES: Duration = Duration::from_secs(2);

pub fn transmit_jobs(host: &str, port: u16, jobs: &[OutputJob]) -> Result<Vec<String>, LttError> {
    transmit_jobs_paced(host, port, jobs, CLOSE_WAIT, BETWEEN_FILES)
}

fn transmit_jobs_paced(
    host: &str,
    port: u16,
    jobs: &[OutputJob],
    close_wait: Duration,
    pause: Duration,
) -> Result<Vec<String>, LttError> {
    transmit_jobs_with(jobs, |bytes, first, last| {
        if !first {
            std::thread::sleep(pause);
        }
        // The last file needs no wait: nothing follows that could interrupt
        // it (one file per order is how Java sends, and works).
        transmit_waiting(host, port, bytes, (!last).then_some(close_wait))
    })
}

/// Sends the jobs in order; `send` gets the bytes and whether the job is the
/// first and the last one.
fn transmit_jobs_with(
    jobs: &[OutputJob],
    mut send: impl FnMut(&[u8], bool, bool) -> Result<(), LttError>,
) -> Result<Vec<String>, LttError> {
    let mut sent = Vec::new();
    for (index, job) in jobs.iter().enumerate() {
        if let Err(error) = send(&job.bytes, index == 0, index + 1 == jobs.len()) {
            return Err(LttError::PartlySent {
                job: job.name.clone(),
                error: Box::new(error),
                sent,
            });
        }
        sent.push(job.name.clone());
    }
    Ok(sent)
}

pub fn transmit(host: &str, port: u16, bytes: &[u8]) -> Result<(), LttError> {
    transmit_waiting(host, port, bytes, None)
}

/// Like `transmit`; with `close_wait` it then waits up to that long for the
/// laser to close the connection.
fn transmit_waiting(
    host: &str,
    port: u16,
    bytes: &[u8],
    close_wait: Option<Duration>,
) -> Result<(), LttError> {
    if host.trim().is_empty() || port == 0 {
        return Err(LttError::MissingAddress);
    }
    let addresses: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(LttError::HostLookup)?
        .collect();
    let mut connection = Err(LttError::NoConnection);
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(3)) {
            Ok(stream) => {
                connection = Ok(stream);
                break;
            }
            Err(error) => connection = Err(LttError::Connect { address, error }),
        }
    }
    let mut stream = connection?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    stream.write_all(bytes).map_err(LttError::Transfer)?;
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    if let Some(limit) = close_wait {
        wait_for_close(&mut stream, limit);
    }
    Ok(())
}

/// Reads (and discards) until the peer closes the connection, an error
/// occurs or `limit` has passed. Whatever ends it, the file is sent; the
/// wait only keeps the next connection away while the laser still reads.
fn wait_for_close(stream: &mut TcpStream, limit: Duration) {
    let deadline = Instant::now() + limit;
    let mut buffer = [0u8; 512];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return;
        }
        match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Project {
        Project {
            svg: include_str!("../../examples/demo.svg").into(),
            ..Default::default()
        }
    }
    fn mixed() -> Project {
        use crate::project::JobStep;
        Project {
            width_mm: 30.0, height_mm: 20.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="20mm" viewBox="0 0 30 20"><rect id="cut" x="1" y="1" width="28" height="18" fill="none" stroke="red"/><rect id="engrave" x="5" y="5" width="8" height="5" fill="black"/><text x="15" y="10">ignored</text></svg>"#.into(),
            steps: vec![
                JobStep { objects: vec![0], power_percent: 50.0, speed_percent: 8.0, passes: 2, ..JobStep::new(Operation::Cut) },
                JobStep { objects: vec![1], power_percent: 20.0, speed_percent: 70.0, passes: 1, ..JobStep::new(Operation::Engrave) },
            ], ..Default::default()
        }
    }

    /// Follows the head through every vector part of a job: absolute and
    /// relative moves, joint curves and circle commands. Returns the
    /// positions (machine steps) and fails on any command it does not know,
    /// so the decoder stays complete.
    fn head_positions(bytes: &[u8]) -> Vec<(i64, i64)> {
        let int = |at: usize| i64::from(i32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()));
        let mut positions = Vec::new();
        let mut start = 0;
        while let Some(offset) = bytes[start..].windows(2).position(|w| w == [0x1b, 0x56]) {
            let mut i = start + offset + 2;
            // Header: pulse mode, colour code, "PS" and maybe the PPI divisor.
            assert_eq!(&bytes[i..i + 2], [0x1b, 0x45]);
            i += 9;
            assert_eq!(&bytes[i..i + 2], [0x1b, 0x4e]);
            i += 3;
            assert_eq!(&bytes[i..i + 2], b"PS");
            i += 2;
            if bytes[i..].starts_with(&[0x1b, 0x50]) {
                i += 4;
            }
            // Relative commands start where the last absolute move ended.
            let mut head: Option<(i64, i64)> = None;
            while i + 1 < bytes.len() {
                match &bytes[i..i + 2] {
                    b"PD" | b"PU" | b"PJ" | b"PF" => i += 2,
                    b"PE" => i += 4,
                    b"PA" => {
                        head = Some((
                            int(i + 2),
                            i64::from(u32::from_be_bytes(bytes[i + 6..i + 10].try_into().unwrap())),
                        ));
                        positions.push(head.unwrap());
                        i += 10;
                    }
                    b"PR" => {
                        let (x, y) = head.expect("relative move without a start");
                        head = Some((x + int(i + 2), y + int(i + 6)));
                        positions.push(head.unwrap());
                        i += 10;
                    }
                    b"PB" => {
                        // Circle around head + (dx, dy) through the head.
                        assert_eq!(&bytes[i + 2..i + 10], [0; 8]);
                        let (x, y) = head.expect("circle without a start");
                        let (cx, cy) = (x + int(i + 10), y + int(i + 14));
                        let r = (((x - cx).pow(2) + (y - cy).pow(2)) as f64).sqrt().ceil() as i64;
                        positions.extend([(cx - r, cy), (cx + r, cy), (cx, cy - r), (cx, cy + r)]);
                        i += 18;
                    }
                    [0x1b, 0x53] | [0x1b, 0x4a] => i += 4,
                    [0x1b, _] => break,
                    other => panic!("unknown vector command {other:?} at {i}"),
                }
            }
            start = i;
        }
        positions
    }

    #[test]
    fn objects_beyond_the_canvas_are_not_lasered_after_clipping() {
        // Page 100×50 mm. The workspace only shows the page; an object at
        // x = 150 was cut and engraved anyway (audit 1.0.4, M2).
        let page = |extra: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="10" y="10" width="20" height="20" fill="black" stroke="red"/>{extra}</svg>"#
            )
        };
        let outside = r#"<rect x="150" y="10" width="20" height="20" fill="black" stroke="red"/>"#;
        let clipped = crate::svg_import::clip_to_canvas(&page(outside)).expect("reaches beyond");
        for operation in [Operation::Cut, Operation::Engrave] {
            let job = |svg: String| {
                let project = Project {
                    svg,
                    x_mm: 100.0,
                    y_mm: 100.0,
                    width_mm: 100.0,
                    height_mm: 50.0,
                    operation,
                    ..Default::default()
                };
                prepare(&project)
                    .unwrap()
                    .jobs
                    .into_iter()
                    .map(|j| j.bytes)
                    .collect::<Vec<_>>()
            };
            assert!(job(page(outside)) != job(page("")), "{operation:?}");
            assert!(job(clipped.clone()) == job(page("")), "{operation:?}");
        }
        // An object half on the page is cut at the page edge (x = 200 mm on
        // the bed) plus half the stroke width and half a pixel (0.63 mm), so
        // outlines flush with the edge stay whole.
        let half = crate::svg_import::clip_to_canvas(&page(
            r#"<path d="M50 40H150" fill="none" stroke="red"/>"#,
        ))
        .unwrap();
        let project = Project {
            svg: half,
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 100.0,
            height_mm: 50.0,
            ..Default::default()
        };
        let edge = (200.7 / 25.4 * MACHINE_DPI).ceil() as i64;
        for job in prepare(&project).unwrap().jobs {
            for (x, _) in head_positions(&job.bytes) {
                assert!(x <= edge, "{x} > {edge}");
            }
        }
    }

    #[test]
    fn every_vector_command_keeps_the_head_on_the_bed() {
        let max_x = i64::from(raw(BED_WIDTH));
        let max_y = i64::from(MAX_RAW_Y);
        let on_bed = |bytes: &[u8]| {
            let positions = head_positions(bytes);
            assert!(!positions.is_empty());
            for (x, y) in positions {
                assert!(
                    (0..=max_x).contains(&x) && (0..=max_y).contains(&y),
                    "{x}, {y}"
                );
            }
        };
        // Lines, a circle (circle command), a gentle curve (joint curve) near
        // the edges of the bed.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="990mm" height="590mm" viewBox="0 0 990 590"><path d="M0 0L990 0L990 590L0 590Z" fill="none" stroke="red"/><circle cx="20" cy="20" r="10" fill="none" stroke="red"/><path d="M100 300C300 100 600 500 980 300" fill="none" stroke="red"/></svg>"#;
        let project = Project {
            svg: svg.into(),
            x_mm: 5.0,
            y_mm: 5.0,
            width_mm: 990.0,
            height_mm: 590.0,
            ..Default::default()
        };
        let prepared = prepare(&project).unwrap();
        let has = |needle: &[u8]| {
            prepared
                .jobs
                .iter()
                .any(|j| j.bytes.windows(needle.len()).any(|w| w == needle))
        };
        assert!(has(b"PJPB"), "circle command");
        assert!(has(b"PE"), "joint curve");
        for job in &prepared.jobs {
            on_bed(&job.bytes);
        }
        // LaserScript with `set` between two lines, first path deleted: the
        // second path still starts with a move (see the audit, refuted).
        let source = "move(10, 10); line(20, 10); set('power', 30); line(20, 20);";
        let path = std::env::temp_dir().join(format!("visicut-head-{}.ls", std::process::id()));
        std::fs::write(&path, source).unwrap();
        let imported = crate::import::read_file(&path);
        let _ = std::fs::remove_file(&path);
        let mut project = Project {
            svg: imported.unwrap().svg,
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 10.0,
            height_mm: 10.0,
            cut_order: CutOrder::VisiCut,
            ..Default::default()
        };
        for job in &prepare(&project).unwrap().jobs {
            on_bed(&job.bytes);
        }
        project = crate::compose::remove_objects(&project, &[0]).unwrap();
        for job in &prepare(&project).unwrap().jobs {
            let bytes = &job.bytes;
            on_bed(bytes);
            let first_move = bytes.windows(2).position(|w| w == b"PA").unwrap();
            let first_line = bytes.windows(2).position(|w| w == b"PR").unwrap();
            assert!(first_move < first_line, "a move comes first");
        }
    }

    #[test]
    fn laser_script_keeps_its_order_and_its_power_per_path() {
        // Right square first with 30 %, then the left one with the step's
        // power: VisiCut runs the script for the job and does not reorder it.
        let source = "move(20, 0); line(30, 0); line(30, 10); line(20, 10); line(20, 0); \
                      set('power', 30); move(0, 0); line(10, 0); line(10, 10); line(0, 10); line(0, 0);";
        let path = std::env::temp_dir().join(format!(
            "visicut-laserscript-order-{}.ls",
            std::process::id()
        ));
        std::fs::write(&path, source).unwrap();
        let imported = crate::import::read_file(&path);
        let _ = std::fs::remove_file(&path);
        let project = Project {
            svg: imported.unwrap().svg,
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 30.0,
            height_mm: 10.0,
            power_percent: 60.0,
            speed_percent: 20.0,
            cut_order: CutOrder::VisiCut,
            ..Default::default()
        };
        let bytes = &prepare(&project).unwrap().jobs[0].bytes;
        let find = |needle: &[u8]| bytes.windows(needle.len()).position(|w| w == needle);
        // 60 % for the first square, then 30 %.
        let first = find(&[0x1b, 0x4a, 0x02, 0x58]).expect("60 %");
        let second = find(&[0x1b, 0x4a, 0x01, 0x2c]).expect("30 %");
        assert!(first < second);
        // The first move goes to the right square (x = 120 mm, whole pixels).
        let x = |at: usize| u32::from_be_bytes(bytes[at + 2..at + 6].try_into().unwrap());
        let moves: Vec<u32> = (0..bytes.len() - 1)
            .filter(|&i| &bytes[i..i + 2] == b"PA")
            .map(x)
            .collect();
        assert_eq!(moves[0], (120.0_f64 / 25.4 * 500.0) as u32 * 8);
        assert_eq!(moves[1], (100.0_f64 / 25.4 * 500.0) as u32 * 8);
    }

    #[test]
    fn mixed_selection_encodes_separate_jobs_engrave_before_cut_with_separate_settings() {
        let p = mixed();
        let job = prepare(&p).unwrap();
        assert_eq!(job.jobs.len(), 2);
        assert_eq!(job.jobs[0].operation, Operation::Engrave);
        assert_eq!(job.jobs[1].operation, Operation::Cut);
        // Both device jobs start at the home position top right.
        let starts: Vec<_> = job.timeline.runs.iter().map(|r| r.from_mm).collect();
        assert_eq!(starts, [HOME_MM, HOME_MM]);
        assert!(job.jobs[0].bytes.windows(2).any(|b| b == [0x1b, 0x30]));
        assert!(!job.jobs[0].bytes.windows(2).any(|b| b == [0x1b, 0x56]));
        assert!(job.jobs[1].bytes.windows(2).any(|b| b == [0x1b, 0x56]));
        assert!(job.steps[1].description.contains("1 Vektorpfade"));
        assert!(
            job.jobs[0]
                .bytes
                .windows(4)
                .any(|b| b == [0x1b, 0x53, 2, 188])
        );
        assert!(
            job.jobs[1]
                .bytes
                .windows(4)
                .any(|b| b == [0x1b, 0x53, 0, 80])
        );
        for output in &job.jobs {
            assert_framing(&output.bytes);
        }
        assert!(
            (job.estimated_seconds - job.steps.iter().map(|s| s.estimated_seconds).sum::<f64>())
                .abs()
                < 0.001
        );
        let image = tiny_skia::Pixmap::decode_png(&job.preview_png).unwrap();
        assert!(
            image
                .pixels()
                .iter()
                .any(|p| p.red() > 150 && p.blue() < 100)
        );
        assert!(
            image
                .pixels()
                .iter()
                .any(|p| p.blue() > 150 && p.red() < 100)
        );
        let loaded: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        let reloaded = prepare(&loaded).unwrap();
        for (a, b) in job.jobs.iter().zip(&reloaded.jobs) {
            assert_eq!(a.bytes, b.bytes);
        }
    }

    #[test]
    fn parts_keep_their_own_place_and_assignment_and_share_one_job_per_operation() {
        // Part 1: the mixed drawing (engrave + cut steps) at 10/10; part 2:
        // a plain rectangle cut as a whole at 200/100.
        let mut p = mixed();
        p.part_name = "gemischt".into();
        let single = mixed();
        let job_single = prepare(&single).unwrap();
        p.add_part(crate::project::Part {
            name: "rechteck".into(),
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10"><rect x="1" y="1" width="18" height="8" fill="none" stroke="red"/></svg>"#.into(),
            x_mm: 200.0,
            y_mm: 100.0,
            width_mm: 20.0,
            height_mm: 10.0,
            operation: Operation::Cut,
            power_percent: 60.0,
            speed_percent: 5.0,
            passes: 1,
            steps: Vec::new(),
            raster: RasterSettings::default(),
            ignore_filters: Vec::new(),
            source_file: None,
            parametric: None,
            text: None,
            rotation_deg: 0.0,
            clip_to_bed: None,
        }).unwrap();
        assert_eq!(p.part_count(), 2);
        assert_eq!(p.active_part, 1);
        let job = prepare(&p).unwrap();
        // Still one engrave and one cut job; the cut job holds both parts.
        assert_eq!(job.jobs.len(), 2);
        assert_eq!(job.jobs[1].operation, Operation::Cut);
        assert_eq!(job.steps.len(), 3);
        assert!(job.jobs[1].bytes.len() > job_single.jobs[1].bytes.len());
        // The preview covers both parts (10..220 × 10..110 mm).
        let image = tiny_skia::Pixmap::decode_png(&job.preview_png).unwrap();
        let ratio = image.width() as f32 / image.height() as f32;
        assert!((ratio - 210.0 / 100.0).abs() < 0.05, "{ratio}");
        // Selecting the first part swaps the assignments back.
        p.select_part(0);
        assert_eq!(p.part_name, "gemischt");
        assert_eq!(p.steps.len(), 2);
        assert_eq!(p.parts[0].name, "rechteck");
        let reloaded: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(prepare(&reloaded).unwrap().jobs[1].bytes, job.jobs[1].bytes);
        // A part outside the bed blocks sending and names the part.
        p.parts[0].x_mm = 990.0;
        assert!(matches!(
            prepare(&p),
            Err(LttError::Project(crate::project::ProjectError::PartOutsideBed(name)))
                if name == "rechteck"
        ));
        p.remove_active_part();
        assert_eq!(p.part_name, "rechteck");
        assert!(p.parts.is_empty());
        p.remove_active_part();
        assert!(!p.has_artwork());
    }

    #[test]
    fn parameter_sets_of_a_cut_step_share_one_cutting_order() {
        use crate::project::JobStep;
        let mut cut = JobStep {
            objects: vec![0, 1],
            power_percent: 50.0,
            speed_percent: 8.0,
            ..JobStep::new(Operation::Cut)
        };
        cut.additional.push(ParameterSet {
            power_percent: 20.0,
            speed_percent: 30.0,
            passes: 1,
        });
        let project = Project {
            width_mm: 30.0,
            height_mm: 20.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="20mm" viewBox="0 0 30 20"><rect x="1" y="1" width="28" height="18" fill="none" stroke="red"/><rect x="5" y="5" width="8" height="5" fill="none" stroke="red"/></svg>"#.into(),
            steps: vec![cut],
            ..Default::default()
        };
        let job = prepare(&project).unwrap();
        // The inner rectangle is cut first, with both sets, then the outline with both sets.
        let speeds: Vec<u16> = job.jobs[0]
            .bytes
            .windows(4)
            .filter(|w| w[..2] == [0x1b, 0x53])
            .map(|w| u16::from_be_bytes([w[2], w[3]]))
            .collect();
        // (50 %, 8 %) comes first because of the HashMap order of the Java
        // properties (bucket 4 before 12), not because it is the first set.
        assert_eq!(speeds, vec![80, 300, 80, 300]);
        assert_eq!(job.timeline.programs.len(), 1);
        assert_eq!(job.steps[0].parameter_sets, 2);
    }

    #[test]
    fn every_cut_order_prepares_a_framed_job_with_its_own_order() {
        // A frame with a hole, listed outside first, and a small square.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="300mm" height="100mm" viewBox="0 0 300 100"><rect x="10" y="10" width="80" height="80" fill="none" stroke="red"/><rect x="200" y="10" width="10" height="10" fill="none" stroke="red"/><circle cx="50" cy="50" r="10" fill="none" stroke="red"/></svg>"#;
        let mut bytes = Vec::new();
        for order in CutOrder::ALL {
            let project = Project {
                cut_order: order,
                width_mm: 300.0,
                height_mm: 100.0,
                svg: svg.into(),
                ..Default::default()
            };
            let job = prepare(&project).unwrap();
            assert!(job.warnings.is_empty(), "{order:?}: {:?}", job.warnings);
            assert_framing(&job.jobs[0].bytes);
            bytes.push(job.jobs[0].bytes.clone());
        }
        // „Wie in der Datei“ and „Nächster Pfad“ cut the frame before its
        // hole, so they differ from the inner-first orders.
        assert_ne!(bytes[2], bytes[1]);
        assert_ne!(bytes[3], bytes[1]);
        assert_ne!(bytes[4], bytes[2]);
    }

    #[test]
    fn shortest_travel_is_the_default_and_reduces_time() {
        assert_eq!(Project::default().cut_order, CutOrder::ShortestTravel);
        // Parts at alternating heights: the inner-first sweep zigzags across.
        let mut body = String::new();
        for i in 0..6 {
            let (x, y) = (5 + i * 90, if i % 2 == 0 { 5 } else { 150 });
            body += &format!(
                r#"<rect x="{x}" y="{y}" width="40" height="40" fill="none" stroke="red"/><circle cx="{}" cy="{}" r="8" fill="none" stroke="red"/>"#,
                x + 20,
                y + 20
            );
        }
        let visicut = Project {
            cut_order: CutOrder::VisiCut,
            width_mm: 600.0,
            height_mm: 200.0,
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="600mm" height="200mm" viewBox="0 0 600 200">{body}</svg>"#
            ),
            ..Default::default()
        };
        let default_job = prepare(&visicut).unwrap();
        assert!(default_job.warnings.is_empty());
        let nearest = Project {
            cut_order: CutOrder::ShortestTravel,
            ..visicut
        };
        let job = prepare(&nearest).unwrap();
        assert!(job.warnings.is_empty(), "{:?}", job.warnings);
        assert!(
            job.estimated_seconds < default_job.estimated_seconds * 0.9,
            "{} vs {}",
            job.estimated_seconds,
            default_job.estimated_seconds
        );
        assert_framing(&job.jobs[0].bytes);
    }

    #[test]
    fn duplicate_lines_are_cut_once_only_when_enabled() {
        // Two adjacent squares share their middle edge.
        let project = Project {
            width_mm: 60.0,
            height_mm: 30.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="30mm" viewBox="0 0 60 30"><rect x="5" y="5" width="20" height="20" fill="none" stroke="red"/><rect x="25" y="5" width="20" height="20" fill="none" stroke="red"/></svg>"#.into(),
            remove_duplicate_lines: false,
            ..Default::default()
        };
        let plain = prepare(&project).unwrap();
        assert!(!plain.steps[0].description.contains("doppelte"));
        let deduped = prepare(&Project {
            remove_duplicate_lines: true,
            ..project.clone()
        })
        .unwrap();
        assert!(
            deduped.steps[0]
                .description
                .contains("1 doppelte Abschnitte (20 mm) entfernt"),
            "{}",
            deduped.steps[0].description
        );
        assert!(deduped.estimated_seconds < plain.estimated_seconds);
        assert_framing(&deduped.jobs[0].bytes);
        // Without duplicates the option changes nothing.
        let single = Project {
            svg: project.svg.replace(r#"<rect x="25""#, r#"<rect x="35""#),
            ..project
        };
        assert_eq!(
            prepare(&single).unwrap().jobs[0].bytes,
            prepare(&Project {
                remove_duplicate_lines: true,
                ..single.clone()
            })
            .unwrap()
            .jobs[0]
                .bytes
        );
    }

    fn three_modes() -> Project {
        let mut p = mixed();
        p.name = "Muster mit sehr langem Namen äöü".into();
        p.svg = p.svg.replace(
            "<text x=\"15\" y=\"10\">ignored</text>",
            "<path d=\"M15 10L25 10\" stroke=\"black\"/>",
        );
        p.steps.push(crate::project::JobStep {
            objects: vec![2],
            power_percent: 5.0,
            speed_percent: 60.0,
            passes: 2,
            ..crate::project::JobStep::new(Operation::Mark)
        });
        p
    }

    /// Start points (X, Y in machine steps) of the raster lines of a job.
    fn raster_starts(bytes: &[u8]) -> Vec<(i32, i32)> {
        let int = |at: usize| i32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let mut starts = Vec::new();
        let mut i = bytes.windows(2).position(|w| w == [0x1b, 0x43]).unwrap();
        while i + 14 <= bytes.len() {
            if bytes[i] == 0x1b && (bytes[i + 1] == 0x30 || bytes[i + 1] == 0x31) {
                starts.push((int(i + 6), int(i + 10)));
                i += 6 + int(i + 2) as usize;
            } else {
                i += 1;
            }
        }
        starts
    }

    #[test]
    fn outline_cuts_only_the_border_of_the_covered_area() {
        // Two overlapping squares: four sides each without outline, one ring with.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="30mm" viewBox="0 0 50 30"><rect x="5" y="5" width="20" height="20" fill="none" stroke="red"/><rect x="15" y="5" width="20" height="20" fill="none" stroke="red"/></svg>"#;
        let job = |outline| {
            let project = Project {
                svg: svg.into(),
                x_mm: 100.0,
                y_mm: 100.0,
                width_mm: 50.0,
                height_mm: 30.0,
                steps: vec![crate::project::JobStep {
                    objects: vec![0, 1],
                    outline,
                    ..crate::project::JobStep::new(Operation::Cut)
                }],
                // The overlapping edges stay, only the outline merges them.
                remove_duplicate_lines: false,
                ..Default::default()
            };
            prepare(&project).unwrap()
        };
        let (plain, outlined) = (job(false), job(true));
        assert!(
            plain.description.starts_with("2 Vektorpfade"),
            "{}",
            plain.description
        );
        assert!(
            outlined.description.starts_with("1 Vektorpfade"),
            "{}",
            outlined.description
        );
        assert!(outlined.description.contains("Nur Umriss"));
        assert!(outlined.estimated_seconds < plain.estimated_seconds);
        assert_framing(&outlined.jobs[0].bytes);
    }

    #[test]
    fn engrave_resolution_sets_the_pitch_and_the_line_spacing() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10"><rect x="2" y="2" width="16" height="6" fill="black"/></svg>"#;
        for (dpi, pitch) in [
            (500, 8u8),
            (1000, 4),
            (333, 12),
            (250, 16),
            (200, 20),
            (166, 24),
        ] {
            let project = Project {
                svg: svg.into(),
                x_mm: 100.0,
                y_mm: 100.0,
                width_mm: 20.0,
                height_mm: 10.0,
                operation: Operation::Engrave,
                raster: RasterSettings {
                    dpi,
                    bidirectional: false,
                    ..RasterSettings::default()
                },
                ..Default::default()
            };
            let job = prepare(&project).unwrap();
            assert_eq!(
                job.warnings.is_empty(),
                dpi == 500,
                "{dpi}: {:?}",
                job.warnings
            );
            let bytes = &job.jobs[0].bytes;
            assert_framing(bytes);
            // ESC D right after the copy counter, then the material radius.
            assert!(
                bytes
                    .windows(9)
                    .any(|w| w == [0x1b, 0x51, 0, 0, 0x1b, 0x44, pitch, 0x1b, 0x52]),
                "{dpi}"
            );
            let starts = raster_starts(bytes);
            // 6 mm of rows, one row per pitch machine steps (1/4000 inch).
            let expected = 6.0 / 25.4 * 4000.0 / f64::from(pitch);
            assert!(
                (starts.len() as f64 - expected).abs() <= 2.0,
                "{dpi}: {}",
                starts.len()
            );
            let pitch = i32::from(pitch);
            for pair in starts.windows(2) {
                assert_eq!(pair[0].1 - pair[1].1, pitch, "{dpi}");
            }
            assert!(starts.iter().all(|(x, _)| x % pitch == 0), "{dpi}");
            // The first row lies at the top of the black rectangle (102 mm).
            let top_mm = 600.0 - f64::from(starts[0].1) / 4000.0 * 25.4;
            assert!(
                (top_mm - 102.0).abs() < 25.4 / f64::from(dpi) + 1e-6,
                "{dpi}: {top_mm}"
            );
            assert!(
                job.description.contains(&format!("{dpi} DPI")),
                "{}",
                job.description
            );
        }
    }

    #[test]
    fn engravings_of_one_job_need_the_same_resolution() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10"><rect x="2" y="2" width="6" height="6" fill="black"/><rect x="12" y="2" width="6" height="6" fill="black"/></svg>"#;
        let step = |operation, object, dpi| crate::project::JobStep {
            objects: vec![object],
            raster: RasterSettings {
                dpi,
                ..RasterSettings::default()
            },
            ..crate::project::JobStep::new(operation)
        };
        let project = |steps| Project {
            svg: svg.into(),
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 20.0,
            height_mm: 10.0,
            steps,
            ..Default::default()
        };
        let mixed = project(vec![
            step(Operation::Engrave, 0, 500),
            step(Operation::Engrave, 1, 1000),
        ]);
        assert!(prepare(&mixed).is_err());
        // Engraving and 3D engraving are separate files unless sent as one.
        let separate = project(vec![
            step(Operation::Engrave, 0, 500),
            step(Operation::Engrave3d, 1, 250),
        ]);
        let job = prepare(&separate).unwrap();
        assert_eq!(job.jobs.len(), 2);
        assert!(prepare_with(&separate, true).is_err());
        let invalid = RasterSettings {
            dpi: 300,
            ..RasterSettings::default()
        };
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn single_job_holds_all_operations_and_switches_the_raster_mode() {
        // Engrave, 3D engrave (same object), mark and cut in one file.
        let mut p = three_modes();
        p.steps.push(crate::project::JobStep {
            objects: vec![1],
            power_percent: 30.0,
            ..crate::project::JobStep::new(Operation::Engrave3d)
        });
        let separate = prepare(&p).unwrap();
        assert_eq!(separate.jobs.len(), 4);
        let single = prepare_with(&p, true).unwrap();
        assert_eq!(single.jobs.len(), 1);
        let job = &single.jobs[0];
        assert!(
            job.name.starts_with("Job_") && job.name.len() <= 15,
            "{}",
            job.name
        );
        assert_framing(&job.bytes);
        let at = |pattern: &[u8]| job.bytes.windows(pattern.len()).position(|w| w == pattern);
        // 8 bits per pixel for the 3D engraving, rasters before the vector mode.
        let mode_3d = at(&[0x1b, 0x4d, 0x02]).expect("3D-Modus");
        let vector = at(&[0x1b, 0x56]).expect("Vektormodus");
        assert!(mode_3d < vector);
        // Same steps, estimates and simulation as the separate jobs except
        // that the head no longer returns home between operations.
        assert_eq!(single.steps.len(), separate.steps.len());
        assert!(single.estimated_seconds <= separate.estimated_seconds);
        let from_home = single
            .timeline
            .runs
            .iter()
            .filter(|r| r.from_mm == HOME_MM)
            .count();
        assert_eq!(from_home, 1);
    }

    #[test]
    fn three_modes_have_distinct_prefixed_files_and_ordered_simulation() {
        // Pfadrichtung wie in VisiCut.
        let p = Project {
            cut_order: CutOrder::VisiCut,
            ..three_modes()
        };
        let job = prepare(&p).unwrap();
        assert_eq!(job.jobs.len(), 3);
        for (i, prefix) in ["Engrav_", "Mark_", "Cut_"].iter().enumerate() {
            let output = &job.jobs[i];
            assert!(output.name.starts_with(prefix));
            assert!(output.name.len() <= 15);
            assert!(output.name.is_ascii());
            assert_eq!(output.bytes[10] as usize, output.name.len());
            assert_eq!(
                &output.bytes[11..11 + output.name.len()],
                output.name.as_bytes()
            );
            assert_framing(&output.bytes);
        }
        assert!(
            job.jobs[1]
                .bytes
                .windows(4)
                .any(|b| b == [0x1b, 0x4a, 0, 50])
        );
        assert_eq!(job.timeline.programs.len(), 3);
        // Engrave, mark and cut once each: vector passes are interleaved per
        // path like in Java and belong to the single run of their program.
        assert_eq!(job.timeline.runs.len(), 3);
        assert_eq!(job.timeline.programs[1].operation, Operation::Mark);
        assert!(
            job.timeline.programs[1]
                .motions
                .iter()
                .any(|m| m.kind == MotionKind::Mark)
        );
        for run in &job.timeline.runs {
            assert!(run.start_seconds <= run.entry_end_seconds);
            assert!(run.entry_end_seconds <= run.end_seconds);
        }
        assert_eq!(
            job.estimated_seconds,
            job.timeline.runs.last().unwrap().end_seconds
        );
        let mark = job.timeline.programs[1]
            .motions
            .iter()
            .find(|m| m.kind == MotionKind::Mark)
            .unwrap();
        assert!((mark.to_mm[0] - mark.from_mm[0] - 10.0).abs() < 0.06);
        let saved: Project = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        let again = prepare(&saved).unwrap();
        for (a, b) in job.jobs.iter().zip(&again.jobs) {
            assert_eq!(a.bytes, b.bytes);
        }
        let mut mark_only = p.clone();
        mark_only.steps.retain(|s| s.operation == Operation::Mark);
        assert_eq!(prepare(&mark_only).unwrap().jobs.len(), 1);
        mark_only.steps[0].objects.clear();
        assert!(prepare(&mark_only).is_err());
    }

    #[test]
    fn batch_transfer_stops_on_error_and_reports_already_sent_names() {
        let job = prepare(&three_modes()).unwrap();
        let mut calls = 0;
        let error = transmit_jobs_with(&job.jobs, |_, _, _| {
            calls += 1;
            if calls == 2 {
                Err(LttError::NoConnection)
            } else {
                Ok(())
            }
        })
        .unwrap_err()
        .to_string();
        assert_eq!(calls, 2);
        assert!(error.contains(&job.jobs[0].name));
        assert!(error.contains(&job.jobs[1].name));
        assert!(!error.contains(&job.jobs[2].name));
        let sent = transmit_jobs_with(&job.jobs, |_, _, _| Ok(())).unwrap();
        assert_eq!(
            sent,
            job.jobs.iter().map(|j| j.name.clone()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn tcp_batch_uses_three_connections_with_exact_framed_payloads() {
        use std::io::Read;
        let job = prepare(&three_modes()).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let receiver = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            let mut payloads = Vec::new();
            while payloads.len() < 3 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // On macOS accepted sockets inherit the listener's
                        // non-blocking mode; the read below must block.
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        let mut bytes = Vec::new();
                        stream.read_to_end(&mut bytes).unwrap();
                        payloads.push(bytes);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "Missing batch connection"
                        );
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            payloads
        });
        let sent = transmit_jobs_paced(
            "127.0.0.1",
            port,
            &job.jobs,
            Duration::from_secs(5),
            Duration::from_millis(10),
        )
        .unwrap();
        assert_eq!(sent.len(), 3);
        let received = receiver.join().unwrap();
        assert_eq!(received.len(), 3);
        for (bytes, output) in received.iter().zip(&job.jobs) {
            assert_eq!(*bytes, output.bytes);
        }
    }

    #[test]
    fn next_file_waits_until_the_laser_closed_the_previous_connection() {
        use std::io::Read;
        let job = prepare(&three_modes()).unwrap();
        assert!(job.jobs.len() >= 2);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let receiver = std::thread::spawn(move || {
            // A slow controller: it reads the first file, keeps the
            // connection open a while and only then closes it. No second
            // connection may be waiting before that.
            let (mut first, _) = listener.accept().unwrap();
            first
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut bytes = Vec::new();
            first.read_to_end(&mut bytes).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            listener.set_nonblocking(true).unwrap();
            if listener.accept().is_ok() {
                // Old behaviour: the next file is already knocking.
                return Err("second connection while the first was still open");
            }
            let closed = Instant::now();
            drop(first);
            listener.set_nonblocking(false).unwrap();
            let (mut second, _) = listener.accept().unwrap();
            let gap = closed.elapsed();
            second.set_nonblocking(false).unwrap();
            second
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut rest = Vec::new();
            second.read_to_end(&mut rest).unwrap();
            drop(second);
            // Further files: read them so the sender can finish.
            for _ in 2..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut more = Vec::new();
                stream.read_to_end(&mut more).unwrap();
            }
            Ok((bytes, gap))
        });
        // On failure the receiver stops listening and later files fail;
        // its verdict comes first.
        let sent = transmit_jobs_paced(
            "127.0.0.1",
            port,
            &job.jobs,
            Duration::from_secs(5),
            Duration::from_millis(100),
        );
        let (bytes, gap) = receiver.join().unwrap().unwrap();
        sent.unwrap();
        assert_eq!(bytes, job.jobs[0].bytes);
        assert!(gap >= Duration::from_millis(100), "{gap:?}");
    }

    #[test]
    fn close_wait_ends_at_its_limit_when_the_laser_keeps_the_connection() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let holder = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_secs(2));
            drop(stream);
        });
        let start = Instant::now();
        transmit_waiting("127.0.0.1", port, b"x", Some(Duration::from_millis(300))).unwrap();
        let waited = start.elapsed();
        assert!(waited >= Duration::from_millis(300), "{waited:?}");
        assert!(waited < Duration::from_millis(1500), "{waited:?}");
        holder.join().unwrap();
    }

    #[test]
    fn estimates_quantized_cut_distance_speed_and_passes() {
        let mut p = Project { x_mm: 0.0, y_mm: 0.0, width_mm: 100.0, height_mm: 10.0,
            speed_percent: 10.0, cut_order: CutOrder::VisiCut,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="10mm" viewBox="0 0 100 10"><path d="M0 0L100 0" stroke="black"/></svg>"#.into(), ..Default::default() };
        // Travel from home (top right) to the start of the line, then the
        // Java estimate: distance plus acceleration distance v²/a at 2000 mm/s²,
        // plus the controller's dwell at the start of the contour.
        let entry = 1000.0 / crate::timeline::TRAVEL_MM_S;
        let pierce = p.machine.pierce_delay_ms / 1000.0;
        assert!(pierce > 0.0);
        let expected = |v: f64| entry + (100.0 + (v * v / 2000.0).sqrt()) / v + pierce;
        let one = prepare(&p).unwrap().estimated_seconds;
        assert!((one - expected(33.8677)).abs() < 0.003, "{one}");
        p.speed_percent = 20.0;
        let faster = prepare(&p).unwrap().estimated_seconds;
        assert!((faster - expected(67.7354)).abs() < 0.003, "{faster}");
        // Java joins the line and its second pass into one path there and
        // back: no travel in between, the reversal is a corner, one start.
        p.passes = 2;
        let twice = prepare(&p).unwrap().estimated_seconds;
        assert!(
            (twice - (2.0 * faster - entry - pierce)).abs() < 0.003,
            "{twice}"
        );
        p.machine.pierce_delay_ms = 0.0;
        p.passes = 1;
        let without = prepare(&p).unwrap().estimated_seconds;
        assert!((faster - without - pierce).abs() < 1e-9);
    }

    #[test]
    fn raster_time_scales_with_passes_and_includes_line_overhead() {
        let mut p = mixed();
        p.steps.remove(0);
        let one = prepare(&p).unwrap();
        assert!(one.estimated_seconds > 5.0 / 25.4 * RASTER_DPI * 0.1);
        p.steps[0].passes = 3;
        let three = prepare(&p).unwrap();
        let program = &three.timeline.programs[0];
        let return_time = (program.end_mm[0] - program.start_mm[0])
            .hypot(program.end_mm[1] - program.start_mm[1])
            / 338.677;
        assert!(
            (three.estimated_seconds
                - one.estimated_seconds
                - 2.0 * (program.duration_seconds + return_time))
                .abs()
                < 0.001
        );
        assert_eq!(
            one.timeline.programs[0].motions.len(),
            program.motions.len()
        );
    }

    #[test]
    fn rejects_empty_duplicate_stale_and_invalid_step_selections() {
        let mut p = mixed();
        p.steps[0].objects.clear();
        p.steps[1].objects.clear();
        assert!(matches!(prepare(&p), Err(LttError::NothingSelected)));
        // As in VisiCut, one object may be processed by several steps.
        let mut p = mixed();
        p.steps[0].objects = vec![1];
        assert_eq!(prepare(&p).unwrap().jobs.len(), 2);
        let mut p = mixed();
        p.steps[0].objects = vec![1000];
        assert!(prepare(&p).is_err());
        let mut p = mixed();
        p.steps[1].speed_percent = 0.0;
        assert!(prepare(&p).is_err());
    }

    #[test]
    fn job_names_count_utf16_units_like_java() {
        assert_eq!(device_job_name("Cut", "A😀B"), "Cut_A__B");
        assert_eq!(device_job_name("Cut", "Ärger Straße"), "Cut__rger_Stra_");
        assert_eq!(
            device_job_name("Engrav", "ein sehr langer name"),
            "Engrav_ein_sehr"
        );
    }

    #[test]
    fn framing_checksum_length_and_no_autorun() {
        let prepared = prepare(&sample()).unwrap();
        assert_framing(&prepared.jobs[0].bytes);
    }

    fn assert_framing(bytes: &[u8]) {
        assert!(bytes.starts_with(b"LTT\x1bv\x01\x01\x02"));
        assert!(bytes.windows(3).any(|b| b == [0x1b, 0x4f, 0]));
        let n = bytes.len();
        assert_eq!(
            u32::from_be_bytes(bytes[n - 4..].try_into().unwrap()) as usize,
            n
        );
        assert_eq!(
            u16::from_be_bytes(bytes[n - 6..n - 4].try_into().unwrap()),
            bytes[..n - 6]
                .iter()
                .fold(0u16, |s, b| s.wrapping_add(*b as u16))
        );
        assert_eq!(&bytes[n - 10..n - 6], b"\x1bBYE");
    }
    #[test]
    fn coordinates_match_java_driver_conversion() {
        let mut bytes = Vec::new();
        pair(
            &mut bytes,
            Axis {
                rotary_radius_mm: None,
            },
            196,
            393,
        );
        // Java casts bedHeight*4000/25.4 to int, scales 500-DPI coordinates by eight.
        assert_eq!(bytes, [0, 0, 6, 32, 0, 1, 100, 208]);
    }
    #[test]
    fn compression_escapes_magic_and_splits_long_runs() {
        assert_eq!(compress(&[1, 1, 1, 0xc0, 2]), [0xc3, 1, 0xc1, 0xc0, 2]);
        assert_eq!(compress(&[0xff; 64]), [0xff, 0xff, 0xc1, 0xff]);
    }

    #[test]
    fn encodes_profile_speed_directly_as_tenths_of_percent() {
        let p = Project {
            speed_percent: 9.0,
            ..sample()
        };
        let prepared = prepare(&p).unwrap();
        let bytes = &prepared.jobs[0].bytes;
        assert!(bytes.windows(4).any(|b| b == [0x1b, 0x53, 0, 90]));
        let mut settings_bytes = Vec::new();
        settings(&mut settings_bytes, 20.0, 100.0);
        assert_eq!(&settings_bytes[..4], [0x1b, 0x53, 3, 232]);
    }
    #[test]
    fn rejects_zero_power_and_wrong_machine_dimensions() {
        let mut p = sample();
        p.power_percent = 0.0;
        assert!(prepare(&p).is_err());
        p.power_percent = 20.0;
        p.bed_height_mm = 400.0;
        assert!(prepare(&p).is_err());
    }
    #[test]
    fn raster_job_contains_compressed_scanlines() {
        let p = Project { operation: Operation::Engrave, width_mm: 10.0, height_mm: 6.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="60"><rect x="20" y="20" width="60" height="20" fill="black"/></svg>"#.into(), ..sample() };
        let prepared = prepare(&p).unwrap();
        assert!(prepared.jobs[0].bytes.windows(2).any(|b| b == [0x1b, 0x30]));
        assert!(prepared.description.contains("Gravurzeilen"));
    }
    #[test]
    fn accepted_overflow_is_cut_off_at_the_bed_edge() {
        let oversized = |operation: Operation, paint: &str| Project {
            operation,
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 800.0,
            height_mm: 800.0,
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="800mm" height="800mm" viewBox="0 0 800 800"><rect x="100" y="550" width="100" height="100" {paint}/><rect x="100" y="700" width="50" height="50" {paint}/></svg>"#
            ),
            ..sample()
        };
        for (operation, paint) in [
            (Operation::Cut, r#"fill="none" stroke="black""#),
            (Operation::Engrave, r#"fill="black""#),
        ] {
            let mut p = oversized(operation, paint);
            assert!(prepare(&p).is_err());
            p.clip_to_bed = Some(p.consent_now());
            let prepared = prepare(&p).unwrap_or_else(|e| panic!("{operation:?}: {e}"));
            assert!(
                prepared
                    .warnings
                    .iter()
                    .any(|w| w.contains("abgeschnitten")),
                "{:?}",
                prepared.warnings
            );
            // Nothing of the job reaches past the bed.
            let max_y = prepared
                .timeline
                .programs
                .iter()
                .flat_map(|p| &p.motions)
                .filter(|m| m.kind != MotionKind::Travel)
                .flat_map(|m| [m.from_mm[1], m.to_mm[1]])
                .fold(0.0, f64::max);
            assert!(
                max_y > 500.0 && max_y <= BED_HEIGHT + 1e-6,
                "{operation:?}: {max_y}"
            );
        }
    }
    #[test]
    fn scaling_to_the_bed_leaves_room_for_the_engrave_shift() {
        // 1200 mm wide engraving: scaled to fit, x = 0 would be too close
        // to the edge for the line shift (TooCloseToEdge).
        let mut p = Project {
            operation: Operation::Engrave,
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 1200.0,
            height_mm: 10.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="1200mm" height="10mm" viewBox="0 0 1200 10"><rect width="10" height="10" fill="black"/><rect x="1190" width="10" height="10" fill="black"/></svg>"#.into(),
            ..sample()
        };
        let margin = engrave_margin_mm(&p);
        assert!(margin > 0.0 && margin < 10.0, "{margin}");
        let mut at_edge = p.clone();
        at_edge.scale_to_bed(0.0);
        assert!(matches!(prepare(&at_edge), Err(LttError::TooCloseToEdge)));
        p.scale_to_bed(margin);
        assert!(prepare(&p).is_ok(), "{:?}", p.content_extent());
        assert!(p.x_mm >= margin - 1e-3, "{}", p.x_mm);
    }
    #[test]
    fn rotary_circumference_counts_the_drawing_not_the_page() {
        // Diameter 20 mm (62.8 mm around), page 50 × 50 mm, the rectangle
        // inside reaches from y = 0 to 150 mm (audit 1.0.3, M5).
        let p = Project {
            operation: Operation::Cut,
            rotary_axis: true,
            rotary_diameter_mm: 20.0,
            x_mm: 100.0,
            y_mm: 0.0,
            width_mm: 50.0,
            height_mm: 50.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="50mm" viewBox="0 0 50 50"><rect x="10" y="0" width="20" height="150" fill="none" stroke="black"/></svg>"#.into(),
            ..sample()
        };
        assert!(matches!(
            prepare(&p),
            Err(LttError::TallerThanCircumference { .. })
        ));
        let mut fits = p.clone();
        fits.svg = fits.svg.replace(r#"height="150""#, r#"height="40""#);
        assert!(prepare(&fits).is_ok(), "{:?}", prepare(&fits).err());
    }
    #[test]
    fn engravings_at_the_edge_are_moved_inside() {
        let engraving = |x_mm: f32, width_mm: f32| Project {
            operation: Operation::Engrave,
            x_mm,
            y_mm: 100.0,
            width_mm,
            height_mm: 20.0,
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width_mm}mm" height="20mm" viewBox="0 0 {width_mm} 20"><rect width="{width_mm}" height="20" fill="black"/></svg>"#
            ),
            ..sample()
        };
        // Left edge: refused; right edge: the margin is a little larger
        // than the encoder needs (whole bytes). Moved 1 mm inside, both work.
        assert!(matches!(
            prepare(&engraving(0.0, 50.0)),
            Err(LttError::TooCloseToEdge)
        ));
        for (x_mm, shift) in [(0.0, 1.0), (950.0, -1.0)] {
            let mut p = engraving(x_mm, 50.0);
            let edge = engravings_at_edge(&p);
            assert_eq!(edge.len(), 1, "{x_mm}");
            let moved = edge[0].shift_mm.unwrap();
            assert!((moved - shift).abs() < 1e-3, "{x_mm}: {moved}");
            p.x_mm += moved;
            assert!(engravings_at_edge(&p).is_empty());
            assert!(prepare(&p).is_ok(), "{x_mm}: {:?}", prepare(&p).err());
        }
        // Inside, cuts, accepted cutting off and overflow are not asked.
        assert!(engravings_at_edge(&engraving(100.0, 50.0)).is_empty());
        let mut cut = engraving(0.0, 50.0);
        cut.operation = Operation::Cut;
        assert!(engravings_at_edge(&cut).is_empty());
        let mut clipped = engraving(0.0, 50.0);
        clipped.clip_to_bed = Some(clipped.consent_now());
        assert!(engravings_at_edge(&clipped).is_empty());
        assert!(engravings_at_edge(&engraving(-10.0, 50.0)).is_empty());
        // Too wide for 1 mm on both sides: no move offered.
        let wide = engravings_at_edge(&engraving(0.0, 1000.0));
        assert!(wide.len() == 1 && wide[0].shift_mm.is_none());
    }
    #[test]
    fn a_motif_moved_right_up_to_the_bed_edge_can_be_cut() {
        // Uneven sizes: in f32 mm most of them end up a hair past the edge.
        for i in 1..4 {
            let i = i as f32;
            let (w, h, k) = (71.3 + 3.17 * i, 53.9 + 2.71 * i, 0.37 + 0.029 * i);
            let mut p = Project {
                width_mm: w * k,
                height_mm: h * k,
                svg: format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect x="7.13" y="5.39" width="{}" height="11.7"/></svg>"#,
                    w / 3.0
                ),
                ..sample()
            };
            let [left, top, right, bottom] = p.content_at(0.0, 0.0);
            for (x, y) in [(-left, -top), (1000.0 - right, 600.0 - bottom)] {
                (p.x_mm, p.y_mm) = (x, y);
                assert!(prepare(&p).is_ok(), "{i}: {x} {y}");
            }
            // Clearly past the edge is still refused.
            p.x_mm += 0.05;
            assert!(prepare(&p).is_err(), "{i}");
        }
    }
    #[test]
    fn a_job_starts_at_the_bed_corner_beside_ignored_objects() {
        // The outer rect is ignored and lies past the bed's corner.
        let mut p = Project {
            x_mm: -20.0,
            y_mm: -10.0,
            width_mm: 100.0,
            height_mm: 50.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><g><rect width="100" height="50"/><rect x="21" y="10" width="20" height="10"/></g></svg>"#.into(),
            ..sample()
        };
        for operation in [Operation::Cut, Operation::Engrave] {
            let mut step = crate::project::JobStep::new(operation);
            step.objects = vec![1];
            p.steps = vec![step];
            assert!(prepare(&p).is_ok(), "{operation:?}");
        }
        p.steps[0].objects = vec![0, 1];
        assert!(prepare(&p).is_err());
        // The same for a drawing without a size: ignoring the outer rect
        // must not move or stretch the inner one.
        p.svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="100" height="50"/><rect x="21" y="10" width="20" height="10"/></svg>"#.into();
        p.steps[0].operation = Operation::Cut;
        p.steps[0].objects = vec![1];
        for (x, y, fits) in [
            (-21.0, -10.0, true),
            (-21.1, -10.0, false),
            (959.0, 580.0, true),
            (959.1, 580.0, false),
        ] {
            (p.x_mm, p.y_mm) = (x, y);
            assert_eq!(prepare(&p).is_ok(), fits, "{x} {y}");
        }
    }
    #[test]
    fn engravings_cut_off_at_the_edge_are_reported() {
        let engraving = |x_mm: f32| {
            Project {
            operation: Operation::Engrave,
            part_name: "Platte".into(),
            x_mm,
            y_mm: 100.0,
            width_mm: 50.0,
            height_mm: 20.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="20mm" viewBox="0 0 50 20"><rect width="50" height="20" fill="black"/></svg>"#.into(),
            ..sample()
        }
        };
        // Near the edge but on the bed: refused without consent, so no
        // hint; with consent cut off and reported.
        let mut p = engraving(0.0);
        assert!(matches!(prepare(&p), Err(LttError::TooCloseToEdge)));
        assert!(trimmed_engravings(&p).is_empty());
        p.clip_to_bed = Some(p.consent_now());
        let trimmed = trimmed_engravings(&p);
        assert_eq!(trimmed.len(), 1);
        assert_eq!(trimmed[0].name, "Platte");
        let [left, top, right, bottom] = trimmed[0].margins[0];
        assert!(left == 0.0 && right > 0.0 && top == 100.0 && bottom == 120.0);
        assert!(prepare(&p).is_ok());
        // Where it fits without consent, consent cuts nothing off (N2 of
        // the 1.0.3 audit: 0.1 mm from the edge).
        for x_mm in [0.1, 100.0, 1000.0 - 50.0 - 0.6] {
            let mut inside = engraving(x_mm);
            assert!(prepare(&inside).is_ok(), "{x_mm}");
            inside.clip_to_bed = Some(inside.consent_now());
            assert!(trimmed_engravings(&inside).is_empty(), "{x_mm}");
        }
        // A cut is not an engraving.
        let mut cut = engraving(0.0);
        cut.operation = Operation::Cut;
        cut.clip_to_bed = Some(cut.consent_now());
        assert!(trimmed_engravings(&cut).is_empty());
    }
    #[test]
    fn engraving_rows_outside_the_bed_in_y_are_refused() {
        // The stroke reaches 1 mm beyond the placement box, which itself
        // fits the bed; Java asserts 0 <= y <= yMax for every raster row.
        let stroked = |y_mm: f32, rotary_axis: bool| {
            Project {
            operation: Operation::Engrave,
            x_mm: 100.0,
            y_mm,
            width_mm: 20.0,
            height_mm: 10.0,
            rotary_axis,
            rotary_diameter_mm: 100.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10"><rect width="20" height="10" fill="black" stroke="black" stroke-width="2"/></svg>"#.into(),
            ..sample()
        }
        };
        for (y_mm, rotary) in [(0.0, false), (590.0, false), (0.0, true)] {
            let error = prepare(&stroked(y_mm, rotary)).err().map(|e| e.to_string());
            assert!(
                error.as_deref().is_some_and(|e| e.contains("Bettrand")),
                "y = {y_mm} mm, rotary {rotary}: {error:?}"
            );
        }
        let inside = prepare(&stroked(5.0, false)).unwrap();
        assert!(inside.jobs[0].bytes.windows(2).any(|b| b == [0x1b, 0x30]));

        let axis = Axis::xy();
        assert_eq!(axis.raster_row(0, 8), Some(MAX_RAW_Y as u32));
        assert_eq!(
            axis.raster_row(MAX_RAW_Y / 8, 8),
            Some(MAX_RAW_Y as u32 % 8)
        );
        assert_eq!(axis.raster_row(MAX_RAW_Y / 8 + 1, 8), None);
        assert_eq!(axis.raster_row(-1, 8), None);
        assert_eq!(axis.raster_row(i32::MAX, 8), None);
        let mut out = Vec::new();
        assert!(raster_pair(&mut out, axis, -1, 10, 8).is_err());
        assert!(out.is_empty());
        // Header bounds stay on the axis instead of wrapping around.
        assert_eq!(axis.bounding(-1.0), 0);
        assert_eq!(axis.bounding(601.0), raw(BED_HEIGHT));
    }
    #[test]
    fn rotary_axis_uses_rotation_steps_centre_reference_and_radius() {
        fn has(bytes: &[u8], pattern: &[u8]) -> bool {
            bytes.windows(pattern.len()).any(|b| b == pattern)
        }
        let xy = prepare(&sample()).unwrap();
        assert!(has(&xy.jobs[0].bytes, &[0x1b, 0x61, 0, 0x1b, 0x4d, 0]));
        assert!(has(&xy.jobs[0].bytes, &[0x1b, 0x52, 0x10, 0x68]));
        assert!(xy.warnings.is_empty());

        let p = Project {
            rotary_axis: true,
            rotary_diameter_mm: 100.0,
            ..sample()
        };
        let rotary = prepare(&p).unwrap();
        let bytes = &rotary.jobs[0].bytes;
        assert!(has(bytes, &[0x1b, 0x61, 0x15, 0x1b, 0x4d, 0x10]));
        // Radius 50 mm in 0.01 mm.
        assert!(has(bytes, &[0x1b, 0x52, 0x13, 0x88]));
        // Bounding box of the contours; Y as rotation steps on a 314.16 mm
        // circumference instead of 4000-DPI machine units.
        let b =
            Bounds::of_points(geometry::contours(&p).unwrap().iter().flatten().copied()).unwrap();
        let axis = Axis::of(&p);
        assert!(axis.bounding(b.max[1]) < raw(b.max[1]));
        let mut bbox = vec![0x1b, 0x6c];
        dword(&mut bbox, raw(b.min[0]));
        dword(&mut bbox, axis.bounding(b.min[1]));
        dword(&mut bbox, raw(b.max[0]) - raw(b.min[0]));
        dword(&mut bbox, axis.bounding(b.max[1]) - axis.bounding(b.min[1]));
        assert!(has(bytes, &bbox));
        let mut absolute = Vec::new();
        pair(&mut absolute, Axis::of(&p), 100, 500);
        assert_eq!(absolute[4..], 517i32.to_be_bytes()); // 25.4 mm
        assert_eq!(Axis::of(&p).relative(-10), -10);
        assert!(rotary.warnings[0].contains("Adjust rotary temp"));
        assert_framing(bytes);

        let too_small = Project {
            rotary_diameter_mm: 10.0,
            ..p.clone()
        };
        assert!(matches!(
            prepare(&too_small),
            Err(LttError::TallerThanCircumference { .. })
        ));
        let invalid = Project {
            rotary_diameter_mm: 4.0,
            ..p
        };
        assert!(
            prepare(&invalid)
                .err()
                .unwrap()
                .to_string()
                .contains("Durchmesser")
        );
    }
    fn has(bytes: &[u8], pattern: &[u8]) -> bool {
        bytes.windows(pattern.len()).any(|b| b == pattern)
    }

    #[test]
    fn engraving_options_direction_order_3d_and_parameter_sets() {
        use crate::project::{JobStep, ParameterSet};
        use crate::raster::{Dithering, RasterSettings};
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="4mm" viewBox="0 0 20 4"><defs><linearGradient id="g"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient></defs><rect width="20" height="4" fill="url(#g)"/></svg>"##;
        let base = Project {
            svg: svg.into(),
            width_mm: 20.0,
            height_mm: 4.0,
            x_mm: 100.0,
            y_mm: 100.0,
            ..Default::default()
        };
        let step = |operation, raster| JobStep {
            objects: vec![0],
            raster,
            ..crate::project::JobStep::new(operation)
        };
        let one_way = RasterSettings {
            dithering: Dithering::FloydSteinberg,
            bidirectional: false,
            ..Default::default()
        };
        let p = Project {
            steps: vec![step(Operation::Engrave, one_way)],
            ..base.clone()
        };
        let bytes = &prepare(&p).unwrap().jobs[0].bytes;
        assert!(has(bytes, &[0x1b, 0x30]) && !has(bytes, &[0x1b, 0x31]));

        let both = RasterSettings {
            bidirectional: true,
            ..one_way
        };
        let p = Project {
            steps: vec![step(Operation::Engrave, both)],
            ..base.clone()
        };
        let job = prepare(&p).unwrap();
        assert!(has(&job.jobs[0].bytes, &[0x1b, 0x31]));
        let raster: Vec<_> = job.timeline.programs[0]
            .motions
            .iter()
            .filter(|m| m.kind == MotionKind::Raster)
            .collect();
        assert!(
            raster[0].to_mm[0] > raster[0].from_mm[0] && raster[1].to_mm[0] < raster[1].from_mm[0]
        );

        let up = RasterSettings {
            bottom_up: true,
            ..one_way
        };
        let p = Project {
            steps: vec![step(Operation::Engrave, up)],
            ..base.clone()
        };
        let job = prepare(&p).unwrap();
        let rows: Vec<f64> = job.timeline.programs[0]
            .motions
            .iter()
            .filter(|m| m.kind == MotionKind::Raster)
            .map(|m| m.from_mm[1])
            .collect();
        assert!(rows.windows(2).all(|w| w[1] < w[0]));

        // 3D: own file, eight bits per pixel, power ramps with darkness.
        let mut deep = step(Operation::Engrave3d, RasterSettings::default());
        deep.additional.push(ParameterSet {
            power_percent: 40.0,
            speed_percent: 50.0,
            passes: 2,
        });
        let p = Project {
            steps: vec![step(Operation::Engrave, one_way), deep],
            ..base.clone()
        };
        let job = prepare(&p).unwrap();
        assert_eq!(job.jobs.len(), 2);
        assert!(job.jobs[1].name.starts_with("Eng3D_"));
        let bytes = &job.jobs[1].bytes;
        assert!(has(bytes, &[0x1b, 0x4d, 0x02]));
        assert!(has(bytes, &[0x1b, 0x53, 0x03, 0xe8]) && has(bytes, &[0x1b, 0x53, 0x01, 0xf4]));
        assert_eq!(job.steps[1].parameter_sets, 2);
        // One program per parameter set; the second runs twice.
        assert_eq!(job.timeline.programs.len(), 3);
        assert_eq!(job.timeline.runs.len(), 4);
        assert!(job.steps[1].description.contains("3D"));
        assert_framing(bytes);
    }

    #[test]
    fn rule_steps_select_by_colour_with_rest_and_ignore() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="20mm" viewBox="0 0 30 20"><rect x="1" y="1" width="28" height="18" fill="none" stroke="#ff0000"/><rect x="5" y="5" width="8" height="5" fill="black"/><path d="M15 10L25 10" stroke="#00ff00"/><path d="M15 15L25 15" stroke="#0000ff"/></svg>"##;
        let mut p = Project {
            svg: svg.into(),
            width_mm: 30.0,
            height_mm: 20.0,
            ..Default::default()
        };
        let fau = crate::mapping::predefined()
            .into_iter()
            .find(|p| p.name.starts_with("FAU: rot"))
            .unwrap();
        let fau = &fau;
        for rule in &fau.rules {
            p.steps.push(crate::project::JobStep {
                filters: rule.filters.clone(),
                rest: rule.rest,
                ..crate::project::JobStep::new(rule.operation)
            });
        }
        p.ignore_filters = fau.ignore.clone();
        let job = prepare(&p).unwrap();
        let operations: Vec<_> = job.jobs.iter().map(|j| j.operation).collect();
        assert_eq!(
            operations,
            [Operation::Engrave, Operation::Mark, Operation::Cut]
        );
        assert!(job.steps[2].description.contains("1 Vektorpfade"));
        let saved: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(prepare(&saved).unwrap().jobs[2].bytes, job.jobs[2].bytes);
    }

    #[test]
    fn processing_preview_colours_outlines_and_engravings_as_drawn() {
        // A dark rectangle and an outline rectangle engraved, a line cut.
        let p = Project {
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 100.0,
            height_mm: 50.0,
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="5" y="5" width="20" height="40" fill="black"/><rect x="30" y="5" width="20" height="40" fill="none" stroke="black"/><path d="M60 25 L95 25" stroke="black"/></svg>"#.into(),
            steps: vec![
                crate::project::JobStep { objects: vec![0, 1], ..crate::project::JobStep::new(Operation::Engrave) },
                crate::project::JobStep { objects: vec![2], ..crate::project::JobStep::new(Operation::Cut) },
            ],
            ..Default::default()
        };
        let png = processing_preview(&p).unwrap();
        let image = tiny_skia::Pixmap::decode_png(&png).unwrap();
        let at = |x_mm: f32, y_mm: f32| {
            let s = image.width() as f32 / 100.0;
            image
                .pixel((x_mm * s) as u32, (y_mm * s) as u32)
                .unwrap()
                .demultiply()
        };
        // The dark area in the engrave colour; the outline stays an outline,
        // as the raster engraves exactly what is drawn.
        assert_eq!(at(40.0, 25.0).alpha(), 0);
        let inside = at(15.0, 25.0);
        assert_eq!(
            (inside.red(), inside.green(), inside.blue()),
            (35, 113, 210)
        );
        assert!(inside.alpha() > 200);
        // On the cut line: red; next to it: empty.
        let cut = at(77.0, 25.0);
        assert!(
            cut.red() > 150 && cut.blue() < 100 && cut.alpha() > 100,
            "{cut:?}"
        );
        assert_eq!(at(77.0, 40.0).alpha(), 0);
    }

    #[test]
    fn objects_without_a_rule_are_grey_and_named_before_sending() {
        let rule = |color: &str| {
            Some(vec![crate::mapping::Filter {
                attribute: crate::mapping::Attribute::Color,
                value: color.into(),
                compare: false,
                inverted: false,
            }])
        };
        let mut p = Project {
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 100.0,
            height_mm: 50.0,
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><path d="M5 10 L95 10" stroke="#ff0000"/><path d="M5 40 L95 40" stroke="#000000"/></svg>"##.into(),
            steps: vec![crate::project::JobStep {
                filters: rule("#ff0000"),
                ..crate::project::JobStep::new(Operation::Cut)
            }],
            ..Default::default()
        };
        // Painted pixels in a band around a line, with their colour.
        let line = |p: &Project, y_mm: f32| {
            let image = tiny_skia::Pixmap::decode_png(&processing_preview(p).unwrap()).unwrap();
            let y = (y_mm * image.width() as f32 / 100.0) as u32;
            (0..image.width())
                .map(|x| image.pixel(x, y).unwrap().demultiply())
                .filter(|c| c.alpha() > 200)
                .map(|c| (c.red(), c.green(), c.blue()))
                .collect::<Vec<_>>()
        };
        let red = line(&p, 10.0);
        let grey = line(&p, 40.0);
        assert!(red.iter().all(|c| *c == (220, 52, 52)));
        assert!(grey.iter().all(|c| *c == (140, 140, 140)));
        // Dashed: about half of the solid line.
        assert!(grey.len() > red.len() / 4 && grey.len() < red.len() * 3 / 4);
        let hint = crate::mapping::unmatched_hint(1);
        assert_eq!(prepare(&p).unwrap().warnings, std::slice::from_ref(&hint));
        // The part that is not the active one is named too.
        let mut two = p.clone();
        two.part_name = "Rahmen".into();
        let mut other = two.active();
        other.name = "Innen".into();
        other.y_mm = 100.0;
        other.steps.clear();
        two.add_part(other).unwrap();
        assert_eq!(prepare(&two).unwrap().warnings, [format!("Rahmen: {hint}")]);
        // Nothing matches at all: still shown in grey, but nothing to send.
        let mut none = p.clone();
        none.steps[0].filters = rule("#00ff00");
        assert!(!line(&none, 10.0).is_empty());
        assert!(matches!(prepare(&none), Err(LttError::NothingSelected)));
        // A picture has no contours: a grey area, the red line stays red.
        let mut pixels = tiny_skia::Pixmap::new(4, 4).unwrap();
        pixels.fill(tiny_skia::Color::BLACK);
        let data = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            pixels.encode_png().unwrap(),
        );
        let mut picture = p.clone();
        picture.svg = p.svg.replace(
            r##"<path d="M5 40 L95 40" stroke="#000000"/>"##,
            &format!(r#"<image x="5" y="30" width="20" height="15" href="data:image/png;base64,{data}"/>"#),
        );
        assert!(line(&picture, 10.0).iter().all(|c| *c == (220, 52, 52)));
        assert!(line(&picture, 40.0).contains(&(205, 205, 205)));
        // The rest is cut: nothing left over.
        p.steps.push(crate::project::JobStep {
            rest: true,
            ..crate::project::JobStep::new(Operation::Cut)
        });
        assert!(line(&p, 40.0).iter().all(|c| *c == (220, 52, 52)));
        assert!(prepare(&p).unwrap().warnings.is_empty());
    }

    #[test]
    fn missing_material_and_zero_power_are_named() {
        let mut p = mixed();
        p.material.clear();
        assert!(matches!(
            require_material(&p),
            Err(LttError::MaterialMissing)
        ));
        p.material = "Acryl".into();
        assert!(require_material(&p).is_ok());
        p.steps[1].power_percent = 0.0;
        assert!(matches!(
            prepare(&p),
            Err(LttError::ZeroPower(Operation::Engrave))
        ));
        // The FAU mark profiles use 0.01 %: sent as the smallest step, 0.1 %.
        p.steps[1].power_percent = 0.01;
        let prepared = prepare(&p).unwrap();
        assert!(
            prepared.warnings.iter().any(|w| w.contains("0,1 %")),
            "{:?}",
            prepared.warnings
        );
        assert!(
            prepared.jobs[0]
                .bytes
                .windows(4)
                .any(|b| b == [0x1b, 0x4a, 0, 1])
        );
    }

    #[test]
    fn tcp_transfer_delivers_exact_bytes() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let receiver = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).unwrap();
            bytes
        });
        transmit("127.0.0.1", port, b"test job").unwrap();
        assert_eq!(receiver.join().unwrap(), b"test job");
    }

    #[test]
    fn connection_errors_name_address_and_local_network_permission() {
        // Bind and drop to get a local port nobody listens on.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let refused = transmit("127.0.0.1", port, b"x").unwrap_err().to_string();
        assert!(refused.contains(&format!("127.0.0.1:{port}")), "{refused}");
        assert!(!refused.contains("Lokales Netzwerk"), "{refused}");
        let address: std::net::SocketAddr = "10.188.64.39:9100".parse().unwrap();
        let blocked = LttError::Connect {
            address,
            error: std::io::ErrorKind::HostUnreachable.into(),
        }
        .to_string();
        assert!(blocked.starts_with("Keine Verbindung zu 10.188.64.39:9100"));
        assert_eq!(
            blocked.contains("Lokales Netzwerk"),
            cfg!(target_os = "macos")
        );
    }

    #[test]
    fn right_shift_moves_bits_towards_the_end() {
        let mut bytes = [0b1000_0001, 0b1111_0000, 0];
        right_shift(&mut bytes, 3);
        assert_eq!(bytes, [0b0001_0000, 0b0011_1110, 0]);
        let mut bytes = [1, 2, 3];
        right_shift(&mut bytes, 8);
        assert_eq!(bytes, [0, 1, 2]);
        let mut back = [0b0001_0000, 0b0011_1110, 0];
        left_shift(&mut back, 3);
        assert_eq!(back, [0b1000_0001, 0b1111_0000, 0]);
    }

    #[test]
    fn machine_table_and_step_shift_move_engrave_lines() {
        let machine = MachineSettings::default();
        // FAU table: truncated like getEngraveShiftPixels in the Java driver.
        assert_eq!(engrave_shift_px(&machine, 10.0, 0), 0);
        assert_eq!(engrave_shift_px(&machine, 100.0, 0), 2);
        assert_eq!(engrave_shift_px(&machine, 100.0, -3), -1);
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="2mm" viewBox="0 0 20 2"><rect x="5" width="5" height="2"/></svg>"#;
        let project = |shift: [f32; 10]| Project {
            svg: svg.into(),
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 20.0,
            height_mm: 2.0,
            operation: Operation::Engrave,
            speed_percent: 100.0,
            raster: RasterSettings {
                dithering: crate::raster::Dithering::Threshold,
                ..RasterSettings::default()
            },
            machine: MachineSettings {
                engrave_shift: shift,
                ..MachineSettings::default()
            },
            ..Default::default()
        };
        let fau = prepare(&project(crate::project::FAU_ENGRAVE_SHIFT)).unwrap();
        let none = prepare(&project([-4.0; 10])).unwrap();
        let forward = prepare(&project([8.0; 10])).unwrap();
        assert_ne!(fau.jobs[0].bytes, none.jobs[0].bytes);
        assert_ne!(none.jobs[0].bytes, forward.jobs[0].bytes);
    }

    #[test]
    fn curve_acceleration_is_configurable_and_experimental() {
        let mut p = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40"><path d="M5 20C5 0 55 0 55 20S5 40 5 20" fill="none" stroke="black"/></svg>"#.into(),
            x_mm: 10.0,
            y_mm: 10.0,
            width_mm: 60.0,
            height_mm: 40.0,
            speed_percent: 100.0,
            ..Default::default()
        };
        let standard = prepare(&p).unwrap();
        assert!(standard.warnings.is_empty());
        p.machine.curve_acceleration_mm_s2 = crate::project::FIRMWARE_CURVE_ACCELERATION;
        let gentle = prepare(&p).unwrap();
        assert!(gentle.warnings[0].contains("Experimentelle Kurvenbeschleunigung"));
        assert_ne!(standard.jobs[0].bytes, gentle.jobs[0].bytes);
        assert!(gentle.estimated_seconds > standard.estimated_seconds);
    }
}
