use crate::{i18n::tr, mapping::Filter, raster::RasterSettings, tr};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Why a project or its settings are not valid.
#[derive(Debug)]
pub enum ProjectError {
    EngraveShift,
    CurveAcceleration,
    PierceDelay,
    InvalidParameters,
    SpeedUnitMismatch,
    UnknownVersion,
    OutsideBed,
    NoDrawing,
    /// A further part without drawing or size.
    EmptyPart(String),
    PartOutsideBed(String),
    BedWidth,
    BedHeight,
    MotifWidth,
    MotifHeight,
    Thickness,
    Power,
    Speed,
    Passes,
    RotaryDiameter,
    Position,
    TooManySteps,
    TooManyParts,
    TooManyParameterSets,
    ExtraShift,
    RuleWithObjects,
    RestWithFilters,
    ObjectMissing,
    Svg(crate::svg::SvgError),
    Raster(crate::raster::RasterError),
    Mapping(crate::mapping::MappingError),
    Selection(crate::selection::SelectionError),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::EngraveShift => {
                tr("Zeilenversatz muss zwischen −400 und 400 (1/4000 Zoll) liegen")
            }
            Self::CurveAcceleration => {
                tr("Kurvenbeschleunigung muss zwischen 500 und 5000 mm/s² liegen")
            }
            Self::PierceDelay => {
                tr("Verweilzeit am Konturstart muss zwischen 0 und 1000 ms liegen")
            }
            Self::InvalidParameters => tr("Ungültige Parameter in einem Bearbeitungsschritt"),
            Self::SpeedUnitMismatch => tr("Geschwindigkeitseinheit passt nicht zur Projektversion"),
            Self::UnknownVersion => tr("Unbekannte Projektversion"),
            Self::OutsideBed => tr("Das Motiv liegt außerhalb des Arbeitsbetts"),
            Self::NoDrawing => tr("Zuerst eine SVG-Datei importieren"),
            Self::EmptyPart(name) => {
                return f.write_str(&tr!(
                    "Teil „{name}“ ist leer oder hat keine Größe",
                    name = name
                ));
            }
            Self::PartOutsideBed(name) => {
                return f.write_str(&tr!(
                    "Teil „{name}“ liegt außerhalb des Arbeitsbetts",
                    name = name
                ));
            }
            Self::BedWidth => tr("Bettbreite muss positiv und höchstens 100000 sein"),
            Self::BedHeight => tr("Betthöhe muss positiv und höchstens 100000 sein"),
            Self::MotifWidth => tr("Motivbreite muss positiv und höchstens 100000 sein"),
            Self::MotifHeight => tr("Motivhöhe muss positiv und höchstens 100000 sein"),
            Self::Thickness => tr("Materialstärke muss nichtnegativ und endlich sein"),
            Self::Power => tr("Leistung muss zwischen 0 und 100 % liegen"),
            Self::Speed => tr("Geschwindigkeit muss zwischen 0,1 und 100 % liegen"),
            Self::Passes => tr("Durchgänge müssen zwischen 1 und 100 liegen"),
            Self::RotaryDiameter => {
                tr("Durchmesser für die Rotationseinheit muss zwischen 5 und 1000 mm liegen")
            }
            Self::Position => tr("Position muss endlich sein"),
            Self::TooManySteps => tr("Höchstens 64 Bearbeitungsschritte sind zulässig"),
            Self::TooManyParts => {
                return f.write_str(&tr!(
                    "Höchstens {max} Teile je Projekt sind möglich",
                    max = MAX_PARTS
                ));
            }
            Self::TooManyParameterSets => tr("Höchstens 16 Parametersätze je Schritt"),
            Self::ExtraShift => {
                tr("Zusätzlicher Zeilenversatz muss zwischen −50 und 50 Pixeln liegen")
            }
            Self::RuleWithObjects => {
                tr("Regelschritte dürfen keine einzeln gewählten Objekte enthalten")
            }
            Self::RestWithFilters => tr("Ein Restschritt hat keine Filter"),
            Self::ObjectMissing => tr("Zuordnung verweist auf ein nicht vorhandenes SVG-Objekt"),
            Self::Svg(error) => return error.fmt(f),
            Self::Raster(error) => return error.fmt(f),
            Self::Mapping(error) => return error.fmt(f),
            Self::Selection(error) => return error.fmt(f),
        };
        f.write_str(text)
    }
}

impl std::error::Error for ProjectError {}

impl From<crate::svg::SvgError> for ProjectError {
    fn from(error: crate::svg::SvgError) -> Self {
        Self::Svg(error)
    }
}

impl From<crate::raster::RasterError> for ProjectError {
    fn from(error: crate::raster::RasterError) -> Self {
        Self::Raster(error)
    }
}

impl From<crate::mapping::MappingError> for ProjectError {
    fn from(error: crate::mapping::MappingError) -> Self {
        Self::Mapping(error)
    }
}

impl From<crate::selection::SelectionError> for ProjectError {
    fn from(error: crate::selection::SelectionError) -> Self {
        Self::Selection(error)
    }
}

impl From<ProjectError> for String {
    fn from(error: ProjectError) -> Self {
        error.to_string()
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "ProjectFile")]
pub struct Project {
    pub format_version: u32,
    pub name: String,
    pub svg: String,
    pub bed_width_mm: f32,
    pub bed_height_mm: f32,
    pub x_mm: f32,
    pub y_mm: f32,
    pub width_mm: f32,
    pub height_mm: f32,
    pub material: String,
    pub thickness_mm: f32,
    pub operation: Operation,
    pub power_percent: f32,
    pub speed_percent: f32,
    pub passes: u32,
    #[serde(default = "default_host")]
    pub hostname: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub steps: Vec<JobStep>,
    /// Rotary engraving: Y becomes the rotation of a cylinder of this diameter.
    #[serde(default)]
    pub rotary_axis: bool,
    #[serde(default = "default_rotary_diameter")]
    pub rotary_diameter_mm: f32,
    /// Raster options when the whole motif is engraved (no steps).
    #[serde(default = "RasterSettings::legacy")]
    pub raster: RasterSettings,
    /// Objects matching any of these filter sets are excluded from rest steps
    /// (VisiCut mappings to "ignore").
    #[serde(default)]
    pub ignore_filters: Vec<Vec<Filter>>,
    /// Order of vector paths; anything but the default is experimental.
    #[serde(default)]
    pub cut_order: CutOrder,
    /// Cut lines that run along an earlier line of the same step only once
    /// (default on; files without the field get the default).
    #[serde(default = "default_true")]
    pub remove_duplicate_lines: bool,
    /// Colour rules also match similar colours (e.g. after a CMYK to RGB
    /// conversion); default on, files without the field get the default.
    #[serde(default = "default_true")]
    pub similar_colors: bool,
    /// Machine-specific settings, copied from the selected device.
    #[serde(default)]
    pub machine: MachineSettings,
    /// Name of the active part (the file it came from). The fields `svg`,
    /// position, size, operation, parameters, `steps`, `raster` and
    /// `ignore_filters` above always belong to the active part.
    #[serde(default)]
    pub part_name: String,
    /// File the active part was imported from, for „Neu laden“.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_source_file: Option<String>,
    /// Template and values when the active part is a parametric SVG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_parametric: Option<Parametric>,
    /// Text and settings when the active part is an editable text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_text: Option<crate::compose::TextSource>,
    /// How far the active part is turned against its original drawing, see
    /// [`Part::rotation_deg`].
    #[serde(default, skip_serializing_if = "is_unturned")]
    pub part_rotation_deg: f64,
    /// Position of the active part in the list of all parts.
    #[serde(default)]
    pub active_part: usize,
    /// The user accepted that the active part's drawing is cut off at the
    /// bed edge; only what lies on the bed is processed. Each part has its
    /// own (see [`Part::clip_to_bed`]); asked again for every new part and
    /// session, never saved. The consent holds for the drawing and the
    /// overhang it was given for (see [`ClipConsent`]); read it with
    /// [`Project::clips`].
    #[serde(skip)]
    pub clip_to_bed: Option<ClipConsent>,
    /// The other parts, in list order without the active one. Like VisiCut's
    /// PlfParts each has its own position, size and assignment; all parts
    /// are lasered together, one LTT job per operation.
    #[serde(default)]
    pub parts: Vec<Part>,
}

/// One imported file on the bed with its own placement and assignment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub svg: String,
    pub x_mm: f32,
    pub y_mm: f32,
    pub width_mm: f32,
    pub height_mm: f32,
    pub operation: Operation,
    pub power_percent: f32,
    pub speed_percent: f32,
    pub passes: u32,
    #[serde(default)]
    pub steps: Vec<JobStep>,
    #[serde(default = "RasterSettings::legacy")]
    pub raster: RasterSettings,
    #[serde(default)]
    pub ignore_filters: Vec<Vec<Filter>>,
    /// File the part was imported from, for „Neu laden“.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    /// Template and values of a parametric SVG (VisiCut's ParametricPlfPart).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parametric: Option<Parametric>,
    /// Text and settings of an editable text part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<crate::compose::TextSource>,
    /// Degrees clockwise the part was turned so far (−180 to 180); the
    /// turn itself is already in `svg`. Only for showing the angle and for
    /// turning to an absolute one.
    #[serde(default, skip_serializing_if = "is_unturned")]
    pub rotation_deg: f64,
    /// The user accepted that this part is cut off at the bed edge (see
    /// [`Project::accept_clipping`]); never saved. Read it with
    /// [`Project::part_clips`].
    #[serde(skip)]
    pub clip_to_bed: Option<ClipConsent>,
}

/// What the user accepted when a part was allowed to be cut off at the bed
/// edge: this drawing, reaching this far past the bed. A changed drawing
/// (turned, arranged, reloaded, other text) or a larger overhang (moved,
/// enlarged) is asked again: otherwise copies or sides of the part the user
/// never saw cut off would silently be left out of the job (audit 1.0.4,
/// M1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipConsent {
    /// Hash of the drawing.
    drawing: u64,
    /// Overhang `[left, top, right, bottom]` in mm that was accepted.
    overhang: [f32; 4],
}

fn drawing_hash(svg: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    svg.hash(&mut hasher);
    hasher.finish()
}

/// A parametric SVG template with the current parameter values; the part's
/// drawing is rendered from it whenever a value changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parametric {
    pub template: String,
    /// `.psvg` syntax (`{expression}` in attributes) instead of `.parametric.svg`.
    pub psvg: bool,
    /// Folder for relative image links of the template.
    #[serde(default)]
    pub base_dir: String,
    pub values: Vec<(String, crate::import::ParameterValue)>,
    /// Part of a VisiCut project (PLF): the drawing is placed with the
    /// part's transform (`None`: its physical size) and cropped to its content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
}

/// Transform of a parametric part from a VisiCut project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// Affine matrix `[a, b, c, d, e, f]` from SVG user units to mm.
    pub transform: Option<[f64; 6]>,
}

/// Engrave shift table of the FAU device (`engraveShiftList`) for 10 %, 20 %,
/// …, 100 % speed, in 1/4000 inch.
pub const FAU_ENGRAVE_SHIFT: [f32; 10] = [
    -2.0, -4.0, -7.0, -10.0, -13.0, -15.0, -17.0, -19.0, -21.0, -23.0,
];
/// LibLaserCut's `tangentCurveMaxAcceleration` of the FAU device (mm/s²).
pub const LIBLASERCUT_CURVE_ACCELERATION: f64 = 2000.0;
/// Fixed ramp of the controller for joint curves: 0.1 g (mm/s²).
pub const FIRMWARE_CURVE_ACCELERATION: f64 = 981.0;

/// Settings that belong to one machine rather than to a job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MachineSettings {
    /// Line shift of engraving per speed 10 %, 20 %, …, 100 % in 1/4000 inch
    /// (8 units = one 500-DPI pixel). Each line is moved against its travel
    /// direction; the controller of an iLaser 4000 does not correct it itself.
    pub engrave_shift: [f32; 10],
    /// Acceleration for the speed planning of joint curves and the speed
    /// limit of circles (mm/s²). Values other than LibLaserCut's are
    /// experimental.
    pub curve_acceleration_mm_s2: f64,
    /// Dwell of the controller after reaching the start of a contour
    /// (`pddelay`), only used for the time estimate (ms).
    pub pierce_delay_ms: f64,
}

impl Default for MachineSettings {
    fn default() -> Self {
        Self {
            engrave_shift: FAU_ENGRAVE_SHIFT,
            curve_acceleration_mm_s2: LIBLASERCUT_CURVE_ACCELERATION,
            pierce_delay_ms: 50.0,
        }
    }
}

impl MachineSettings {
    pub fn validate(&self) -> Result<(), ProjectError> {
        if self
            .engrave_shift
            .iter()
            .any(|v| !v.is_finite() || !(-400.0..=400.0).contains(v))
        {
            return Err(ProjectError::EngraveShift);
        }
        if !self.curve_acceleration_mm_s2.is_finite()
            || !(500.0..=5000.0).contains(&self.curve_acceleration_mm_s2)
        {
            return Err(ProjectError::CurveAcceleration);
        }
        if !self.pierce_delay_ms.is_finite() || !(0.0..=1000.0).contains(&self.pierce_delay_ms) {
            return Err(ProjectError::PierceDelay);
        }
        Ok(())
    }

    /// The curve acceleration differs from LibLaserCut's (experimental).
    pub fn experimental_curves(&self) -> bool {
        (self.curve_acceleration_mm_s2 - LIBLASERCUT_CURVE_ACCELERATION).abs() > 1e-9
    }

    /// Interpolated table value for a speed, as `getEngraveShiftPixels` does
    /// before converting to pixels (1/4000 inch).
    pub fn engrave_shift_at(&self, speed_percent: f32) -> f32 {
        let table = &self.engrave_shift;
        if speed_percent < 10.0 {
            table[0]
        } else if speed_percent >= 100.0 {
            table[9]
        } else {
            let low = (speed_percent / 10.0) as usize - 1;
            let alpha = (speed_percent - (low + 1) as f32 * 10.0) / 10.0;
            table[low] * (1.0 - alpha) + table[low + 1] * alpha
        }
    }
}

/// Order of the vector paths of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutOrder {
    /// VisiCut's "inner first", byte for byte like Java (tests/java_parity);
    /// shown as "Klassisch".
    VisiCut,
    /// Default: still inner first, but always on to the nearest allowed path
    /// from the home position; closed contours may start at any vertex.
    #[default]
    ShortestTravel,
    /// VisiCut "FILE": the paths in the order of the drawing, unsorted.
    File,
    /// VisiCut "NEAREST": from the first path always on to the nearest one,
    /// regardless of inner contours.
    Nearest,
    /// VisiCut "SMALLEST_FIRST": by bounding box area, smallest first.
    SmallestFirst,
}

impl CutOrder {
    /// Menu order: the two inner-first orders, then VisiCut's other ones.
    pub const ALL: [CutOrder; 5] = [
        CutOrder::ShortestTravel,
        CutOrder::VisiCut,
        CutOrder::File,
        CutOrder::Nearest,
        CutOrder::SmallestFirst,
    ];
}

/// Project files without the field predate "Kürzeste Leerfahrten" and keep
/// the order they were sent with.
fn legacy_cut_order() -> CutOrder {
    CutOrder::VisiCut
}

/// Further power/speed settings applied to the same objects afterwards
/// (several LaserProperty entries of one VisiCut profile).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterSet {
    pub power_percent: f32,
    pub speed_percent: f32,
    pub passes: u32,
}

/// A processing step. Objects are selected explicitly (`objects`), by
/// filters (`filters`, an empty list selects everything) or as the rest not
/// selected by any other step (`rest`). No steps: the whole SVG is one job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobStep {
    pub operation: Operation,
    pub objects: Vec<usize>,
    pub power_percent: f32,
    pub speed_percent: f32,
    pub passes: u32,
    #[serde(default)]
    pub filters: Option<Vec<Filter>>,
    /// Further conditions of a rule: objects matching any of these belong to
    /// the step as well („oder“), e.g. black objects or images.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Vec<Filter>>,
    #[serde(default)]
    pub rest: bool,
    #[serde(default = "RasterSettings::legacy")]
    pub raster: RasterSettings,
    #[serde(default)]
    pub additional: Vec<ParameterSet>,
    /// Extra line shift of an engraving in 500-DPI pixels on top of the
    /// machine table; used by the engrave shift test pattern.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub engrave_shift_px: i32,
    /// Cutting and marking: only the boundary of the area all objects cover
    /// together (VisiCut's `useOutline`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub outline: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &i32) -> bool {
    *value == 0
}

impl JobStep {
    pub fn new(operation: Operation) -> Self {
        Self {
            operation,
            objects: Vec::new(),
            power_percent: 20.0,
            speed_percent: 100.0,
            passes: 1,
            filters: None,
            alternatives: Vec::new(),
            rest: false,
            raster: RasterSettings::default(),
            additional: Vec::new(),
            engrave_shift_px: 0,
            outline: false,
        }
    }

    /// All parameter sets in execution order.
    pub fn parameters(&self) -> Vec<ParameterSet> {
        std::iter::once(ParameterSet {
            power_percent: self.power_percent,
            speed_percent: self.speed_percent,
            passes: self.passes,
        })
        .chain(self.additional.iter().cloned())
        .collect()
    }
}

impl ParameterSet {
    pub fn validate(&self) -> Result<(), ProjectError> {
        if !self.power_percent.is_finite()
            || !(0.0..=100.0).contains(&self.power_percent)
            || !self.speed_percent.is_finite()
            || !(0.1..=100.0).contains(&self.speed_percent)
            || !(1..=100).contains(&self.passes)
        {
            return Err(ProjectError::InvalidParameters);
        }
        Ok(())
    }
}

// V1 stored a derived physical speed. V2 stores the controller percentage;
// read both explicitly so legacy values never silently change units.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectFile {
    format_version: u32,
    name: String,
    svg: String,
    bed_width_mm: f32,
    bed_height_mm: f32,
    x_mm: f32,
    y_mm: f32,
    width_mm: f32,
    height_mm: f32,
    material: String,
    thickness_mm: f32,
    operation: Operation,
    power_percent: f32,
    speed_percent: Option<f32>,
    speed_mm_s: Option<f32>,
    passes: u32,
    #[serde(default = "default_host")]
    hostname: String,
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default)]
    steps: Vec<JobStep>,
    #[serde(default)]
    rotary_axis: bool,
    #[serde(default = "default_rotary_diameter")]
    rotary_diameter_mm: f32,
    #[serde(default = "RasterSettings::legacy")]
    raster: RasterSettings,
    #[serde(default)]
    ignore_filters: Vec<Vec<Filter>>,
    #[serde(default = "legacy_cut_order")]
    cut_order: CutOrder,
    #[serde(default = "default_true")]
    remove_duplicate_lines: bool,
    #[serde(default = "default_true")]
    similar_colors: bool,
    #[serde(default)]
    machine: MachineSettings,
    #[serde(default)]
    part_name: String,
    #[serde(default)]
    part_source_file: Option<String>,
    #[serde(default)]
    part_parametric: Option<Parametric>,
    #[serde(default)]
    part_text: Option<crate::compose::TextSource>,
    #[serde(default)]
    part_rotation_deg: f64,
    #[serde(default)]
    active_part: usize,
    #[serde(default)]
    parts: Vec<Part>,
}

impl TryFrom<ProjectFile> for Project {
    type Error = ProjectError;

    fn try_from(file: ProjectFile) -> Result<Self, Self::Error> {
        let speed_percent = match (file.format_version, file.speed_percent, file.speed_mm_s) {
            (2, Some(percent), None) => percent,
            (1, None, Some(mm_s)) => {
                let factor = if file.operation == Operation::Engrave {
                    6.4
                } else {
                    1.0
                };
                mm_s / (338.677 * factor) * 100.0
            }
            (1 | 2, _, _) => {
                return Err(ProjectError::SpeedUnitMismatch);
            }
            _ => return Err(ProjectError::UnknownVersion),
        };
        Ok(Self {
            format_version: 2,
            name: file.name,
            svg: file.svg,
            bed_width_mm: file.bed_width_mm,
            bed_height_mm: file.bed_height_mm,
            x_mm: file.x_mm,
            y_mm: file.y_mm,
            width_mm: file.width_mm,
            height_mm: file.height_mm,
            material: file.material,
            thickness_mm: file.thickness_mm,
            operation: file.operation,
            power_percent: file.power_percent,
            speed_percent,
            passes: file.passes,
            hostname: file.hostname,
            port: file.port,
            steps: file.steps,
            rotary_axis: file.rotary_axis,
            rotary_diameter_mm: file.rotary_diameter_mm,
            raster: file.raster,
            ignore_filters: file.ignore_filters,
            cut_order: file.cut_order,
            remove_duplicate_lines: file.remove_duplicate_lines,
            similar_colors: file.similar_colors,
            machine: file.machine,
            part_name: file.part_name,
            part_source_file: file.part_source_file,
            part_parametric: file.part_parametric,
            part_text: file.part_text,
            part_rotation_deg: file.part_rotation_deg,
            active_part: file.active_part.min(file.parts.len()),
            clip_to_bed: None,
            parts: file.parts,
        })
    }
}

fn default_host() -> String {
    "lasercutter2".into()
}
fn default_port() -> u16 {
    9100
}
// VisiCut's default rotary diameter.
fn default_rotary_diameter() -> f32 {
    100.0
}
fn default_true() -> bool {
    true
}
fn is_unturned(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Operation {
    Cut,
    Engrave,
    Mark,
    /// Greyscale depth engraving (VisiCut Raster3dProfile).
    Engrave3d,
}

impl Operation {
    pub const ALL: [Operation; 4] = [Self::Engrave, Self::Engrave3d, Self::Mark, Self::Cut];
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Cut => "Cut",
            Self::Engrave => "Engrav",
            Self::Engrave3d => "Eng3D",
            Self::Mark => "Mark",
        }
    }
    pub fn order(self) -> u8 {
        match self {
            Self::Engrave => 0,
            Self::Engrave3d => 1,
            Self::Mark => 2,
            Self::Cut => 3,
        }
    }
    pub fn is_raster(self) -> bool {
        matches!(self, Self::Engrave | Self::Engrave3d)
    }
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format_version: 2,
            name: tr("Neues Projekt").into(),
            svg: String::new(),
            bed_width_mm: 1000.0,
            bed_height_mm: 600.0,
            x_mm: 10.0,
            y_mm: 10.0,
            width_mm: 100.0,
            height_mm: 60.0,
            material: "Material wählen".into(),
            thickness_mm: 3.0,
            operation: Operation::Cut,
            power_percent: 20.0,
            speed_percent: 10.0,
            passes: 1,
            hostname: default_host(),
            port: default_port(),
            steps: Vec::new(),
            rotary_axis: false,
            rotary_diameter_mm: default_rotary_diameter(),
            raster: RasterSettings::default(),
            ignore_filters: Vec::new(),
            cut_order: CutOrder::default(),
            remove_duplicate_lines: true,
            similar_colors: true,
            machine: MachineSettings::default(),
            part_name: String::new(),
            part_source_file: None,
            part_parametric: None,
            part_text: None,
            part_rotation_deg: 0.0,
            active_part: 0,
            clip_to_bed: None,
            parts: Vec::new(),
        }
    }
}

impl Project {
    pub fn validate(&self) -> Result<(), ProjectError> {
        self.validate_placement(false)
    }

    /// Like [`Self::validate`], but as if cutting off at the bed edge were
    /// accepted: only drawings that miss the bed entirely fail.
    pub fn validate_clipped(&self) -> Result<(), ProjectError> {
        self.validate_placement(true)
    }

    /// A drawing reaches past the bed and cutting it off there has not
    /// been accepted for its part yet; with it the project would be valid.
    pub fn needs_clipping(&self) -> bool {
        matches!(
            self.validate(),
            Err(ProjectError::OutsideBed | ProjectError::PartOutsideBed(_))
        ) && self.validate_clipped().is_ok()
    }

    /// Accepts cutting off at the bed edge for every part that reaches past
    /// it now. Parts added or imported later are asked again.
    pub fn accept_clipping(&mut self) {
        if !self.fits_bed(self.placed()) {
            self.clip_to_bed = Some(self.consent(self.placed()));
        }
        let mut parts = std::mem::take(&mut self.parts);
        for part in &mut parts {
            if !self.fits_bed(part.placed()) {
                part.clip_to_bed = Some(self.consent(part.placed()));
            }
        }
        self.parts = parts;
    }

    /// Placement of the active part.
    fn placed(&self) -> Placed<'_> {
        Placed {
            svg: &self.svg,
            steps: &self.steps,
            ignore_filters: &self.ignore_filters,
            x: self.x_mm,
            y: self.y_mm,
            width: self.width_mm,
            height: self.height_mm,
        }
    }

    /// Bed position `[left, top, right, bottom]` (mm) of what is processed
    /// of a part; ignored objects do not count.
    fn content(&self, placed: Placed) -> [f32; 4] {
        let [left, top, right, bottom] = processed(placed, self.similar_colors).fraction;
        [
            placed.x + left * placed.width,
            placed.y + top * placed.height,
            placed.x + right * placed.width,
            placed.y + bottom * placed.height,
        ]
    }

    /// Bed position `[left, top, right, bottom]` (mm) of what is processed
    /// of the active part if its page lay at `x`/`y`.
    pub fn content_at(&self, x: f32, y: f32) -> [f32; 4] {
        self.content(Placed {
            x,
            y,
            ..self.placed()
        })
    }

    /// The point on the bed (mm) the active part is turned about: the centre
    /// of what is processed, so ignored objects and empty margins do not
    /// count.
    pub fn pivot(&self) -> [f64; 2] {
        let [left, top, right, bottom] = self.content_at(self.x_mm, self.y_mm).map(f64::from);
        let centre = |start: f32, size: f32| f64::from(start) + f64::from(size) / 2.0;
        let page = [
            centre(self.x_mm, self.width_mm),
            centre(self.y_mm, self.height_mm),
        ];
        let content = [(left + right) / 2.0, (top + bottom) / 2.0];
        // Rundungsfehler verschieben ein mittiges Motiv nicht.
        [0, 1].map(|i| {
            if content[i].is_finite() && (content[i] - page[i]).abs() > 1e-3 {
                content[i]
            } else {
                page[i]
            }
        })
    }

    /// Bed position `[left, top, right, bottom]` (mm) of what is processed
    /// of `part`.
    pub fn part_content(&self, part: &Part) -> [f32; 4] {
        self.content(part.placed())
    }

    /// How far a drawing reaches past the bed, `[left, top, right, bottom]`
    /// in mm.
    fn overhang(&self, placed: Placed) -> [f32; 4] {
        let [left, top, right, bottom] = self.content(placed);
        [
            (-left).max(0.0),
            (-top).max(0.0),
            (right - self.bed_width_mm).max(0.0),
            (bottom - self.bed_height_mm).max(0.0),
        ]
    }

    fn consent(&self, placed: Placed) -> ClipConsent {
        ClipConsent {
            drawing: processed(placed, self.similar_colors).drawing,
            overhang: self.overhang(placed),
        }
    }

    /// The consent was given for this drawing and no side reaches further
    /// past the bed than it did then.
    fn consent_holds(&self, consent: Option<ClipConsent>, placed: Placed) -> bool {
        let Some(consent) = consent else {
            return false;
        };
        let now = self.overhang(placed);
        now.iter()
            .zip(consent.overhang)
            .all(|(now, accepted)| *now <= accepted + 0.01)
            && consent.drawing == processed(placed, self.similar_colors).drawing
    }

    /// Consent for the active part as it lies now, whether or not it
    /// reaches past the bed (an engraving on the bed can still be trimmed
    /// for its line shift).
    pub fn consent_now(&self) -> ClipConsent {
        self.consent(self.placed())
    }

    /// Cutting off at the bed edge is accepted for the active part as it
    /// is now.
    pub fn clips(&self) -> bool {
        self.consent_holds(self.clip_to_bed, self.placed())
    }

    /// Cutting off at the bed edge is accepted for `part` as it is now.
    pub fn part_clips(&self, part: &Part) -> bool {
        self.consent_holds(part.clip_to_bed, part.placed())
    }

    /// The project is valid and a part with accepted cutting off reaches
    /// past the bed: only what lies on it is processed.
    pub fn cuts_off(&self) -> bool {
        self.validate().is_ok()
            && self
                .all_parts()
                .iter()
                .any(|p| self.part_clips(p) && !self.fits_bed(p.placed()))
    }

    /// `clip_all`: as if cutting off were accepted for every part; otherwise
    /// only for the parts where it was.
    fn validate_placement(&self, clip_all: bool) -> Result<(), ProjectError> {
        self.validate_document()?;
        let lies_well = |placed: Placed, clip: bool| {
            if clip_all || clip {
                self.touches_bed(placed)
            } else {
                self.fits_bed(placed)
            }
        };
        if !lies_well(self.placed(), !clip_all && self.clips()) {
            return Err(ProjectError::OutsideBed);
        }
        if self.svg.is_empty() {
            return Err(ProjectError::NoDrawing);
        }
        // Other parts: placement only; their documents are checked in full
        // when the job is prepared (see `part_view`).
        for part in &self.parts {
            if part.svg.is_empty()
                || !part.width_mm.is_finite()
                || !part.height_mm.is_finite()
                || part.width_mm <= 0.0
                || part.height_mm <= 0.0
            {
                return Err(ProjectError::EmptyPart(part.name.clone()));
            }
            if !lies_well(part.placed(), !clip_all && self.part_clips(part)) {
                return Err(ProjectError::PartOutsideBed(part.name.clone()));
            }
        }
        Ok(())
    }

    /// Like Java (`LaserCutter.checkJob`) only the drawing has to lie on the
    /// bed, not the whole page; ignored objects may lie beside it.
    fn fits_bed(&self, placed: Placed) -> bool {
        let [left, top, right, bottom] = self.content(placed);
        placed.x.is_finite()
            && placed.y.is_finite()
            && left >= -0.001
            && top >= -0.001
            && right <= self.bed_width_mm + 0.001
            && bottom <= self.bed_height_mm + 0.001
    }

    /// Part of the drawing lies on the bed (the rest is cut off at its edge).
    fn touches_bed(&self, placed: Placed) -> bool {
        let [left, top, right, bottom] = self.content(placed);
        placed.x.is_finite()
            && placed.y.is_finite()
            && left < self.bed_width_mm
            && top < self.bed_height_mm
            && right > 0.0
            && bottom > 0.0
    }

    /// Bed position `[left, top, right, bottom]` (mm) of what is
    /// processed of all parts together, or `None` without artwork.
    pub fn content_extent(&self) -> Option<[f32; 4]> {
        self.all_parts()
            .iter()
            .map(|p| self.part_content(p))
            .filter(|r| r.iter().all(|v| v.is_finite()))
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
    }

    /// How far the drawings reach past the bed, `[left, top, right,
    /// bottom]` in mm (0 where they stay on it).
    pub fn bed_overflow(&self) -> [f32; 4] {
        let Some([left, top, right, bottom]) = self.content_extent() else {
            return [0.0; 4];
        };
        [
            (-left).max(0.0),
            (-top).max(0.0),
            (right - self.bed_width_mm).max(0.0),
            (bottom - self.bed_height_mm).max(0.0),
        ]
    }

    /// Shrinks all parts together, keeping their layout and proportions, so
    /// their drawings fit on the bed, and moves them onto it. `margin_x`
    /// (mm) stays free at the left and right edge: an engraving needs room
    /// there for its line shift (see `ltt::engrave_margin_mm`). Returns
    /// the factor (1 when nothing had to shrink).
    pub fn scale_to_bed(&mut self, margin_x: f32) -> f32 {
        let Some([left, top, right, bottom]) = self.content_extent() else {
            return 1.0;
        };
        let (width, height) = (right - left, bottom - top);
        let margin_x = margin_x.clamp(0.0, self.bed_width_mm / 4.0);
        let room = self.bed_width_mm - 2.0 * margin_x;
        // Slightly smaller, so rounding cannot leave a hair outside.
        let factor = (room / width).min(self.bed_height_mm / height);
        let factor = if factor >= 1.0 { 1.0 } else { factor * 0.9999 };
        let new_left = left.clamp(margin_x, (room + margin_x - width * factor).max(margin_x));
        let new_top = top.clamp(0.0, (self.bed_height_mm - height * factor).max(0.0));
        let fit = |x: &mut f32, y: &mut f32, w: &mut f32, h: &mut f32| {
            *x = new_left + (*x - left) * factor;
            *y = new_top + (*y - top) * factor;
            *w *= factor;
            *h *= factor;
        };
        fit(
            &mut self.x_mm,
            &mut self.y_mm,
            &mut self.width_mm,
            &mut self.height_mm,
        );
        for part in &mut self.parts {
            fit(
                &mut part.x_mm,
                &mut part.y_mm,
                &mut part.width_mm,
                &mut part.height_mm,
            );
        }
        factor
    }

    /// Whether any part has artwork (the active part is never empty while
    /// other parts exist).
    pub fn has_artwork(&self) -> bool {
        !self.svg.is_empty()
    }

    /// Number of parts including the active one.
    pub fn part_count(&self) -> usize {
        if self.svg.is_empty() {
            0
        } else {
            self.parts.len() + 1
        }
    }

    /// The active part's own fields.
    pub fn active(&self) -> Part {
        Part {
            name: self.part_name.clone(),
            svg: self.svg.clone(),
            x_mm: self.x_mm,
            y_mm: self.y_mm,
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            operation: self.operation,
            power_percent: self.power_percent,
            speed_percent: self.speed_percent,
            passes: self.passes,
            steps: self.steps.clone(),
            raster: self.raster,
            ignore_filters: self.ignore_filters.clone(),
            source_file: self.part_source_file.clone(),
            parametric: self.part_parametric.clone(),
            text: self.part_text.clone(),
            rotation_deg: self.part_rotation_deg,
            clip_to_bed: self.clip_to_bed,
        }
    }

    fn set_active(&mut self, part: Part) {
        self.part_name = part.name;
        self.svg = part.svg;
        self.x_mm = part.x_mm;
        self.y_mm = part.y_mm;
        self.width_mm = part.width_mm;
        self.height_mm = part.height_mm;
        self.operation = part.operation;
        self.power_percent = part.power_percent;
        self.speed_percent = part.speed_percent;
        self.passes = part.passes;
        self.steps = part.steps;
        self.raster = part.raster;
        self.ignore_filters = part.ignore_filters;
        self.part_source_file = part.source_file;
        self.part_parametric = part.parametric;
        self.part_text = part.text;
        self.part_rotation_deg = part.rotation_deg;
        self.clip_to_bed = part.clip_to_bed;
    }

    /// All parts in list order (empty without artwork).
    pub fn all_parts(&self) -> Vec<Part> {
        if self.svg.is_empty() {
            return Vec::new();
        }
        let mut all = self.parts.clone();
        all.insert(self.active_part.min(all.len()), self.active());
        all
    }

    /// Replaces all parts (list order); the one at `active` becomes active.
    pub fn set_all_parts(&mut self, mut all: Vec<Part>, active: usize) {
        if all.is_empty() {
            let empty = Part {
                name: String::new(),
                svg: String::new(),
                steps: Vec::new(),
                ignore_filters: Vec::new(),
                source_file: None,
                parametric: None,
                text: None,
                rotation_deg: 0.0,
                clip_to_bed: None,
                ..self.active()
            };
            self.set_active(empty);
            self.parts.clear();
            self.active_part = 0;
            return;
        }
        let active = active.min(all.len() - 1);
        let part = all.remove(active);
        self.set_active(part);
        self.parts = all;
        self.active_part = active;
    }

    /// Moves the part at `index` (list order) horizontally by `dx_mm`.
    pub fn move_part_x(&mut self, index: usize, dx_mm: f32) {
        let mut all = self.all_parts();
        if let Some(part) = all.get_mut(index) {
            part.x_mm += dx_mm;
            let active = self.active_part;
            self.set_all_parts(all, active);
        }
    }

    /// Makes the part at `index` (list order) the active one.
    pub fn select_part(&mut self, index: usize) {
        if index != self.active_part && index < self.part_count() {
            let all = self.all_parts();
            self.set_all_parts(all, index);
        }
    }

    /// Appends a part and makes it active. Cutting it off at the bed edge
    /// is asked again, also for a copy of a part where it was accepted.
    pub fn add_part(&mut self, mut part: Part) -> Result<(), ProjectError> {
        part.clip_to_bed = None;
        let mut all = self.all_parts();
        if all.len() >= MAX_PARTS {
            return Err(ProjectError::TooManyParts);
        }
        all.push(part);
        let index = all.len() - 1;
        self.set_all_parts(all, index);
        Ok(())
    }

    /// Removes the active part; the following (or last) part becomes active.
    pub fn remove_active_part(&mut self) {
        let mut all = self.all_parts();
        if all.is_empty() {
            return;
        }
        let index = self.active_part.min(all.len() - 1);
        all.remove(index);
        self.set_all_parts(all, index);
    }

    /// Replaces all parts, e.g. after undo or a tool that works on all of
    /// them; `active` is clamped.
    pub fn replace_parts(&mut self, all: Vec<Part>, active: usize) {
        self.set_all_parts(all, active);
    }

    /// This project with only `part`: shared settings plus that part. Used
    /// to prepare, check and preview each part on its own.
    pub fn part_view(&self, part: &Part) -> Project {
        let mut view = Project {
            format_version: self.format_version,
            name: self.name.clone(),
            svg: String::new(),
            bed_width_mm: self.bed_width_mm,
            bed_height_mm: self.bed_height_mm,
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 0.0,
            height_mm: 0.0,
            material: self.material.clone(),
            thickness_mm: self.thickness_mm,
            operation: self.operation,
            power_percent: 0.0,
            speed_percent: 0.0,
            passes: 1,
            hostname: self.hostname.clone(),
            port: self.port,
            steps: Vec::new(),
            rotary_axis: self.rotary_axis,
            rotary_diameter_mm: self.rotary_diameter_mm,
            raster: self.raster,
            ignore_filters: Vec::new(),
            cut_order: self.cut_order,
            remove_duplicate_lines: self.remove_duplicate_lines,
            similar_colors: self.similar_colors,
            machine: self.machine.clone(),
            part_name: String::new(),
            part_source_file: None,
            part_parametric: None,
            part_text: None,
            part_rotation_deg: 0.0,
            active_part: 0,
            clip_to_bed: part.clip_to_bed,
            parts: Vec::new(),
        };
        view.set_active(part.clone());
        view
    }

    /// Bounding box `[x, y, width, height]` of all parts in mm (the active
    /// part's box without other parts).
    pub fn bounds(&self) -> [f32; 4] {
        let rects = std::iter::once([self.x_mm, self.y_mm, self.width_mm, self.height_mm]).chain(
            self.parts
                .iter()
                .map(|p| [p.x_mm, p.y_mm, p.width_mm, p.height_mm]),
        );
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for [x, y, w, h] in rects {
            min = [min[0].min(x), min[1].min(y)];
            max = [max[0].max(x + w), max[1].max(y + h)];
        }
        [min[0], min[1], max[0] - min[0], max[1] - min[1]]
    }

    /// Documents may contain unfinished placement or no artwork. Sending has
    /// stricter requirements; drafts still need to survive a save/open cycle.
    pub fn validate_document(&self) -> Result<(), ProjectError> {
        if self.format_version != 2 {
            return Err(ProjectError::UnknownVersion);
        }
        // Every part gets its own preview texture: a small file must not
        // ask for gigabytes.
        if self.parts.len() >= MAX_PARTS {
            return Err(ProjectError::TooManyParts);
        }
        // Before anything parses the drawings (see `svg::MAX_NESTING`).
        let parametric = self.parts.iter().filter_map(|p| p.parametric.as_ref());
        for svg in std::iter::once(&self.svg)
            .chain(self.parts.iter().map(|p| &p.svg))
            .chain(
                self.part_parametric
                    .iter()
                    .chain(parametric)
                    .map(|p| &p.template),
            )
        {
            crate::svg::check_nesting(svg)?;
        }
        for (error, value) in [
            (ProjectError::BedWidth, self.bed_width_mm),
            (ProjectError::BedHeight, self.bed_height_mm),
            (ProjectError::MotifWidth, self.width_mm),
            (ProjectError::MotifHeight, self.height_mm),
        ] {
            if !value.is_finite() || value <= 0.0 || value > 100_000.0 {
                return Err(error);
            }
        }
        if !self.thickness_mm.is_finite() || !(0.0..=100_000.0).contains(&self.thickness_mm) {
            return Err(ProjectError::Thickness);
        }
        if !self.power_percent.is_finite() || !(0.0..=100.0).contains(&self.power_percent) {
            return Err(ProjectError::Power);
        }
        if !self.speed_percent.is_finite() || !(0.1..=100.0).contains(&self.speed_percent) {
            return Err(ProjectError::Speed);
        }
        if !(1..=100).contains(&self.passes) {
            return Err(ProjectError::Passes);
        }
        // The LTT driver requires at least 5 mm and stores the radius in 0.01 mm.
        if !self.rotary_diameter_mm.is_finite()
            || !(5.0..=1000.0).contains(&self.rotary_diameter_mm)
        {
            return Err(ProjectError::RotaryDiameter);
        }
        if !self.x_mm.is_finite() || !self.y_mm.is_finite() {
            return Err(ProjectError::Position);
        }
        self.raster.validate()?;
        self.machine.validate()?;
        if self.steps.len() > MAX_STEPS {
            return Err(ProjectError::TooManySteps);
        }
        let count = if self.steps.iter().any(|s| s.filters.is_none() && !s.rest) {
            crate::selection::objects(&self.svg)?.len()
        } else {
            0
        };
        for step in &self.steps {
            if step.additional.len() > 15 {
                return Err(ProjectError::TooManyParameterSets);
            }
            for set in step.parameters() {
                set.validate()?;
            }
            step.raster.validate()?;
            if !(-50..=50).contains(&step.engrave_shift_px) {
                return Err(ProjectError::ExtraShift);
            }
            if (step.rest || step.filters.is_some()) && !step.objects.is_empty() {
                return Err(ProjectError::RuleWithObjects);
            }
            if step.rest && step.filters.is_some()
                || step.filters.is_none() && !step.alternatives.is_empty()
            {
                return Err(ProjectError::RestWithFilters);
            }
            for filter in step
                .filters
                .iter()
                .flatten()
                .chain(step.alternatives.iter().flatten())
                .chain(self.ignore_filters.iter().flatten())
            {
                filter.validate()?;
            }
            if step.objects.iter().any(|id| *id >= count) {
                return Err(ProjectError::ObjectMissing);
            }
        }
        // The other parts the same way, so that a damaged value surfaces on
        // opening and not only when sending.
        for part in &self.parts {
            validate_part_values(part)?;
        }
        Ok(())
    }
}

impl Project {
    /// Image folders of parametric parts that come from the project file
    /// and are no local folder (network share, drive root) are replaced by
    /// `folder`, the folder of the project file.
    pub fn replace_unsafe_image_folders(&mut self, folder: &std::path::Path) {
        let parametric = self
            .part_parametric
            .iter_mut()
            .chain(self.parts.iter_mut().filter_map(|p| p.parametric.as_mut()));
        // Only the project's own folder (or one below it) is trusted: any
        // other folder from the file, also a local one like `C:\Users`, would
        // count as "the folder of the drawing" and its images would be
        // embedded without a warning.
        for parametric in parametric {
            let dir = std::path::Path::new(&parametric.base_dir);
            let inside = crate::svg_import::is_drawing_folder(dir)
                && dir.starts_with(folder)
                && !dir
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir));
            if !inside {
                parametric.base_dir = folder.display().to_string();
            }
        }
    }
}

/// Most processing steps of a part (the LTT job holds 64).
pub const MAX_STEPS: usize = 64;

/// Most parts of a project, the active one included; above
/// [`crate::compose::MAX_COPIES`], so that nested parts can still be added
/// to.
pub const MAX_PARTS: usize = 1000;

/// Sizes, position and laser values of a part that is not active.
fn validate_part_values(part: &Part) -> Result<(), ProjectError> {
    for (error, value) in [
        (ProjectError::MotifWidth, part.width_mm),
        (ProjectError::MotifHeight, part.height_mm),
    ] {
        if !value.is_finite() || value <= 0.0 || value > 100_000.0 {
            return Err(error);
        }
    }
    if !part.x_mm.is_finite() || !part.y_mm.is_finite() {
        return Err(ProjectError::Position);
    }
    if !part.power_percent.is_finite() || !(0.0..=100.0).contains(&part.power_percent) {
        return Err(ProjectError::Power);
    }
    if !part.speed_percent.is_finite() || !(0.1..=100.0).contains(&part.speed_percent) {
        return Err(ProjectError::Speed);
    }
    if !(1..=100).contains(&part.passes) {
        return Err(ProjectError::Passes);
    }
    part.raster.validate()?;
    if part.steps.len() > MAX_STEPS {
        return Err(ProjectError::TooManySteps);
    }
    for step in &part.steps {
        if step.additional.len() > 15 {
            return Err(ProjectError::TooManyParameterSets);
        }
        for set in step.parameters() {
            set.validate()?;
        }
        step.raster.validate()?;
        if !(-50..=50).contains(&step.engrave_shift_px) {
            return Err(ProjectError::ExtraShift);
        }
        for filter in step
            .filters
            .iter()
            .flatten()
            .chain(step.alternatives.iter().flatten())
            .chain(part.ignore_filters.iter().flatten())
        {
            filter.validate()?;
        }
    }
    Ok(())
}

/// Drawing, assignment and placement of a part: what decides where it is
/// processed on the bed.
#[derive(Clone, Copy)]
struct Placed<'a> {
    svg: &'a str,
    steps: &'a [JobStep],
    ignore_filters: &'a [Vec<Filter>],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Part {
    fn placed(&self) -> Placed<'_> {
        Placed {
            svg: &self.svg,
            steps: &self.steps,
            ignore_filters: &self.ignore_filters,
            x: self.x_mm,
            y: self.y_mm,
            width: self.width_mm,
            height: self.height_mm,
        }
    }
}

/// What the steps of a part process of its drawing.
#[derive(Clone, Copy)]
struct Processed {
    /// Bounds as fractions of the page, see [`crate::svg::content_fraction`].
    fraction: [f32; 4],
    /// Hash of the drawing without the ignored objects.
    drawing: u64,
}

/// Objects no step processes are left out, as in the job (see
/// `ltt::collect_parts`). Without steps, without any assigned object or
/// when the assignment cannot be read, the whole drawing counts. Asked for
/// several times per frame, so results are cached.
fn processed(placed: Placed, similar_colors: bool) -> Processed {
    use std::hash::{Hash, Hasher};
    static CACHE: std::sync::Mutex<Vec<(u64, Processed)>> = std::sync::Mutex::new(Vec::new());
    let of = |svg: &str| Processed {
        fraction: crate::svg::content_fraction(svg),
        drawing: drawing_hash(svg),
    };
    if placed.steps.is_empty() {
        return of(placed.svg);
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    placed.svg.hash(&mut hasher);
    for step in placed.steps {
        step.objects.hash(&mut hasher);
        step.rest.hash(&mut hasher);
        format!("{:?}", (&step.filters, &step.alternatives)).hash(&mut hasher);
    }
    format!("{:?}", placed.ignore_filters).hash(&mut hasher);
    similar_colors.hash(&mut hasher);
    let key = hasher.finish();
    // A panic while holding the lock leaves a valid cache behind.
    let lock = || {
        CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((_, found)) = lock().iter().find(|(k, _)| *k == key) {
        return *found;
    }
    let result =
        processed_drawing(placed, similar_colors).map_or_else(|| of(placed.svg), |svg| of(&svg));
    let mut cache = lock();
    if cache.len() >= MAX_PARTS {
        cache.remove(0);
    }
    cache.push((key, result));
    result
}

/// The drawing without the objects no step processes; `None` when the whole
/// drawing counts.
fn processed_drawing(placed: Placed, similar_colors: bool) -> Option<String> {
    let selections = crate::mapping::resolve_steps(
        placed.svg,
        placed.steps,
        placed.ignore_filters,
        similar_colors,
    )
    .ok()?;
    let mut selected: Vec<usize> = selections.into_iter().flatten().collect();
    selected.sort_unstable();
    selected.dedup();
    let count = crate::selection::objects(placed.svg).ok()?.len();
    if selected.is_empty() || selected.len() == count {
        return None;
    }
    crate::selection::filter(placed.svg, &selected).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project() -> Project {
        Project {
            svg: "<svg/>".into(),
            ..Default::default()
        }
    }
    #[test]
    fn rejects_out_of_bed_and_nan() {
        let mut p = project();
        assert!(p.validate().is_ok());
        p.x_mm = 950.0;
        assert!(p.validate().is_err());
        p.x_mm = f32::NAN;
        assert!(p.validate().is_err());
    }
    #[test]
    fn oversized_drawing_is_clipped_or_scaled_to_the_bed() {
        let mut p = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="800mm" height="800mm" viewBox="0 0 800 800"><rect x="0" y="0" width="800" height="800" fill="none" stroke="black"/></svg>"#.into(),
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 800.0,
            height_mm: 800.0,
            ..Default::default()
        };
        assert!(matches!(p.validate(), Err(ProjectError::OutsideBed)));
        assert!(p.needs_clipping());
        let overflow = p.bed_overflow();
        assert!((overflow[3] - 200.0).abs() < 1e-3 && overflow[..3] == [0.0; 3]);
        // Accepted: valid while some of it lies on the bed.
        let mut clipped = p.clone();
        clipped.accept_clipping();
        assert!(clipped.validate().is_ok());
        assert!(!clipped.needs_clipping());
        clipped.y_mm = 600.0;
        assert!(clipped.validate().is_err());
        // Scaled: 600 × 600 mm on the bed.
        let factor = p.scale_to_bed(0.0);
        assert!((factor - 0.75).abs() < 1e-3, "{factor}");
        assert!(p.validate().is_ok(), "{:?}", p.content_extent());
        assert!((p.height_mm - 600.0).abs() < 0.1);
        assert!(!p.needs_clipping());
    }
    #[test]
    fn a_project_holds_at_most_max_parts() {
        let mut p = Project {
            svg: "<svg/>".into(),
            ..Default::default()
        };
        for _ in 1..MAX_PARTS {
            p.add_part(p.active()).unwrap();
        }
        assert_eq!(p.part_count(), MAX_PARTS);
        assert!(p.validate_document().is_ok());
        assert!(matches!(
            p.add_part(p.active()),
            Err(ProjectError::TooManyParts)
        ));
        assert_eq!(p.part_count(), MAX_PARTS);
        // A file with more parts is refused when opened.
        p.parts.push(p.active());
        assert!(matches!(
            p.validate_document(),
            Err(ProjectError::TooManyParts)
        ));
    }

    #[test]
    fn consent_to_cut_off_belongs_to_the_part() {
        let big = r#"<svg xmlns="http://www.w3.org/2000/svg" width="800mm" height="800mm" viewBox="0 0 800 800"><rect width="800" height="800" fill="none" stroke="black"/></svg>"#;
        let mut p = Project {
            svg: big.into(),
            part_name: "A".into(),
            width_mm: 800.0,
            height_mm: 800.0,
            ..Default::default()
        };
        p.accept_clipping();
        assert!(p.validate().is_ok() && p.cuts_off());
        // A second oversized part (also a copy of A) is asked again.
        let mut copy = p.active();
        copy.name = "B".into();
        copy.x_mm = 300.0;
        p.add_part(copy).unwrap();
        assert!(!p.clips() && p.needs_clipping());
        // Selecting parts keeps each one's consent.
        p.select_part(0);
        assert!(p.clips());
        p.select_part(1);
        assert!(!p.clips());
        p.accept_clipping();
        assert!(p.validate().is_ok());
        assert!(p.all_parts().iter().all(|part| p.part_clips(part)));
        // A part that fits gets no consent.
        let mut small = p.active();
        small.name = "C".into();
        small.x_mm = 10.0;
        small.width_mm = 10.0;
        small.height_mm = 10.0;
        p.add_part(small).unwrap();
        p.accept_clipping();
        assert!(!p.clips());
    }

    #[test]
    fn consent_to_cut_off_ends_when_the_part_changes() {
        // Audit 1.0.4, M1: 50 mm past the right edge, accepted.
        let drawing = |w: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="100mm" viewBox="0 0 {w} 100"><rect width="{w}" height="100" fill="none" stroke="black"/></svg>"#
            )
        };
        let mut p = Project {
            svg: drawing(150),
            x_mm: 900.0,
            width_mm: 150.0,
            height_mm: 100.0,
            ..Default::default()
        };
        assert!(p.needs_clipping());
        p.accept_clipping();
        assert!(p.validate().is_ok() && p.cuts_off());
        // Moved back onto the bed a little: less is cut off, still accepted.
        let mut back = p.clone();
        back.x_mm = 880.0;
        assert!(back.validate().is_ok());
        // Moved further out, or out at another side: asked again.
        let mut further = p.clone();
        further.x_mm = 920.0;
        assert!(further.validate().is_err() && further.needs_clipping());
        let mut up = p.clone();
        up.y_mm = -20.0;
        assert!(up.needs_clipping());
        // Enlarged: asked again.
        let mut larger = p.clone();
        larger.width_mm = 300.0;
        assert!(larger.needs_clipping());
        // Another drawing in the same place (arranged, turned, reloaded).
        let mut other = p.clone();
        other.svg = drawing(150).replace("black", "red");
        assert!(other.needs_clipping());
        // The same for a part that is not the active one.
        let mut small = p.active();
        small.x_mm = 10.0;
        small.width_mm = 10.0;
        small.height_mm = 10.0;
        p.add_part(small).unwrap();
        p.accept_clipping();
        assert!(p.validate().is_ok());
        p.parts[0].x_mm = 950.0;
        assert!(matches!(p.validate(), Err(ProjectError::PartOutsideBed(_))));
    }
    #[test]
    fn only_the_drawing_has_to_lie_on_the_bed() {
        // A4 page with a 20 × 10 mm rect 10 mm from the top left corner.
        let mut p = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="297mm" viewBox="0 0 210 297"><rect x="10" y="10" width="20" height="10" stroke="black" stroke-width="4"/></svg>"#.into(),
            width_mm: 210.0,
            height_mm: 297.0,
            ..Default::default()
        };
        let content = p.content_at(5.0, 5.0);
        let expected = [15.0, 15.0, 35.0, 25.0];
        assert!(
            content
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-3),
            "{content:?}"
        );
        // The page reaches beyond the right and bottom edges, the rect not
        // (strokes are not counted, like Java for vectors).
        (p.x_mm, p.y_mm) = (970.0, 580.0);
        assert!(p.validate().is_ok());
        (p.x_mm, p.y_mm) = (970.1, 580.0);
        assert!(p.validate().is_err());
        (p.x_mm, p.y_mm) = (-10.0, -10.0);
        assert!(p.validate().is_ok());
        p.x_mm = -10.1;
        assert!(p.validate().is_err());
    }
    #[test]
    fn ignored_objects_may_lie_beside_the_bed() {
        // The outer frame is ignored, only the inner rect is cut.
        let mut p = Project {
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="100mm" viewBox="0 0 200 100"><g><rect width="200" height="100" fill="none" stroke="#0000ff"/><rect x="50" y="40" width="20" height="10" fill="none" stroke="#ff0000"/></g></svg>"##.into(),
            x_mm: -50.0,
            y_mm: -40.0,
            width_mm: 200.0,
            height_mm: 100.0,
            ..Default::default()
        };
        assert!(p.needs_clipping());
        // Assigned one by one.
        let mut step = JobStep::new(Operation::Cut);
        step.objects = vec![1];
        p.steps = vec![step.clone()];
        assert!(p.validate().is_ok(), "{:?}", p.content_extent());
        assert!(p.bed_overflow().iter().all(|v| *v < 1e-3));
        // By rules: blue ignored, the rest cut.
        let mut rules = p.clone();
        rules.steps[0].objects.clear();
        rules.steps[0].rest = true;
        assert!(rules.validate().is_err());
        rules.ignore_filters = vec![vec![Filter {
            attribute: crate::mapping::Attribute::Color,
            value: "#0000ff".into(),
            compare: false,
            inverted: false,
        }]];
        assert!(rules.validate().is_ok(), "{:?}", rules.content_extent());
        // The same for a part that is not the active one.
        let mut other = p.active();
        other.steps.clear();
        (other.x_mm, other.y_mm) = (100.0, 100.0);
        p.add_part(other).unwrap();
        assert!(p.validate().is_ok());
        // The rect itself still has to lie on the bed.
        p.select_part(0);
        p.x_mm = -50.1;
        assert!(p.validate().is_err());
        // Assigned again, the frame counts again.
        p.x_mm = -50.0;
        p.steps[0].objects = vec![0, 1];
        assert!(p.needs_clipping());
        // Nothing assigned: the whole drawing counts.
        p.steps[0].objects.clear();
        assert!(p.validate().is_err());
    }
    #[test]
    fn consent_to_cut_off_ends_when_other_objects_are_processed() {
        // Both rects reach 10 mm past the left edge; cutting off was only
        // accepted for the first one.
        let mut p = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><rect width="50" height="20"/><rect y="50" width="50" height="20"/></svg>"#.into(),
            x_mm: -10.0,
            width_mm: 100.0,
            height_mm: 100.0,
            ..Default::default()
        };
        let mut step = JobStep::new(Operation::Cut);
        step.objects = vec![0];
        p.steps = vec![step];
        p.accept_clipping();
        assert!(p.validate().is_ok() && p.cuts_off());
        p.steps[0].objects = vec![1];
        assert!(p.needs_clipping());
    }
    #[test]
    fn image_folders_from_project_files_are_local() {
        let mut p = project();
        let parametric = |dir: &str| Parametric {
            template: String::new(),
            psvg: false,
            base_dir: dir.into(),
            values: Vec::new(),
            placement: None,
        };
        p.part_parametric = Some(parametric(r"\\attacker.example\s"));
        let mut part = p.active();
        part.parametric = Some(parametric("/"));
        p.parts.push(part.clone());
        part.parametric = Some(parametric("/home/user/zeichnungen"));
        p.parts.push(part.clone());
        part.parametric = Some(parametric("/projekte/bilder"));
        p.parts.push(part.clone());
        part.parametric = Some(parametric("/projekte/../etc"));
        p.parts.push(part.clone());
        part.parametric = Some(parametric(r"\??\UNC\attacker.example\s"));
        p.parts.push(part);
        p.replace_unsafe_image_folders(std::path::Path::new("/projekte"));
        assert_eq!(p.part_parametric.as_ref().unwrap().base_dir, "/projekte");
        assert_eq!(
            p.parts[0].parametric.as_ref().unwrap().base_dir,
            "/projekte"
        );
        // Outside the project folder, also when local (audit 1.0.3, H1).
        let dirs: Vec<_> = p.parts[1..]
            .iter()
            .map(|part| part.parametric.as_ref().unwrap().base_dir.as_str())
            .collect();
        assert_eq!(
            dirs,
            ["/projekte", "/projekte/bilder", "/projekte", "/projekte"]
        );
    }

    #[test]
    fn other_parts_are_checked_on_opening() {
        let mut p = project();
        let mut part = p.active();
        part.width_mm = 10.0;
        part.height_mm = 10.0;
        p.add_part(part.clone()).unwrap();
        assert!(p.validate_document().is_ok());
        // `parts` holds the parts that are not active.
        p.parts[0].speed_percent = 0.0;
        assert!(matches!(p.validate_document(), Err(ProjectError::Speed)));
    }

    #[test]
    fn rejects_unknown_version_and_invalid_parameters() {
        let mut p = project();
        p.format_version = 3;
        assert!(p.validate().is_err());
        p.format_version = 2;
        p.power_percent = 101.0;
        assert!(p.validate().is_err());
    }
    #[test]
    fn project_roundtrip_preserves_embedded_svg() {
        let p = project();
        let loaded: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(loaded.svg, p.svg);
        assert!(loaded.validate().is_ok());
    }

    #[test]
    fn loads_legacy_v2_without_object_steps() {
        let mut value = serde_json::to_value(project()).unwrap();
        value.as_object_mut().unwrap().remove("steps");
        let loaded: Project = serde_json::from_value(value).unwrap();
        assert!(loaded.steps.is_empty());
        assert!(loaded.validate().is_ok());
    }

    #[test]
    fn duplicate_lines_default_on_and_keep_the_saved_choice() {
        assert!(Project::default().remove_duplicate_lines);
        let mut value = serde_json::to_value(project()).unwrap();
        let fields = value.as_object_mut().unwrap();
        fields.remove("remove_duplicate_lines");
        let loaded: Project = serde_json::from_value(value.clone()).unwrap();
        assert!(loaded.remove_duplicate_lines);
        value["remove_duplicate_lines"] = false.into();
        let loaded: Project = serde_json::from_value(value).unwrap();
        assert!(!loaded.remove_duplicate_lines);
    }

    #[test]
    fn drafts_can_save_without_being_sendable() {
        let p = Project::default();
        assert!(p.validate_document().is_ok());
        assert!(p.validate().is_err());
        let p = Project {
            x_mm: 950.0,
            thickness_mm: 0.0,
            ..project()
        };
        assert!(p.validate_document().is_ok());
        assert!(p.validate().is_err());
    }

    #[test]
    fn migrates_legacy_speed_with_operation_specific_scale() {
        for (operation, old_speed, expected) in [
            (Operation::Cut, 30.48093, 9.0),
            (Operation::Engrave, 2167.5328, 100.0),
        ] {
            let mut file = serde_json::to_value(Project {
                operation,
                ..project()
            })
            .unwrap();
            file["format_version"] = 1.into();
            file.as_object_mut().unwrap().remove("speed_percent");
            file["speed_mm_s"] = serde_json::json!(old_speed);
            let loaded: Project = serde_json::from_value(file).unwrap();
            assert_eq!(loaded.format_version, 2);
            assert!((loaded.speed_percent - expected).abs() < 0.0001);
            let saved = serde_json::to_value(loaded).unwrap();
            assert!(saved.get("speed_mm_s").is_none());
        }
    }

    #[test]
    fn rejects_invalid_percent_and_ambiguous_unit() {
        for speed in [0.0, -1.0, 100.1, f32::NAN] {
            assert!(
                Project {
                    speed_percent: speed,
                    ..project()
                }
                .validate_document()
                .is_err()
            );
        }
        let mut file = serde_json::to_value(project()).unwrap();
        file["speed_mm_s"] = serde_json::json!(10.0);
        assert!(serde_json::from_value::<Project>(file).is_err());
    }
}
