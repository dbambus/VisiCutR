//! Text and shape tools, copies and simple nesting without an external
//! editor. The current motif is embedded unchanged as a nested `<svg>` in a
//! new document whose user units are bed millimetres, so object numbers,
//! assignments and rules keep working; new elements are appended after it.
use crate::{
    geometry::Contour,
    i18n::tr,
    project::{JobStep, Operation, Project},
    selection, svg,
    svg_edit::{
        check_size, collect, embed, escape, num, parse, root_start, scope_names, start_tag_end,
        transform_path, unique_id,
    },
    svg_import::value_range,
    tr,
};
use resvg::{tiny_skia, usvg};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

/// Why a text, shape, copy or nesting cannot be made.
#[derive(Debug)]
pub enum ComposeError {
    NotText,
    TextPartGone,
    SignSize,
    SignBorder,
    SignHoles,
    HolesDoNotFit,
    NothingToPaste,
    NoElements,
    NoMotif,
    AngleNotFinite,
    ObjectMissing,
    CopyCount,
    GapNotFinite,
    AreaSize,
    NegativeGap,
    NoParts,
    TooManyParts,
    NothingFits,
    NoParameters,
    GroupIncomplete,
    RootIncomplete,
    TooLarge,
    NoArea,
    Entities,
    Rectangle,
    Ellipse,
    Polygon,
    Star,
    FontSize,
    LineSpacing,
    TextLength,
    NoOutlines,
    Tree(usvg::Error),
    Xml(roxmltree::Error),
    Svg(svg::SvgError),
    Selection(selection::SelectionError),
    Project(crate::project::ProjectError),
    Mapping(crate::mapping::MappingError),
    Import(crate::import::ImportError),
    /// The error concerns the file or part `name`.
    InFile {
        name: String,
        error: Box<ComposeError>,
    },
    /// No file could be added; one note per file.
    NoneAdded(Vec<String>),
}

impl std::fmt::Display for ComposeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::NotText => tr("Das gewählte Teil ist kein Text"),
            Self::TextPartGone => tr("Das bearbeitete Textteil gibt es nicht mehr"),
            Self::SignSize => tr("Schild braucht Breite und Höhe"),
            Self::SignBorder => tr("Rahmenabstand ist zu groß für das Schild"),
            Self::SignHoles => tr("Ein Schild hat 0, 2 oder 4 Löcher"),
            Self::HolesDoNotFit => tr("Löcher passen nicht auf das Schild"),
            Self::NothingToPaste => tr("Nichts zum Einfügen"),
            Self::NoElements => tr("Keine Elemente zum Einfügen"),
            Self::NoMotif => tr("Zuerst ein Motiv öffnen"),
            Self::AngleNotFinite => tr("Winkel muss endlich sein"),
            Self::ObjectMissing => tr("SVG-Objekt nicht vorhanden"),
            Self::CopyCount => {
                return f.write_str(&tr!("2 bis {max} Exemplare sind möglich", max = MAX_COPIES));
            }
            Self::GapNotFinite => tr("Abstand muss endlich sein"),
            Self::AreaSize => tr("Fläche braucht eine positive Breite und Höhe"),
            Self::NegativeGap => tr("Abstand darf nicht negativ sein"),
            Self::NoParts => tr("Keine Teile im Motiv"),
            Self::TooManyParts => {
                return f.write_str(&tr!("Höchstens {max} Teile sind möglich", max = MAX_COPIES));
            }
            Self::NothingFits => tr("Kein Teil passt in die Fläche"),
            Self::NoParameters => tr("Das Teil hat keine Parameter"),
            Self::GroupIncomplete => tr("SVG-Gruppe ist unvollständig"),
            Self::RootIncomplete => tr("SVG-Wurzel ist unvollständig"),
            Self::TooLarge => {
                tr("Ergebnis wäre größer als 20 MB; weniger Kopien oder kleinere Bilder verwenden")
            }
            Self::NoArea => tr("Ergebnis hat keine Fläche"),
            Self::Entities => tr(
                "SVG mit DTD-Entitäten lässt sich nicht erweitern; bitte als normales SVG speichern",
            ),
            Self::Rectangle => tr("Rechteck braucht positive Maße"),
            Self::Ellipse => tr("Ellipse braucht positive Maße"),
            Self::Polygon => tr("Vieleck braucht 3 bis 100 Ecken und einen Durchmesser"),
            Self::Star => tr("Stern braucht 3 bis 100 Zacken und 5–95 % Innenradius"),
            Self::FontSize => tr("Schriftgröße muss zwischen 0,5 und 1000 mm liegen"),
            Self::LineSpacing => tr("Zeilenabstand muss zwischen 0,5 und 5 liegen"),
            Self::TextLength => tr("Text fehlt oder ist länger als 2000 Zeichen"),
            Self::NoOutlines => {
                tr("Der Text ergibt keine Umrisse (Schrift ohne passende Zeichen?)")
            }
            Self::Tree(error) => return write!(f, "{error}"),
            Self::Xml(error) => return write!(f, "{error}"),
            Self::Svg(error) => return write!(f, "{error}"),
            Self::Selection(error) => return write!(f, "{error}"),
            Self::Project(error) => return write!(f, "{error}"),
            Self::Mapping(error) => return write!(f, "{error}"),
            Self::Import(error) => return write!(f, "{error}"),
            Self::InFile { name, error } => return write!(f, "{name}: {error}"),
            Self::NoneAdded(notes) => return f.write_str(&notes.join("\n")),
        };
        f.write_str(text)
    }
}

impl std::error::Error for ComposeError {}

impl From<usvg::Error> for ComposeError {
    fn from(error: usvg::Error) -> Self {
        Self::Tree(error)
    }
}

impl From<svg::SvgError> for ComposeError {
    fn from(error: svg::SvgError) -> Self {
        Self::Svg(error)
    }
}

impl From<selection::SelectionError> for ComposeError {
    fn from(error: selection::SelectionError) -> Self {
        Self::Selection(error)
    }
}

impl From<crate::project::ProjectError> for ComposeError {
    fn from(error: crate::project::ProjectError) -> Self {
        Self::Project(error)
    }
}

impl From<crate::mapping::MappingError> for ComposeError {
    fn from(error: crate::mapping::MappingError) -> Self {
        Self::Mapping(error)
    }
}

impl From<crate::import::ImportError> for ComposeError {
    fn from(error: crate::import::ImportError) -> Self {
        Self::Import(error)
    }
}

impl From<ComposeError> for String {
    fn from(error: ComposeError) -> Self {
        error.to_string()
    }
}

impl ComposeError {
    fn in_file(name: &str) -> impl FnOnce(Self) -> Self + '_ {
        move |error| Self::InFile {
            name: name.into(),
            error: Box::new(error),
        }
    }
}

/// Most copies of one array or nesting run.
pub const MAX_COPIES: usize = 400;

/// Horizontal alignment of text lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// A new element; sizes in millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Shape {
    Rectangle {
        width_mm: f64,
        height_mm: f64,
        /// Corner radius (0 = sharp corners).
        corner_mm: f64,
    },
    Ellipse {
        width_mm: f64,
        height_mm: f64,
    },
    /// Regular polygon on a circle of this diameter, one corner at the top.
    Polygon {
        sides: u32,
        diameter_mm: f64,
    },
    Star {
        points: u32,
        diameter_mm: f64,
        /// Inner radius in percent of the outer radius.
        inner_percent: f64,
    },
    /// Text in a font of the application, converted to outlines. Lines are
    /// separated by line breaks.
    Text {
        text: String,
        font: String,
        /// Font size (em height) in mm.
        size_mm: f64,
        bold: bool,
        italic: bool,
        align: Align,
        /// Line distance in multiples of the font size.
        line_spacing: f64,
    },
}

/// Text and settings of a text part. The part keeps them, so a right-click
/// on it edits the text: [`set_text`] makes the outlines again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextSource {
    pub text: String,
    pub font: String,
    /// Font size (em height) in mm.
    pub size_mm: f64,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    /// Line distance in multiples of the font size.
    pub line_spacing: f64,
    pub operation: Operation,
    /// Orientation from turning and mirroring the part: first mirrored left
    /// to right if `mirrored`, then turned by `rotate_deg` (as [`transform`]
    /// does it). Edited text keeps it.
    #[serde(default)]
    pub rotate_deg: f64,
    #[serde(default)]
    pub mirrored: bool,
}

impl TextSource {
    fn object(&self) -> NewObject {
        NewObject {
            shape: Shape::Text {
                text: self.text.clone(),
                font: self.font.clone(),
                size_mm: self.size_mm,
                bold: self.bold,
                italic: self.italic,
                align: self.align,
                line_spacing: self.line_spacing,
            },
            operation: self.operation,
            x_mm: 0.0,
            y_mm: 0.0,
        }
    }

    /// The orientation after [`transform`] with these values. Mirroring is a
    /// left-to-right mirror and a turn: top to bottom is left to right
    /// turned by 180°, both are a turn by 180°.
    fn turned(&self, rotate_deg: f64, flip_horizontal: bool, flip_vertical: bool) -> Self {
        let (turn, mirror) = match (flip_horizontal, flip_vertical) {
            (false, false) => (0.0, false),
            (true, false) => (0.0, true),
            (false, true) => (180.0, true),
            (true, true) => (180.0, false),
        };
        // Ein Spiegeln nach der bisherigen Drehung kehrt deren Richtung um.
        let before = if mirror {
            -self.rotate_deg
        } else {
            self.rotate_deg
        };
        Self {
            rotate_deg: (rotate_deg + turn + before).rem_euclid(360.0),
            mirrored: self.mirrored != mirror,
            ..self.clone()
        }
    }
}

/// Adds `source` as a text part of its own (see [`add_objects_as_part`]);
/// the part keeps the text for editing. New text is never turned.
pub fn add_text(
    project: &Project,
    source: &TextSource,
    view: [f32; 4],
) -> Result<Project, ComposeError> {
    let source = TextSource {
        rotate_deg: 0.0,
        mirrored: false,
        ..source.clone()
    };
    let mut result = add_objects_as_part(project, &[source.object()], tr("Text"), view)?;
    result.part_text = Some(source);
    Ok(result)
}

/// Makes the outlines of the active text part again from `source`. Position,
/// scale and orientation (turned, mirrored) stay. With another operation the
/// part loses its steps; the caller then sets the operation's laser values
/// (as for a new part).
pub fn set_text(project: &Project, source: &TextSource) -> Result<Project, ComposeError> {
    let old = project.part_text.as_ref().ok_or(ComposeError::NotText)?;
    let source = TextSource {
        rotate_deg: old.rotate_deg,
        mirrored: old.mirrored,
        ..source.clone()
    };
    let empty = Project {
        svg: String::new(),
        steps: Vec::new(),
        parts: Vec::new(),
        active_part: 0,
        ..project.clone()
    };
    let (mut created, _) = add_objects(&empty, &[source.object()])?;
    created = transform(&created, source.rotate_deg, source.mirrored, false)?;
    let mut part = project.active();
    replace_drawing(&mut part, created.svg)?;
    // Der neue Text liegt schon wie der bisherige.
    part.rotation_deg = project.part_rotation_deg;
    if source.operation != old.operation {
        part.steps.clear();
    }
    part.text = Some(source);
    let mut result = project.clone();
    let mut all = project.all_parts();
    let last = all.len().checked_sub(1).ok_or(ComposeError::NoMotif)?;
    let index = project.active_part.min(last);
    all[index] = part;
    result.set_all_parts(all, index);
    Ok(result)
}

/// A new element at a bed position (top left of its bounding box). The
/// operation sets the colour: engrave black fill, cut red and mark blue
/// outlines, as in VisiCut's default mappings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewObject {
    pub shape: Shape,
    pub operation: Operation,
    pub x_mm: f64,
    pub y_mm: f64,
}

/// A rectangular sign: plate, mounting holes and centred text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sign {
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub corner_mm: f64,
    /// 0, 2 (left and right) or 4 (corners).
    pub holes: u32,
    pub hole_diameter_mm: f64,
    /// Distance of the hole centres from the plate edge.
    pub hole_inset_mm: f64,
    pub text: String,
    pub font: String,
    pub size_mm: f64,
    pub bold: bool,
    /// How the text is made: engraved, marked or cut out.
    pub text_operation: Operation,
    /// Engraved frame inside the plate edge at this distance (0 = none).
    pub frame_inset_mm: f64,
}

impl Default for Sign {
    fn default() -> Self {
        Self {
            x_mm: 10.0,
            y_mm: 10.0,
            width_mm: 150.0,
            height_mm: 50.0,
            corner_mm: 5.0,
            holes: 2,
            hole_diameter_mm: 4.0,
            hole_inset_mm: 8.0,
            text: tr("Schild").into(),
            font: "sans-serif".into(),
            size_mm: 18.0,
            bold: true,
            text_operation: Operation::Engrave,
            frame_inset_mm: 0.0,
        }
    }
}

/// Where and how copies of the parts are nested.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NestSettings {
    /// Sheet on the bed: x, y, width, height in mm.
    pub area_mm: [f64; 4],
    /// Distance between parts.
    pub gap_mm: f64,
    /// Copies of every part.
    pub quantity: u32,
    /// How parts may be turned.
    pub rotation: NestRotation,
}

/// Turning of parts while nesting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NestRotation {
    /// Parts keep their orientation.
    None,
    /// Parts may be turned by 90°.
    #[default]
    Quarter,
    /// Parts may additionally be turned (in whole degrees) so that their
    /// enclosing rectangle is smallest.
    Free,
}

impl Default for NestSettings {
    fn default() -> Self {
        Self {
            area_mm: [5.0, 5.0, 990.0, 590.0],
            gap_mm: 1.0,
            quantity: 1,
            rotation: NestRotation::Quarter,
        }
    }
}

/// Settings for placing the motif on detected remnants ([`nest_into`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemnantSettings {
    /// Distance between parts.
    pub gap_mm: f64,
    /// How parts may be turned.
    pub rotation: NestRotation,
    /// Every file keeps the arrangement of its objects; otherwise loose cut
    /// pieces of a file are placed one by one.
    pub whole_files: bool,
}

/// Where a file goes when placing on remnants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// Wherever it fits best.
    #[default]
    Any,
    /// Only on the remnant with this index.
    Remnant(usize),
    /// Stays where it is; the others are placed around it.
    Stay,
}

/// Outcome of a nesting run.
pub struct Nested {
    pub project: Project,
    pub placed: usize,
    pub missing: usize,
}

/// Font families available for text, generic families first.
pub fn font_families() -> Vec<String> {
    let db = svg::fonts();
    let mut names: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for face in db.faces() {
        // Nur der englische Name: die übersetzten (russisch, japanisch …)
        // sind doppelt und erscheinen in der Oberfläche als Kästchen.
        let Some((name, _)) = face
            .families
            .iter()
            .find(|(_, lang)| *lang == usvg::fontdb::Language::English_UnitedStates)
            .or(face.families.first())
        else {
            continue;
        };
        if !is_listed_font(name) || seen.contains(name) {
            continue;
        }
        // Jede Familie einmal prüfen: bis eine ihrer Schriften Buchstaben zeichnet.
        if db.with_face_data(face.id, draws_letters) != Some(true) {
            continue;
        }
        seen.insert(name.clone());
        names.push(name.clone());
    }
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    ["sans-serif", "serif", "monospace"]
        .into_iter()
        .map(String::from)
        .chain(names)
        .collect()
}

/// Whether the font picker lists a family. macOS names its private system
/// fonts with a leading dot (".SF NS", ".AppleSystemUIFont"); they cannot be
/// chosen by name and draw nothing.
fn is_listed_font(name: &str) -> bool {
    !name.starts_with('.')
}

/// Whether a font draws the Latin alphabet as outlines. Colour emoji fonts
/// (bitmaps), emoji and icon fonts and symbol fonts such as Wingdings
/// (Windows symbol encoding) draw nothing for ordinary text.
fn draws_letters(data: &[u8], index: u32) -> bool {
    let Ok(face) = ttf_parser::Face::parse(data, index) else {
        return false;
    };
    let mut glyphs = ('A'..='Z').chain('a'..='z').map(|c| face.glyph_index(c));
    glyphs.all(|glyph| glyph.is_some())
        && face
            .glyph_index('A')
            .and_then(|glyph| face.glyph_bounding_box(glyph))
            .is_some()
}

/// A sample of `text` in `font` for the font picker: at most three lines of
/// up to 40 characters, `line_px` pixels per line, dark ink on a transparent
/// background. Laid out like the outlines [`add_objects`] makes. `None` when
/// the font draws nothing for the text.
pub fn font_sample(
    text: &str,
    font: &str,
    bold: bool,
    italic: bool,
    line_px: f64,
) -> Option<tiny_skia::Pixmap> {
    let mut lines: Vec<String> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .take(3)
        .map(|l| {
            if l.chars().count() > 40 {
                l.chars().take(39).chain(['…']).collect()
            } else {
                l.to_string()
            }
        })
        .collect();
    if lines.is_empty() {
        lines.push("AaBbCc 123".into());
    }
    let (d, [x, y, w, h]) = text_outline(&Shape::Text {
        text: lines.join("\n"),
        font: font.into(),
        size_mm: line_px,
        bold,
        italic,
        align: Align::Left,
        line_spacing: 1.2,
    })
    .ok()?;
    let pad = (line_px / 8.0).ceil();
    let width = (w + 2.0 * pad).ceil().clamp(1.0, 4096.0) as u32;
    let height = (h + 2.0 * pad).ceil().clamp(1.0, 4096.0) as u32;
    let source = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><path transform="translate({} {})" fill="#1e1e1e" d="{d}"/></svg>"##,
        num(pad - x),
        num(pad - y),
    );
    let tree = usvg::Tree::from_str(&source, &svg::options()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    Some(pixmap)
}

/// The elements of a sign, ready for [`add_objects`].
pub fn sign(sign: &Sign) -> Result<Vec<NewObject>, ComposeError> {
    if !(sign.width_mm > 0.0 && sign.height_mm > 0.0) {
        return Err(ComposeError::SignSize);
    }
    let (x, y, w, h) = (sign.x_mm, sign.y_mm, sign.width_mm, sign.height_mm);
    let mut objects = vec![NewObject {
        shape: Shape::Rectangle {
            width_mm: w,
            height_mm: h,
            corner_mm: sign.corner_mm,
        },
        operation: Operation::Cut,
        x_mm: x,
        y_mm: y,
    }];
    if sign.frame_inset_mm > 0.0 {
        let inset = sign.frame_inset_mm;
        if 2.0 * inset >= w.min(h) {
            return Err(ComposeError::SignBorder);
        }
        objects.push(NewObject {
            shape: Shape::Rectangle {
                width_mm: w - 2.0 * inset,
                height_mm: h - 2.0 * inset,
                corner_mm: (sign.corner_mm - inset).max(0.0),
            },
            operation: Operation::Mark,
            x_mm: x + inset,
            y_mm: y + inset,
        });
    }
    let (d, inset) = (sign.hole_diameter_mm, sign.hole_inset_mm);
    let centres: Vec<(f64, f64)> = match sign.holes {
        0 => Vec::new(),
        2 => vec![(x + inset, y + h / 2.0), (x + w - inset, y + h / 2.0)],
        4 => vec![
            (x + inset, y + inset),
            (x + w - inset, y + inset),
            (x + inset, y + h - inset),
            (x + w - inset, y + h - inset),
        ],
        _ => return Err(ComposeError::SignHoles),
    };
    if !centres.is_empty()
        && (d <= 0.0
            || inset < d / 2.0
            || 2.0 * inset >= w
            || (sign.holes == 4 && 2.0 * inset >= h))
    {
        return Err(ComposeError::HolesDoNotFit);
    }
    for (cx, cy) in centres {
        objects.push(NewObject {
            shape: Shape::Ellipse {
                width_mm: d,
                height_mm: d,
            },
            operation: Operation::Cut,
            x_mm: cx - d / 2.0,
            y_mm: cy - d / 2.0,
        });
    }
    if !sign.text.trim().is_empty() {
        let shape = Shape::Text {
            text: sign.text.clone(),
            font: sign.font.clone(),
            size_mm: sign.size_mm,
            bold: sign.bold,
            italic: false,
            align: Align::Center,
            line_spacing: 1.2,
        };
        // Centre the text block on the plate.
        let (_, bounds) = outline(&shape)?;
        objects.push(NewObject {
            shape,
            operation: sign.text_operation,
            x_mm: x + (w - bounds[2]) / 2.0,
            y_mm: y + (h - bounds[3]) / 2.0,
        });
    }
    Ok(objects)
}

/// Inserts newly created elements (text, shape, sign). With artwork on the
/// bed they become a part of their own named `name`, so they move and are
/// assigned independently of what is already there; otherwise they start
/// the motif. The objects keep their arrangement among each other; where
/// they go on the bed decides [`place_in_view`] with the visible part of the
/// bed `view` (x, y, width, height in mm).
pub fn add_objects_as_part(
    project: &Project,
    objects: &[NewObject],
    name: &str,
    view: [f32; 4],
) -> Result<Project, ComposeError> {
    if !project.has_artwork() {
        let (mut result, _) = add_objects(project, objects)?;
        result.part_name = name.to_string();
        (result.x_mm, result.y_mm) =
            place_in_view(project, result.width_mm, result.height_mm, view);
        return Ok(result);
    }
    let empty = Project {
        svg: String::new(),
        steps: Vec::new(),
        ignore_filters: Vec::new(),
        parts: Vec::new(),
        active_part: 0,
        part_name: name.to_string(),
        part_source_file: None,
        part_parametric: None,
        part_text: None,
        part_rotation_deg: 0.0,
        ..project.clone()
    };
    let (created, _) = add_objects(&empty, objects)?;
    let mut part = created.active();
    (part.x_mm, part.y_mm) = place_in_view(project, part.width_mm, part.height_mm, view);
    let mut result = project.clone();
    result.add_part(part)?;
    Ok(result)
}

/// First line of a copied part in the clipboard; the part follows as JSON.
const CLIPBOARD_MARK: &str = "VisiCutR-Teil";

/// The part as clipboard text, so it can be pasted, also in another window.
pub fn part_to_clipboard(part: &crate::project::Part) -> String {
    let json = serde_json::to_string(part).unwrap_or_default();
    format!("{CLIPBOARD_MARK}\n{json}")
}

/// The part in clipboard text from [`part_to_clipboard`]; `None` for other
/// text.
pub fn part_from_clipboard(text: &str) -> Option<crate::project::Part> {
    let json = text.strip_prefix(CLIPBOARD_MARK)?.strip_prefix('\n')?;
    serde_json::from_str(json).ok()
}

/// Adds a copied part as a part of its own and makes it active: at its own
/// place without `view` („An Originalposition einfügen“), otherwise like new
/// elements in the visible part of the bed (see [`place_in_view`]).
pub fn paste_part(
    project: &Project,
    mut part: crate::project::Part,
    view: Option<[f32; 4]>,
) -> Result<Project, ComposeError> {
    if part.svg.is_empty() {
        return Err(ComposeError::NothingToPaste);
    }
    check_size(&part.svg)?;
    if let Some(view) = view {
        (part.x_mm, part.y_mm) = place_in_view(project, part.width_mm, part.height_mm, view);
    }
    // The clipboard is foreign text: a file to reload and a folder to embed
    // images from are only kept when a part of this project already uses
    // them (a copy within the project). Otherwise „Neu laden“ would read
    // any local file the clipboard names, and a parametric part would embed
    // images from any folder without a warning (audit 1.0.4, N1 and N2).
    let parts = project.all_parts();
    if !parts.iter().any(|p| p.source_file == part.source_file) {
        part.source_file = None;
    }
    if let Some(parametric) = &mut part.parametric {
        let known = parts
            .iter()
            .filter_map(|p| p.parametric.as_ref())
            .any(|p| p.base_dir == parametric.base_dir);
        if !known {
            parametric.base_dir.clear();
        }
    }
    let mut result = project.clone();
    result.add_part(part)?;
    result.validate_document()?;
    Ok(result)
}

/// Where a new part of `width` × `height` mm goes: in the middle of the
/// visible part of the bed `view` (x, y, width, height in mm; empty means the
/// whole bed). On something already there it would no longer be clickable,
/// so it then takes the free spot in view closest to the middle, with
/// [`APPEND_GAP_MM`] to the other parts. Without a free spot it stays in the
/// middle. Never beyond the bed edges as long as it fits on the bed.
fn place_in_view(project: &Project, width: f32, height: f32, view: [f32; 4]) -> (f32, f32) {
    let (bed_w, bed_h) = (project.bed_width_mm, project.bed_height_mm);
    let [mut vx, mut vy, mut vw, mut vh] = view;
    // Auf das Bett beschränken.
    (vw, vh) = (
        (vx + vw).min(bed_w) - vx.max(0.0),
        (vy + vh).min(bed_h) - vy.max(0.0),
    );
    (vx, vy) = (vx.max(0.0), vy.max(0.0));
    if !(vw > 0.0 && vh > 0.0) {
        [vx, vy, vw, vh] = [0.0, 0.0, bed_w, bed_h];
    }
    let fit = |v: f32, size: f32, bed: f32| v.min(bed - size).max(0.0);
    let middle = (
        fit(vx + (vw - width) / 2.0, width, bed_w),
        fit(vy + (vh - height) / 2.0, height, bed_h),
    );
    let gap = APPEND_GAP_MM as f32;
    let parts = project.all_parts();
    let free = |(x, y): (f32, f32)| {
        !parts.iter().any(|p| {
            x < p.x_mm + p.width_mm + gap
                && p.x_mm < x + width + gap
                && y < p.y_mm + p.height_mm + gap
                && p.y_mm < y + height + gap
        })
    };
    if free(middle) {
        return middle;
    }
    let step = (vw.min(vh) / 50.0).max(1.0);
    let distance = |(x, y): (f32, f32)| (x - middle.0).powi(2) + (y - middle.1).powi(2);
    let mut best: Option<(f32, f32)> = None;
    let mut y = vy;
    while y + height <= vy + vh {
        let mut x = vx;
        while x + width <= vx + vw {
            if free((x, y)) && best.is_none_or(|b| distance((x, y)) < distance(b)) {
                best = Some((x, y));
            }
            x += step;
        }
        y += step;
    }
    best.unwrap_or(middle)
}

/// Adds elements to the motif. In the individual assignment the new objects
/// join the step of their operation (a new step if there is none); rules
/// match them by their colour. Returns the project and the new object ids.
pub fn add_objects(
    project: &Project,
    objects: &[NewObject],
) -> Result<(Project, Vec<usize>), ComposeError> {
    if objects.is_empty() {
        return Err(ComposeError::NoElements);
    }
    let existing = selection::objects(&project.svg)?.len();
    let mut body = String::new();
    let mut bounds = motif_bounds(project);
    if !project.svg.is_empty() {
        body += &embed(project, None, None)?;
    }
    for (i, object) in objects.iter().enumerate() {
        let (d, b) = outline(&object.shape)?;
        let (dx, dy) = (object.x_mm - b[0], object.y_mm - b[1]);
        let mut moved = String::new();
        transform_path(&d, dx, dy, &mut moved);
        let (fill, stroke) = style(object.operation);
        write!(
            body,
            r#"<path id="{}" d="{moved}" fill="{fill}" stroke="{stroke}" stroke-width="0.1"/>"#,
            unique_id(&project.svg, &object.shape, existing + i)
        )
        .expect("Schreiben in einen String gelingt immer");
        bounds = union(bounds, Some([object.x_mm, object.y_mm, b[2], b[3]]));
    }
    let mut result = with_document(
        project,
        &body,
        bounds.expect("mindestens ein Element, also ein Bereich"),
    )?;
    let ids: Vec<usize> = (existing..existing + objects.len()).collect();
    // Whole-motif processing turns into individual steps when the new
    // elements need another operation; the motif keeps its parameters.
    let convert =
        project.steps.is_empty() && objects.iter().any(|o| o.operation != project.operation);
    if convert && existing > 0 {
        result.steps.push(JobStep {
            objects: (0..existing).collect(),
            power_percent: project.power_percent,
            speed_percent: project.speed_percent,
            passes: project.passes,
            raster: project.raster,
            ..JobStep::new(project.operation)
        });
    }
    if convert || individual(project) {
        for (id, object) in ids.iter().zip(objects) {
            let operation = object.operation;
            match result.steps.iter_mut().find(|s| s.operation == operation) {
                Some(step) => step.objects.push(*id),
                None => result.steps.push(JobStep {
                    objects: vec![*id],
                    ..JobStep::new(operation)
                }),
            }
        }
    }
    Ok((result, ids))
}

/// Turns the motif about the centre of what is processed
/// ([`Project::pivot`]: ignored objects do not count) and mirrors it, only
/// mirrored about the centre of its frame (no shear). The new size is
/// the bounding box of the turned motif: for quarter turns and mirroring
/// the turned frame (empty margins stay), for other angles the turned
/// content including strokes, so that turning back and forth does not grow
/// the frame each time. Object numbers stay the same.
pub fn transform(
    project: &Project,
    rotate_deg: f64,
    flip_horizontal: bool,
    flip_vertical: bool,
) -> Result<Project, ComposeError> {
    if project.svg.is_empty() {
        return Err(ComposeError::NoMotif);
    }
    if !rotate_deg.is_finite() {
        return Err(ComposeError::AngleNotFinite);
    }
    let rotate = rotate_deg.rem_euclid(360.0);
    if rotate == 0.0 && !flip_horizontal && !flip_vertical {
        return Ok(project.clone());
    }
    let (x, y, w, h) = (
        project.x_mm as f64,
        project.y_mm as f64,
        project.width_mm as f64,
        project.height_mm as f64,
    );
    let (px, py) = (x + w / 2.0, y + h / 2.0);
    let [cx, cy] = if rotate == 0.0 {
        [px, py]
    } else {
        project.pivot()
    };
    let (sx, sy) = (
        if flip_horizontal { -1.0 } else { 1.0 },
        if flip_vertical { -1.0 } else { 1.0 },
    );
    // Exact quarter turns keep exact sizes.
    let radians = rotate.to_radians();
    let (sin, cos) = if rotate == 90.0 {
        (1.0, 0.0)
    } else if rotate == 180.0 {
        (0.0, -1.0)
    } else if rotate == 270.0 {
        (-1.0, 0.0)
    } else {
        radians.sin_cos()
    };
    let (bw, bh) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
    let body = format!(
        r#"<g transform="translate({} {}) rotate({}) scale({} {}) translate({} {})">{}</g>"#,
        num(cx),
        num(cy),
        num(rotate),
        num(sx),
        num(sy),
        num(-cx),
        num(-cy),
        embed(project, None, None)?
    );
    // Die Mitte des Rahmens wandert um den Drehpunkt mit.
    let (dx, dy) = ((px - cx) * sx, (py - cy) * sy);
    let (fx, fy) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
    let frame = [fx - bw / 2.0, fy - bh / 2.0, bw, bh];
    let turned = with_document(project, &body, frame)?;
    let mut result = if sin == 0.0 || cos == 0.0 {
        turned
    } else {
        match content_mm(&turned.svg, frame) {
            Some(content) => with_document(project, &body, content)?,
            None => turned,
        }
    };
    // Der Maßstab zur Originalgröße bleibt: Die neue Zeichnung bekommt die
    // gedrehte Originalgröße als Dokumentgröße, nicht die jetzige.
    if let Some([nw, nh]) = svg::natural_size_mm(&project.svg) {
        let (fx, fy) = (w / f64::from(nw), h / f64::from(nh));
        let (rx, ry) = if sin == 0.0 {
            (fx, fy)
        } else if cos == 0.0 {
            (fy, fx)
        } else {
            // Schräg gedreht mischt sich ungleichmäßiges Skalieren: das Mittel.
            let mean = (fx * fy).sqrt();
            (mean, mean)
        };
        if rx.is_finite() && ry.is_finite() && rx > 0.0 && ry > 0.0 {
            result.svg = with_document_size(
                &result.svg,
                f64::from(result.width_mm) / rx,
                f64::from(result.height_mm) / ry,
            );
        }
    }
    // Ein Text bleibt bearbeitbar und merkt sich, wie er liegt.
    result.part_text = project
        .part_text
        .as_ref()
        .map(|text| text.turned(rotate, flip_horizontal, flip_vertical));
    // Spiegeln (waagrecht oder senkrecht) kehrt die bisherige Drehung um.
    let before = if flip_horizontal == flip_vertical {
        project.part_rotation_deg
    } else {
        -project.part_rotation_deg
    };
    result.part_rotation_deg = signed_degrees(before + rotate);
    Ok(result)
}

/// The same angle in degrees above −180 up to 180.
pub fn signed_degrees(degrees: f64) -> f64 {
    let turned = degrees.rem_euclid(360.0);
    if turned > 180.0 {
        turned - 360.0
    } else {
        turned
    }
}

/// Sets `width` and `height` (mm) of the root element of a document from
/// [`with_document`]; the view box, and so the drawing, stays.
fn with_document_size(svg: &str, width_mm: f64, height_mm: f64) -> String {
    let root_end = svg.find('>').unwrap_or(svg.len());
    let mut out = svg.to_owned();
    for (name, value) in [(" height=\"", height_mm), (" width=\"", width_mm)] {
        if let Some(start) = out[..root_end].find(name).map(|i| i + name.len())
            && let Some(len) = out[start..root_end].find('"')
        {
            out.replace_range(start..start + len, &format!("{}mm", num(value)));
        }
    }
    out
}

/// Bounding box including strokes of a document from [`with_document`]
/// covering `frame`, in bed millimetres.
fn content_mm(svg: &str, frame: [f64; 4]) -> Option<[f64; 4]> {
    let tree = usvg::Tree::from_str(svg, &svg::options()).ok()?;
    let size = tree.size();
    let b = ink_bounds(tree.root())?;
    let (fx, fy) = (
        frame[2] / f64::from(size.width()),
        frame[3] / f64::from(size.height()),
    );
    let content = [
        frame[0] + f64::from(b.left()) * fx,
        frame[1] + f64::from(b.top()) * fy,
        f64::from(b.width()) * fx,
        f64::from(b.height()) * fy,
    ];
    (content.iter().all(|v| v.is_finite()) && content[2] > 0.0 && content[3] > 0.0)
        .then_some(content)
}

/// Removes objects from the motif; the remaining objects keep their order
/// and the assignments move with them. Removing everything clears the motif.
pub fn remove_objects(project: &Project, remove: &[usize]) -> Result<Project, ComposeError> {
    let doc = parse(&project.svg)?;
    let nodes = selection::selectable_nodes(&doc);
    if remove.iter().any(|i| *i >= nodes.len()) {
        return Err(ComposeError::ObjectMissing);
    }
    let mut result = Project {
        part_text: None,
        ..project.clone()
    };
    if nodes.iter().enumerate().all(|(i, _)| remove.contains(&i)) {
        result.svg.clear();
        result.steps.clear();
        result.ignore_filters.clear();
        return Ok(result);
    }
    let mut ranges: Vec<std::ops::Range<usize>> =
        remove.iter().map(|i| nodes[*i].range()).collect();
    ranges.sort_by_key(|r| r.start);
    let mut svg = String::with_capacity(project.svg.len());
    let mut position = 0;
    for r in ranges {
        if r.start < position {
            continue;
        }
        svg.push_str(&project.svg[position..r.start]);
        position = r.end;
    }
    svg.push_str(&project.svg[position..]);
    // The remaining objects stay where they are.
    result.svg = svg::keep_size(svg, &project.svg);
    let kept: Vec<usize> = (0..nodes.len()).filter(|i| !remove.contains(i)).collect();
    remap(&mut result, |old| {
        kept.iter().position(|k| *k == old).into_iter().collect()
    });
    // Steps that only held removed objects go away; empty ones stay.
    let mut index = 0;
    result.steps.retain(|step| {
        let before = &project.steps[index];
        index += 1;
        !step.objects.is_empty() || before.objects.is_empty()
    });
    result.validate_document()?;
    Ok(result)
}

/// One copy of the motif next to it (to the right if it fits on the bed,
/// otherwise below).
pub fn duplicate(project: &Project, gap_mm: f64) -> Result<Project, ComposeError> {
    let right = project.x_mm as f64 + 2.0 * project.width_mm as f64 + gap_mm;
    if right <= project.bed_width_mm as f64 {
        array(project, 2, 1, gap_mm, gap_mm)
    } else {
        array(project, 1, 2, gap_mm, gap_mm)
    }
}

/// Copies of the whole motif in a grid, row by row; the original stays
/// first. Individual assignments apply to every copy.
pub fn array(
    project: &Project,
    columns: u32,
    rows: u32,
    gap_x_mm: f64,
    gap_y_mm: f64,
) -> Result<Project, ComposeError> {
    if project.svg.is_empty() {
        return Err(ComposeError::NoMotif);
    }
    let copies = columns as usize * rows as usize;
    if !(2..=MAX_COPIES).contains(&copies) {
        return Err(ComposeError::CopyCount);
    }
    if !gap_x_mm.is_finite() || !gap_y_mm.is_finite() {
        return Err(ComposeError::GapNotFinite);
    }
    let (w, h) = (project.width_mm as f64, project.height_mm as f64);
    let objects = selection::objects(&project.svg)?.len();
    let mut body = String::new();
    for copy in 0..copies {
        let (column, row) = (copy % columns as usize, copy / columns as usize);
        let mut placed = project.clone();
        placed.x_mm += (column as f64 * (w + gap_x_mm)) as f32;
        placed.y_mm += (row as f64 * (h + gap_y_mm)) as f32;
        let suffix = format!("-k{}", copy + 1);
        body += &embed(&placed, (copy > 0).then_some(suffix.as_str()), None)?;
        check_size(&body)?;
    }
    let bounds = [
        project.x_mm as f64,
        project.y_mm as f64,
        columns as f64 * w + (columns as f64 - 1.0) * gap_x_mm,
        rows as f64 * h + (rows as f64 - 1.0) * gap_y_mm,
    ];
    let mut result = with_document(project, &body, bounds)?;
    remap(&mut result, |old| {
        (0..copies).map(|copy| copy * objects + old).collect()
    });
    Ok(result)
}

/// Bounding-box nesting: copies of every part (with several loaded files
/// each file as a whole, otherwise every top-level object or object of a
/// top-level layer) are placed into the sheet,
/// largest first, with the free-rectangle method; parts may be turned as the
/// settings allow. Each file stays a part of its own with its assignment and
/// keeps the copies of its objects; a file none of whose objects fit is
/// dropped.
pub fn nest(project: &Project, settings: &NestSettings) -> Result<Nested, ComposeError> {
    if project.svg.is_empty() {
        return Err(ComposeError::NoMotif);
    }
    let [_, _, aw, ah] = settings.area_mm;
    if !settings.area_mm.iter().all(|v| v.is_finite()) || aw <= 0.0 || ah <= 0.0 {
        return Err(ComposeError::AreaSize);
    }
    if !settings.gap_mm.is_finite() || settings.gap_mm < 0.0 {
        return Err(ComposeError::NegativeGap);
    }
    // Every loaded file on its own; a single one is the project itself.
    let files: Vec<Project> = if project.parts.is_empty() {
        vec![project.clone()]
    } else {
        project
            .all_parts()
            .iter()
            .map(|part| project.part_view(part))
            .collect()
    };
    let mut shared = files.iter().map(parts).collect::<Result<Vec<_>, _>>()?;
    // Several files: each is placed as a whole, its objects keep their
    // arrangement.
    if files.len() > 1 {
        for file in &mut shared {
            file.parts = Part::whole(std::mem::take(&mut file.parts))
                .into_iter()
                .collect();
        }
    }
    // All parts of all files in one list, file by file.
    let mut pieces: Vec<&Part> = Vec::new();
    let mut owner = Vec::new();
    let mut raster = Vec::new();
    for (file, (view, shared)) in files.iter().zip(&shared).enumerate() {
        let engraved = raster_objects(view)?;
        for part in &shared.parts {
            pieces.push(part);
            owner.push(file);
            raster.push(
                part.objects
                    .iter()
                    .any(|o| engraved.get(*o).copied().unwrap_or(false)),
            );
        }
    }
    if pieces.is_empty() {
        return Err(ComposeError::NoParts);
    }
    let instances = nesting_order(&pieces, &raster, settings.quantity)?;
    let (placements, missing) = place_instances(&pieces, &raster, instances, settings);
    if placements.is_empty() {
        return Err(ComposeError::NothingFits);
    }
    let placed = placements.len();
    let mut nested = placed_files(&files, &shared, &owner, placements, false)?;
    let mut result = if files.len() == 1 {
        nested
            .pop()
            .map(|(_, p)| p)
            .ok_or(ComposeError::NothingFits)?
    } else {
        // The active file stays active, or the one before it if dropped.
        let active = nested
            .iter()
            .filter(|(file, _)| *file <= project.active_part)
            .count()
            .saturating_sub(1);
        let mut result = project.clone();
        result.set_all_parts(nested.iter().map(|(_, p)| p.active()).collect(), active);
        result
    };
    // Without a gap neighbouring parts share their edges; cut them once.
    if settings.gap_mm == 0.0 {
        result.remove_duplicate_lines = true;
    }
    Ok(Nested {
        project: result,
        placed,
        missing,
    })
}

/// The files with their placed copies, each with its number in `files`; a
/// file without any is left out. `owner` is the file of every part. With
/// `move_whole` a file placed once as a whole without turning only moves,
/// so its text stays editable.
fn placed_files(
    files: &[Project],
    shared: &[Parts],
    owner: &[usize],
    mut placements: Vec<Placement>,
    move_whole: bool,
) -> Result<Vec<(usize, Project)>, ComposeError> {
    // Output in drawing order of the parts so object numbers stay ordered.
    placements.sort_by_key(|p| p.0);
    let mut nested = Vec::new();
    let mut first = 0;
    for (file, (view, shared)) in files.iter().zip(shared).enumerate() {
        let own: Vec<Placement> = placements
            .iter()
            .filter(|p| owner[p.0] == file)
            .map(|&(index, x, y, orientation)| (index - first, x, y, orientation))
            .collect();
        first += shared.parts.len();
        if own.is_empty() {
            continue;
        }
        if let [(_, x, y, orientation)] = own[..]
            && move_whole
            && shared.parts.len() == 1
            && orientation.degrees == 0
        {
            let mut moved = view.clone();
            moved.x_mm += (x - orientation.min[0]) as f32;
            moved.y_mm += (y - orientation.min[1]) as f32;
            nested.push((file, moved));
            continue;
        }
        let NestedBody {
            body,
            bounds,
            new_ids,
        } = nested_body(view, shared, &own)?;
        let mut result = with_document(view, &body, bounds)?;
        remap(&mut result, |old| {
            new_ids.get(old).cloned().unwrap_or_default()
        });
        nested.push((file, result));
    }
    Ok(nested)
}

/// Places the motif on detected remnants by its real outlines: nothing
/// reaches over an edge or into a hole. Pieces lie close together in a corner
/// so that the largest possible rest stays usable (see [`crate::arrange`]).
/// What belongs together stays together: holes and engravings with the piece
/// around them, engravings outside any piece with each other. Pieces that fit
/// nowhere are put to the right of the bed, nothing is dropped. The inserted
/// outlines of the remnants themselves stay where they are.
pub fn nest_into(
    project: &Project,
    remnants: &[crate::remnant::Remnant],
    targets: &[Target],
    settings: &RemnantSettings,
) -> Result<Nested, ComposeError> {
    if !settings.gap_mm.is_finite() || settings.gap_mm < 0.0 {
        return Err(ComposeError::NegativeGap);
    }
    if remnants.is_empty() {
        return Err(ComposeError::NothingFits);
    }
    let mut all = project.all_parts();
    let mut files = Vec::new();
    let mut shared = Vec::new();
    // Place of every file in the list of parts.
    let mut position = Vec::new();
    let mut outlines = Vec::new();
    let mut owner = Vec::new();
    let mut goals = Vec::new();
    let mut staying = Vec::new();
    for (index, part) in all.iter().enumerate() {
        if crate::remnant::is_outline_part(&part.svg) {
            continue;
        }
        let view = project.part_view(part);
        let mut file = parts(&view)?;
        if file.parts.is_empty() {
            continue;
        }
        let goal = match targets.get(index).copied().unwrap_or_default() {
            Target::Stay => {
                staying.extend(connected(&view, file.parts, true)?.1);
                continue;
            }
            Target::Remnant(remnant) if remnant >= remnants.len() => {
                return Err(ComposeError::NothingFits);
            }
            Target::Remnant(remnant) => Some(remnant),
            Target::Any => None,
        };
        let (pieces, lines) = connected(&view, file.parts, settings.whole_files)?;
        goals.extend(std::iter::repeat_n(goal, pieces.len()));
        owner.extend(std::iter::repeat_n(files.len(), pieces.len()));
        file.parts = pieces;
        outlines.extend(lines);
        files.push(view);
        shared.push(file);
        position.push(index);
    }
    if files.is_empty() {
        return Err(ComposeError::NoMotif);
    }
    if outlines.len() > MAX_COPIES {
        return Err(ComposeError::TooManyParts);
    }
    let spots = crate::arrange::arrange_to(
        &outlines,
        &goals,
        remnants,
        &staying,
        settings.gap_mm,
        settings.rotation,
    );
    let placed = spots.iter().flatten().count();
    if placed == 0 {
        return Err(ComposeError::NothingFits);
    }
    // Beside the bed in columns, right of what stays there.
    let bed_height = project.bed_height_mm as f64;
    let mut column = staying
        .iter()
        .flatten()
        .flatten()
        .map(|p| p[0])
        .fold(project.bed_width_mm as f64, f64::max)
        + APPEND_GAP_MM;
    let (mut y, mut width) = (0.0, 0.0f64);
    let mut placements: Vec<Placement> = Vec::new();
    for (index, spot) in spots.iter().enumerate() {
        if let Some(spot) = spot {
            placements.push((index, spot.x, spot.y, spot.orientation));
            continue;
        }
        let points: Vec<[f64; 2]> = outlines[index].iter().flatten().copied().collect();
        let orientation = turned(&points, 0);
        let [w, h] = orientation.size;
        if y > 0.0 && y + h > bed_height {
            column += width + APPEND_GAP_MM;
            (y, width) = (0.0, 0.0);
        }
        placements.push((index, column, y, orientation));
        y += h + APPEND_GAP_MM;
        width = width.max(w);
    }
    for (file, moved) in placed_files(&files, &shared, &owner, placements, true)? {
        all[position[file]] = moved.active();
    }
    let mut result = project.clone();
    result.set_all_parts(all, project.active_part);
    result.validate_document()?;
    if settings.gap_mm == 0.0 {
        result.remove_duplicate_lines = true;
    }
    Ok(Nested {
        project: result,
        placed,
        missing: spots.len() - placed,
    })
}

/// Joins the parts of a file that must keep their arrangement and returns
/// them with their lines on the bed (mm). Only objects that are processed
/// take up space, unless there are none.
fn connected(
    view: &Project,
    parts: Vec<Part>,
    whole: bool,
) -> Result<(Vec<Part>, Vec<Vec<Contour>>), ComposeError> {
    let mut processed = objects_with(view, |_| true)?;
    if !processed.contains(&true) {
        processed.fill(true);
    }
    let cut = objects_with(view, |o| o == Operation::Cut)?;
    let lines: Vec<Vec<Contour>> = parts
        .iter()
        .map(|part| {
            let objects: Vec<usize> = part
                .objects
                .iter()
                .copied()
                .filter(|o| processed[*o])
                .collect();
            part_lines(view, &objects)
        })
        .collect();
    let groups: Vec<Vec<usize>> = if whole {
        vec![(0..parts.len()).collect()]
    } else {
        separate_pieces(view, &parts, &lines, &cut)
    };
    let mut parts: Vec<Option<Part>> = parts.into_iter().map(Some).collect();
    let mut joined = Vec::new();
    let mut outlines = Vec::new();
    for group in groups {
        let members: Vec<Part> = group.iter().filter_map(|p| parts[*p].take()).collect();
        let Some(part) = Part::whole(members) else {
            continue;
        };
        let mut outline: Vec<Contour> = group
            .iter()
            .flat_map(|p| lines[*p].iter().cloned())
            .collect();
        if outline.is_empty() {
            let [x, y, w, h] = part.bounds;
            outline.push(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]]);
        }
        joined.push(part);
        outlines.push(outline);
    }
    Ok((joined, outlines))
}

/// Which parts of a file (by index) are placed together. Only what is cut out
/// all around is a piece of its own; everything else stays exactly where it is
/// on its piece, whether it is processed or not. An element lying on several
/// pieces (a group of engravings) keeps these together. Processed drawings
/// outside any piece stay one drawing. `lines` are those of the processed
/// objects of every part.
fn separate_pieces(
    view: &Project,
    parts: &[Part],
    lines: &[Vec<Contour>],
    cut: &[bool],
) -> Vec<Vec<usize>> {
    let (cutting, others): (Vec<usize>, Vec<usize>) =
        (0..parts.len()).partition(|p| parts[*p].objects.iter().any(|o| cut[*o]));
    let cut_lines: Vec<Vec<Contour>> = cutting.iter().map(|p| lines[*p].clone()).collect();
    let mut pieces: Vec<Vec<usize>> = Vec::new();
    let mut loose = Vec::new();
    for group in crate::arrange::groups(&cut_lines) {
        let members = group.members.iter().map(|m| cutting[*m]);
        if group.solid {
            pieces.push(members.collect());
        } else {
            loose.extend(members);
        }
    }
    let joined = |members: &[usize]| -> Vec<Contour> {
        members.iter().flat_map(|p| lines[*p].clone()).collect()
    };
    let areas: Vec<Vec<Contour>> = pieces.iter().map(|p| joined(p)).collect();
    // A part of every area by which its piece is found after joining.
    let anchors: Vec<usize> = pieces.iter().map(|p| p[0]).collect();
    let mut stray = Vec::new();
    for part in others {
        let processed = !lines[part].is_empty();
        let own = if processed {
            lines[part].clone()
        } else {
            part_lines(view, &parts[part].objects)
        };
        // A frame around everything that is not processed (page, guide)
        // does not hold the pieces together, a picture does.
        let covers = processed
            || parts[part]
                .pieces
                .iter()
                .any(|piece| view.svg[piece.body.clone()].contains("<image"));
        let below = crate::arrange::lies_on(&own, covers, &areas);
        if let Some((first, rest)) = below.split_first() {
            let home = |pieces: &[Vec<usize>], area: usize| {
                pieces.iter().position(|p| p.contains(&anchors[area]))
            };
            let Some(mut target) = home(&pieces, *first) else {
                continue;
            };
            pieces[target].push(part);
            for other in rest {
                if let Some(from) = home(&pieces, *other)
                    && from != target
                {
                    let moved = std::mem::take(&mut pieces[from]);
                    pieces[target].extend(moved);
                    pieces.remove(from);
                    if from < target {
                        target -= 1;
                    }
                }
            }
        } else if processed {
            loose.push(part);
        } else {
            stray.push((part, own));
        }
    }
    if !loose.is_empty() {
        pieces.push(loose);
    }
    // Not processed and on no piece: takes no room, moves with the nearest.
    let areas: Vec<Vec<Contour>> = pieces.iter().map(|p| joined(p)).collect();
    for (part, own) in stray {
        match crate::arrange::nearest(&own, &areas) {
            Some(piece) => pieces[piece].push(part),
            None => pieces.push(vec![part]),
        }
    }
    for piece in &mut pieces {
        piece.sort_unstable();
    }
    pieces.sort_by_key(|p| p[0]);
    pieces
}

/// Lines of the objects on the bed in mm; images count as rectangles.
fn part_lines(view: &Project, objects: &[usize]) -> Vec<Contour> {
    if objects.is_empty() {
        return Vec::new();
    }
    // All at once is much faster, but fails with images among them.
    let together = selection::filter(&view.svg, objects).ok().and_then(|svg| {
        crate::geometry::contours(&Project {
            svg,
            x_mm: 0.0,
            y_mm: 0.0,
            steps: Vec::new(),
            ..view.clone()
        })
        .ok()
    });
    let mut lines = together.unwrap_or_else(|| {
        objects
            .iter()
            .flat_map(|o| crate::geometry::object_outline(view, *o).unwrap_or_default())
            .collect()
    });
    for point in lines.iter_mut().flatten() {
        point[0] += view.x_mm as f64;
        point[1] += view.y_mm as f64;
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// A placed copy: (part, x, y, orientation).
type Placement = (usize, f64, f64, Orientation);

/// The copies to place, `quantity` of every part, in the order they are
/// placed; `raster` tells for every part whether it is engraved.
fn nesting_order(
    parts: &[&Part],
    raster: &[bool],
    quantity: u32,
) -> Result<Vec<usize>, ComposeError> {
    let mut instances: Vec<usize> = (0..parts.len())
        .flat_map(|p| std::iter::repeat_n(p, quantity.max(1) as usize))
        .collect();
    if instances.len() > MAX_COPIES {
        return Err(ComposeError::TooManyParts);
    }
    // Engraved parts first: the controller engraves line by line in X with an
    // overscan at both ends of every line, so they are lined up side by side
    // (few lines) before the cut parts fill the rest. Then largest first;
    // ties keep the drawing order.
    instances.sort_by(|a, b| {
        let area = |p: usize| parts[p].bounds[2] * parts[p].bounds[3];
        raster[*b]
            .cmp(&raster[*a])
            .then(area(*b).total_cmp(&area(*a)))
    });
    Ok(instances)
}

/// Places the copies one after another into the free rectangles of the
/// sheet. Returns the placements and how many copies did not fit.
fn place_instances(
    parts: &[&Part],
    raster: &[bool],
    instances: Vec<usize>,
    settings: &NestSettings,
) -> (Vec<Placement>, usize) {
    let [ax, ay, aw, ah] = settings.area_mm;
    // Y ranges already covered by engravings: lines the laser engraves anyway.
    let mut engraved_rows: Vec<[f64; 2]> = Vec::new();
    let gap = settings.gap_mm;
    let mut free = vec![[ax, ay, aw + gap, ah + gap]];
    let orientations: Vec<Vec<Orientation>> = parts
        .iter()
        .map(|p| orientations(p, settings.rotation))
        .collect();
    let mut placements: Vec<Placement> = Vec::new();
    let mut missing = 0;
    for part in instances {
        let best = best_spot(
            &free,
            &orientations[part],
            raster[part].then_some(engraved_rows.as_slice()),
            gap,
        );
        let Some((index, orientation)) = best else {
            missing += 1;
            continue;
        };
        let rect = free[index];
        let [pw, ph] = orientation.size;
        let used = [rect[0], rect[1], pw + gap, ph + gap];
        if raster[part] {
            engraved_rows.push([rect[1], rect[1] + ph]);
        }
        placements.push((part, rect[0], rect[1], orientation));
        split(&mut free, used);
    }
    (placements, missing)
}

/// The free rectangle (by index) and orientation for the next copy of a
/// part; `engraved_rows` are the rows engraved so far when the part is
/// engraved. `None` if it fits nowhere.
fn best_spot(
    free: &[[f64; 4]],
    orientations: &[Orientation],
    engraved_rows: Option<&[[f64; 2]]>,
    gap: f64,
) -> Option<(usize, Orientation)> {
    let mut best: Option<(f64, f64, usize, Orientation)> = None;
    for (index, rect) in free.iter().enumerate() {
        for orientation in orientations {
            let [pw, ph] = orientation.size;
            let (pw, ph) = (pw + gap, ph + gap);
            if pw <= rect[2] + 1e-9 && ph <= rect[3] + 1e-9 {
                // Engravings: fewest additional engrave lines, then the
                // position nearest the top left. Others: best short side
                // fit, then lowest position.
                let score = if let Some(engraved_rows) = engraved_rows {
                    let rows = [rect[1], rect[1] + ph - gap];
                    (
                        covered(engraved_rows, Some(rows)) - covered(engraved_rows, None),
                        rect[1] + rect[0] * 1e-6,
                    )
                } else {
                    ((rect[2] - pw).min(rect[3] - ph), rect[1] + rect[0] * 1e-6)
                };
                if best.is_none_or(|b| (score.0, score.1) < (b.0, b.1)) {
                    best = Some((score.0, score.1, index, *orientation));
                }
            }
        }
    }
    best.map(|(_, _, index, orientation)| (index, orientation))
}

/// The placed copies as document text.
struct NestedBody {
    body: String,
    /// Bounds of all copies on the bed.
    bounds: [f64; 4],
    /// New object numbers of every old object.
    new_ids: Vec<Vec<usize>>,
}

/// The placed copies as document body.
fn nested_body(
    project: &Project,
    shared: &Parts,
    placements: &[Placement],
) -> Result<NestedBody, ComposeError> {
    let mut body = String::new();
    let mut bounds = None;
    let mut new_ids: Vec<Vec<usize>> = vec![Vec::new(); selection::objects(&project.svg)?.len()];
    let mut next = 0;
    // The motif maps canvas pixels to the bed like `embed`.
    let tree = usvg::Tree::from_str(&project.svg, &svg::options())?;
    let size = tree.size();
    let motif = format!(
        "matrix({} 0 0 {} {} {})",
        num(project.width_mm as f64 / size.width() as f64),
        num(project.height_mm as f64 / size.height() as f64),
        num(project.x_mm as f64),
        num(project.y_mm as f64)
    );
    let mut previous_part = None;
    for (copy, (index, x, y, orientation)) in placements.iter().enumerate() {
        let part = &shared.parts[*index];
        let [mx, my] = orientation.min;
        let transform = if orientation.degrees == 0 {
            format!("translate({} {})", x - mx, y - my)
        } else {
            format!(
                "translate({} {}) rotate({})",
                x - mx,
                y - my,
                orientation.degrees
            )
        };
        // The first copy of each part keeps its ids (references point
        // there); shared definitions come once, with the very first copy.
        let suffix = format!("-n{}", copy + 1);
        let first_of_part = previous_part != Some(*index);
        previous_part = Some(*index);
        write!(
            body,
            r#"<g transform="{transform}"><g transform="{motif}">{}{}{}</svg></g></g>"#,
            shared.root_start,
            if copy == 0 {
                shared.globals.as_str()
            } else {
                ""
            },
            shared.text(
                &project.svg,
                part,
                (!first_of_part).then_some(suffix.as_str())
            )
        )
        .expect("Schreiben in einen String gelingt immer");
        check_size(&body)?;
        let [pw, ph] = orientation.size;
        bounds = union(bounds, Some([*x, *y, pw, ph]));
        for old in &part.objects {
            new_ids[*old].push(next);
            next += 1;
        }
    }
    Ok(NestedBody {
        body,
        bounds: bounds.ok_or(ComposeError::NothingFits)?,
        new_ids,
    })
}

/// Adds another drawing beside the motif in its original size: to the right
/// if it fits on the bed, otherwise below. Existing objects keep their
/// numbers and assignments; the new ones follow. Returns German notes.
pub fn append(project: &Project, source: &str) -> Result<(Project, Vec<String>), ComposeError> {
    if project.svg.is_empty() {
        return Err(ComposeError::NoMotif);
    }
    let source = scope_names(&project.svg, source)?;
    let tree = usvg::Tree::from_str(&source, &svg::options()).map_err(svg::SvgError::Unreadable)?;
    let (w, h) = (
        tree.size().width() as f64 * 25.4 / 96.0,
        tree.size().height() as f64 * 25.4 / 96.0,
    );
    let (px, py, pw, ph) = (
        project.x_mm as f64,
        project.y_mm as f64,
        project.width_mm as f64,
        project.height_mm as f64,
    );
    let mut notes = Vec::new();
    let (x, y) = if px + pw + APPEND_GAP_MM + w <= project.bed_width_mm as f64 {
        (px + pw + APPEND_GAP_MM, py)
    } else if py + ph + APPEND_GAP_MM + h <= project.bed_height_mm as f64 {
        (px, py + ph + APPEND_GAP_MM)
    } else {
        notes.push(
            tr("Kein freier Platz neben dem Motiv: Teile liegen außerhalb des Betts, bitte verschieben oder verschachteln").into(),
        );
        (px + pw + APPEND_GAP_MM, py)
    };
    let part = Project {
        svg: source,
        x_mm: x as f32,
        y_mm: y as f32,
        width_mm: w as f32,
        height_mm: h as f32,
        ..project.clone()
    };
    let existing = selection::objects(&project.svg)?.len();
    let added = selection::objects(&part.svg)?.len();
    let body = embed(project, None, None)? + &embed(&part, None, None)?;
    let bounds = union(motif_bounds(project), Some([x, y, w, h]))
        .expect("Bereich der neuen Zeichnung ist gesetzt");
    let result = with_document(project, &body, bounds)?;
    if individual(project) && added > 0 {
        notes.push(tr!(
            "{added} neue Objekte (Nr. {first}–{last}) sind noch keinem Schritt zugeordnet",
            added = added,
            first = existing + 1,
            last = existing + added
        ));
    }
    Ok((result, notes))
}

const APPEND_GAP_MM: f64 = 5.0;

/// Adds a drawing as a new part (like VisiCut's PlfPart) in its original
/// size beside all existing parts: to the right if it fits on the bed,
/// otherwise below. The part keeps its own position and assignment; `steps`
/// come from the file (PLF), otherwise it starts with the current operation
/// and parameters. The new part becomes the active one.
pub fn add_part(
    project: &Project,
    name: &str,
    source: &str,
    steps: Vec<crate::project::JobStep>,
) -> Result<(Project, Vec<String>), ComposeError> {
    svg::check_before_parsing(source)?;
    let tree = usvg::Tree::from_str(source, &svg::options()).map_err(svg::SvgError::Unreadable)?;
    let (w, h) = (
        tree.size().width() as f64 * 25.4 / 96.0,
        tree.size().height() as f64 * 25.4 / 96.0,
    );
    let mut notes = Vec::new();
    let (x, y) = if project.has_artwork() {
        let [bx, by, bw, bh] = project.bounds().map(f64::from);
        if bx + bw + APPEND_GAP_MM + w <= project.bed_width_mm as f64 {
            (bx + bw + APPEND_GAP_MM, by)
        } else if by + bh + APPEND_GAP_MM + h <= project.bed_height_mm as f64 {
            (bx, by + bh + APPEND_GAP_MM)
        } else {
            notes.push(
                tr("Kein freier Platz neben dem Motiv: Teile liegen außerhalb des Betts, bitte verschieben oder verschachteln").into(),
            );
            (bx + bw + APPEND_GAP_MM, by)
        }
    } else {
        (project.x_mm as f64, project.y_mm as f64)
    };
    let mut result = project.clone();
    result.add_part(crate::project::Part {
        name: name.to_owned(),
        svg: source.to_owned(),
        x_mm: x as f32,
        y_mm: y as f32,
        width_mm: w as f32,
        height_mm: h as f32,
        operation: project.operation,
        power_percent: project.power_percent,
        speed_percent: project.speed_percent,
        passes: project.passes,
        steps,
        raster: project.raster,
        ignore_filters: Vec::new(),
        source_file: None,
        parametric: None,
        text: None,
        rotation_deg: 0.0,
        clip_to_bed: None,
    })?;
    Ok((result, notes))
}

/// Imports files one after another as new parts with [`add_part`].
/// Unreadable files are reported in the notes; fails only if none could be
/// added.
pub fn add_files_as_parts(
    project: &Project,
    paths: &[std::path::PathBuf],
    whole_drawing: bool,
) -> Result<(Project, Vec<String>), ComposeError> {
    let mut result = project.clone();
    let mut notes = Vec::new();
    let mut added = 0;
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let appended = crate::import::read_file(path)
            .map_err(ComposeError::from)
            .and_then(|imported| {
                // Ragt die Zeichnung über die Zeichenfläche, wächst diese
                // mit oder alles außerhalb wird abgeschnitten.
                let svg = crate::svg_import::frame_drawing(imported.svg, whole_drawing);
                let (mut next, more) = add_part(&result, &stem, &svg, imported.steps)?;
                next.part_source_file = Some(path.display().to_string());
                next.part_parametric = imported.parametric;
                add_extra_parts(&mut next, imported.extra_parts)?;
                Ok((next, imported.warnings, more))
            });
        match appended {
            Ok((next, warnings, more)) => {
                result = next;
                added += 1;
                notes.extend(warnings.into_iter().map(|w| format!("{name}: {w}")));
                notes.extend(more.into_iter().map(|n| format!("{name}: {n}")));
            }
            Err(e) => notes.push(format!("{name}: {e}")),
        }
    }
    if added == 0 {
        return Err(ComposeError::NoneAdded(notes));
    }
    Ok((result, notes))
}

/// Reads every part that remembers its file again (VisiCut's „Neu laden“
/// after changing the drawing in Inkscape). Position, scale and assignment
/// stay; only the drawing is replaced. Returns the number of parts whose
/// drawing changed; missing or unreadable files are reported in the notes.
pub fn reload_parts(project: &Project, whole_drawing: bool) -> (Project, usize, Vec<String>) {
    let mut all = project.all_parts();
    let mut changed = 0;
    let mut notes = Vec::new();
    for part in &mut all {
        let Some(file) = part.source_file.clone() else {
            continue;
        };
        let path = std::path::Path::new(&file);
        // The path comes from the project file.
        if crate::svg_import::is_network_path(path) {
            notes.push(tr!(
                "{path}: Netzwerkpfade werden nicht neu geladen",
                path = file
            ));
            continue;
        }
        match refresh_part(part, path, whole_drawing) {
            Ok((true, warnings)) => {
                changed += 1;
                notes.extend(warnings);
            }
            Ok((false, _)) => {}
            Err(e) => notes.push(e.to_string()),
        }
    }
    let mut result = project.clone();
    let active = result.active_part;
    result.set_all_parts(all, active);
    (result, changed, notes)
}

/// Replaces the drawing of the part named like the file (a drawing sent
/// again from Inkscape) and makes that part active; position, scale and
/// assignment stay. `None` if no part has that name.
pub fn update_part(
    project: &Project,
    path: &std::path::Path,
    whole_drawing: bool,
) -> Option<Result<(Project, Vec<String>), ComposeError>> {
    let stem = path.file_stem()?.to_string_lossy();
    let mut all = project.all_parts();
    let index = all.iter().position(|part| part.name == stem)?;
    let part = &mut all[index];
    let notes = match refresh_part(part, path, whole_drawing) {
        Ok((_, notes)) => notes,
        Err(e) => return Some(Err(e)),
    };
    part.source_file = Some(path.display().to_string());
    let mut result = project.clone();
    result.set_all_parts(all, index);
    Some(Ok((result, notes)))
}

/// Reads `path` into `part`, keeping its position and scale. A parametric
/// part keeps its parameter values. Returns whether the drawing changed and
/// the import warnings.
fn refresh_part(
    part: &mut crate::project::Part,
    path: &std::path::Path,
    whole_drawing: bool,
) -> Result<(bool, Vec<String>), ComposeError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut imported = crate::import::read_file(path)
        .map_err(ComposeError::from)
        .map_err(ComposeError::in_file(&name))?;
    if let (Some(new), Some(old)) = (&imported.parametric, &part.parametric) {
        let parametric = crate::project::Parametric {
            values: old.values.clone(),
            ..new.clone()
        };
        imported = crate::import::render_parametric(&parametric)
            .map_err(ComposeError::from)
            .map_err(ComposeError::in_file(&name))?
            .0;
    }
    // Without a choice just made (`whole_drawing`), the part keeps the one
    // made when it was imported: a part clipped to its canvas is clipped
    // again. Any other part lost what lay beyond the page here without a
    // question; now the canvas grows around it, so nothing the file draws
    // is left out unseen (follow-up audit 1.0.4, N15). A drawing that only
    // reaches over the page by its stroke width stays as it is.
    use crate::svg_import::{clip_to_canvas, frame_drawing, has_canvas_clip};
    let whole =
        whole_drawing || (!has_canvas_clip(&part.svg) && clip_to_canvas(&imported.svg).is_some());
    let svg = frame_drawing(imported.svg, whole);
    part.parametric = imported.parametric;
    if svg == part.svg {
        return Ok((false, Vec::new()));
    }
    replace_drawing(part, svg).map_err(ComposeError::in_file(&name))?;
    let warnings = imported
        .warnings
        .into_iter()
        .map(|w| format!("{name}: {w}"))
        .collect();
    Ok((true, warnings))
}

/// Sets new values for the parameters of the active (parametric) part and
/// renders it again; position, scale and assignment stay.
pub fn set_parameters(
    project: &Project,
    values: Vec<(String, crate::import::ParameterValue)>,
) -> Result<(Project, Vec<String>), ComposeError> {
    let parametric = project
        .part_parametric
        .as_ref()
        .ok_or(ComposeError::NoParameters)?;
    let (imported, _) = crate::import::render_parametric(&crate::project::Parametric {
        values,
        ..parametric.clone()
    })?;
    let mut part = project.active();
    replace_drawing(&mut part, imported.svg)?;
    part.parametric = imported.parametric;
    let mut result = project.clone();
    let mut all = project.all_parts();
    let last = all.len().checked_sub(1).ok_or(ComposeError::NoMotif)?;
    let index = project.active_part.min(last);
    all[index] = part;
    result.set_all_parts(all, index);
    Ok((result, imported.warnings))
}

/// Puts a new drawing into `part`: a scaled part keeps its scale, objects
/// assigned one by one that no longer exist lose their assignment. The new
/// drawing is not turned.
fn replace_drawing(part: &mut crate::project::Part, svg: String) -> Result<(), ComposeError> {
    let size_mm = |source: &str| {
        usvg::Tree::from_str(source, &svg::options())
            .map_err(svg::SvgError::Unreadable)
            .map(|tree| {
                let size = tree.size();
                (size.width() * 25.4 / 96.0, size.height() * 25.4 / 96.0)
            })
    };
    let (new_w, new_h) = size_mm(&svg)?;
    // Eine skalierte Grafik behält ihren Maßstab.
    let (scale_x, scale_y) = size_mm(&part.svg)
        .ok()
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .map_or((1.0, 1.0), |(w, h)| (part.width_mm / w, part.height_mm / h));
    part.width_mm = new_w * scale_x;
    part.height_mm = new_h * scale_y;
    let objects = selection::objects(&svg).map_or(0, |o| o.len());
    for step in &mut part.steps {
        step.objects.retain(|o| *o < objects);
    }
    part.svg = svg;
    part.rotation_deg = 0.0;
    Ok(())
}

/// Adds the further parts of an import (parametric parts of a VisiCut
/// project) at their place relative to the active part, the import's main
/// drawing, which stays active.
pub fn add_extra_parts(
    project: &mut Project,
    extras: Vec<crate::svg_import::ExtraPart>,
) -> Result<(), ComposeError> {
    if extras.is_empty() {
        return Ok(());
    }
    let main = project.active_part;
    let (x, y) = (project.x_mm, project.y_mm);
    for extra in extras {
        let tree =
            usvg::Tree::from_str(&extra.svg, &svg::options()).map_err(svg::SvgError::Unreadable)?;
        let part = crate::project::Part {
            name: extra.name,
            svg: extra.svg,
            x_mm: x + extra.offset_mm[0] as f32,
            y_mm: y + extra.offset_mm[1] as f32,
            width_mm: tree.size().width() * 25.4 / 96.0,
            height_mm: tree.size().height() * 25.4 / 96.0,
            steps: extra.steps,
            ignore_filters: Vec::new(),
            source_file: None,
            parametric: extra.parametric,
            text: None,
            rotation_deg: 0.0,
            ..project.active()
        };
        project.add_part(part)?;
    }
    project.select_part(main);
    Ok(())
}

/// Imports files one after another with [`append`] into the active part.
/// Unreadable files are reported in the notes; fails only if none could be
/// added.
pub fn append_files(
    project: &Project,
    paths: &[std::path::PathBuf],
) -> Result<(Project, Vec<String>), ComposeError> {
    let mut result = project.clone();
    let mut notes = Vec::new();
    let mut added = 0;
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let appended = crate::import::read_file(path)
            .map_err(ComposeError::from)
            .and_then(|imported| {
                let (next, more) = append(&result, &imported.svg)?;
                Ok((next, imported, more))
            });
        match appended {
            Ok((next, imported, more)) => {
                result = next;
                added += 1;
                notes.extend(
                    imported
                        .warnings
                        .into_iter()
                        .map(|w| format!("{name}: {w}")),
                );
                if !imported.steps.is_empty() {
                    notes.push(tr!(
                        "{name}: Zuordnungen der Datei wurden nicht übernommen",
                        name = name
                    ));
                }
                notes.extend(more.into_iter().map(|n| format!("{name}: {n}")));
            }
            Err(e) => notes.push(format!("{name}: {e}")),
        }
    }
    if added == 0 {
        return Err(ComposeError::NoneAdded(notes));
    }
    Ok((result, notes))
}

/// A nestable part: its selectable objects, bounds on the bed and where its
/// source text lies.
struct Part {
    objects: Vec<usize>,
    bounds: [f64; 4],
    /// Convex hull of the outline on the bed (mm).
    hull: Vec<[f64; 2]>,
    /// Its source elements in drawing order: one, or all of a file nested
    /// as a whole.
    pieces: Vec<Piece>,
    /// Ends of all id values in the opening tags and the bodies.
    ids: Vec<usize>,
}

/// One source element of a part.
struct Piece {
    /// Start tags of the groups between the root and the element, outermost
    /// first, with their end tags.
    opening: Vec<std::ops::Range<usize>>,
    closing: Vec<String>,
    body: std::ops::Range<usize>,
}

impl Part {
    /// All measured parts of a file as one; `None` without parts.
    fn whole(parts: Vec<Part>) -> Option<Part> {
        let mut parts = parts.into_iter();
        let mut whole = parts.next()?;
        for part in parts {
            whole.bounds = union(Some(whole.bounds), Some(part.bounds)).unwrap_or(whole.bounds);
            whole.hull.extend(part.hull);
            whole.objects.extend(part.objects);
            whole.pieces.extend(part.pieces);
            whole.ids.extend(part.ids);
        }
        whole.ids.sort_unstable();
        whole.ids.dedup();
        whole.hull = convex_hull(std::mem::take(&mut whole.hull));
        Some(whole)
    }
}

/// Source pieces shared by all parts of a document.
struct Parts {
    /// Rewritten root start tag (canvas size in pixels).
    root_start: String,
    /// Definitions and other non-part content of the top levels.
    globals: String,
    parts: Vec<Part>,
}

impl Parts {
    /// The part as text, ids suffixed when given.
    fn text(&self, source: &str, part: &Part, suffix: Option<&str>) -> String {
        let piece = |range: &std::ops::Range<usize>| {
            let mut text = String::new();
            let mut position = range.start;
            if let Some(suffix) = suffix {
                for id in part.ids.iter().filter(|i| range.contains(i)) {
                    text.push_str(&source[position..*id]);
                    text.push_str(suffix);
                    position = *id;
                }
            }
            text.push_str(&source[position..range.end]);
            text
        };
        let mut text = String::new();
        for element in &part.pieces {
            text.extend(element.opening.iter().map(piece));
            text += &piece(&element.body);
            for closing in element.closing.iter().rev() {
                text += closing;
            }
        }
        text
    }
}

/// Objects processed by an engrave or 3D engrave step, by object index.
fn raster_objects(project: &Project) -> Result<Vec<bool>, ComposeError> {
    objects_with(project, Operation::is_raster)
}

/// Objects processed by a step whose operation satisfies `wanted`, by object
/// index.
fn objects_with(
    project: &Project,
    wanted: impl Fn(Operation) -> bool,
) -> Result<Vec<bool>, ComposeError> {
    let count = selection::objects(&project.svg)?.len();
    if project.steps.is_empty() {
        return Ok(vec![wanted(project.operation); count]);
    }
    let mut found = vec![false; count];
    for (step, selected) in project.steps.iter().zip(crate::mapping::resolve(project)?) {
        if wanted(step.operation) {
            for object in selected {
                if let Some(flag) = found.get_mut(object) {
                    *flag = true;
                }
            }
        }
    }
    Ok(found)
}

/// Total length of the union of Y ranges, with an optional extra range.
fn covered(ranges: &[[f64; 2]], extra: Option<[f64; 2]>) -> f64 {
    let mut all: Vec<[f64; 2]> = ranges.iter().copied().chain(extra).collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut total = 0.0;
    let mut current: Option<[f64; 2]> = None;
    for [start, end] in all {
        current = match current {
            Some([s, e]) if start <= e => Some([s, e.max(end)]),
            Some([s, e]) => {
                total += e - s;
                Some([start, end])
            }
            None => Some([start, end]),
        };
    }
    total + current.map_or(0.0, |[s, e]| e - s)
}

/// A way to place a part: turned by `degrees` clockwise about the origin,
/// its enclosing rectangle starts at `min` and has `size` (mm).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Orientation {
    pub(crate) degrees: i32,
    pub(crate) min: [f64; 2],
    pub(crate) size: [f64; 2],
}

/// Enclosing rectangle of the points turned by whole degrees.
pub(crate) fn turned(points: &[[f64; 2]], degrees: i32) -> Orientation {
    let (sin, cos) = (degrees as f64).to_radians().sin_cos();
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for [x, y] in points {
        let q = [x * cos - y * sin, x * sin + y * cos];
        for axis in 0..2 {
            min[axis] = min[axis].min(q[axis]);
            max[axis] = max[axis].max(q[axis]);
        }
    }
    Orientation {
        degrees,
        min,
        size: [max[0] - min[0], max[1] - min[1]],
    }
}

/// The orientations a part may be placed in.
fn orientations(part: &Part, rotation: NestRotation) -> Vec<Orientation> {
    let [bx, by, w, h] = part.bounds;
    let mut result = vec![Orientation {
        degrees: 0,
        min: [bx, by],
        size: [w, h],
    }];
    if rotation == NestRotation::None {
        return result;
    }
    result.push(Orientation {
        degrees: 90,
        min: [-(by + h), bx],
        size: [h, w],
    });
    if rotation == NestRotation::Free && !part.hull.is_empty() {
        // Smallest enclosing rectangle over whole degrees; 0° wins ties.
        let area = |o: &Orientation| o.size[0] * o.size[1];
        let best = (1..90)
            .map(|d| turned(&part.hull, d))
            .min_by(|a, b| area(a).total_cmp(&area(b)))
            .filter(|o| area(o) < w * h * (1.0 - 1e-6));
        if let Some(best) = best {
            result.push(best);
            result.push(turned(&part.hull, best.degrees - 90));
        }
    }
    result
}

/// Convex hull (counter-clockwise) of the points.
pub(crate) fn convex_hull(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut hull: Vec<[f64; 2]> = Vec::new();
    for pass in 0..2 {
        let start = hull.len();
        let iter: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for p in iter {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], *p) <= 0.0
            {
                hull.pop();
            }
            hull.push(*p);
        }
        hull.pop();
    }
    hull
}

/// Outline points of the content in canvas pixels: path points (with
/// control points) and the corners of everything else.
fn content_points(group: &usvg::Group, points: &mut Vec<[f64; 2]>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => {
                let start = points.len();
                content_points(g, points);
                // Hidden by a clip path: pulled onto its edge.
                if let Some(clip) = svg::clip_rect(g) {
                    for p in &mut points[start..] {
                        p[0] = p[0].clamp(clip.left() as f64, clip.right() as f64);
                        p[1] = p[1].clamp(clip.top() as f64, clip.bottom() as f64);
                    }
                }
            }
            usvg::Node::Path(path) => {
                let t = path.abs_transform();
                for p in path.data().points() {
                    let mut p = *p;
                    t.map_point(&mut p);
                    points.push([p.x as f64, p.y as f64]);
                }
            }
            usvg::Node::Text(text) => content_points(text.flattened(), points),
            other => {
                let b = other.abs_bounding_box();
                for (x, y) in [
                    (b.left(), b.top()),
                    (b.right(), b.top()),
                    (b.right(), b.bottom()),
                    (b.left(), b.bottom()),
                ] {
                    points.push([x as f64, y as f64]);
                }
            }
        }
    }
}

/// Exact bounds of what is drawn, in canvas pixels: usvg's stroke bounding
/// box leaves out mitred corners of turned strokes (a 300 mm frame turned
/// by 30° came out 2 mm too small), so strokes are outlined here.
fn ink_bounds(group: &usvg::Group) -> Option<tiny_skia::Rect> {
    // Objects hidden by a clip path (the canvas, see
    // svg_import::clip_to_canvas) do not widen the frame.
    svg::visible_union(group, &|node| match node {
        usvg::Node::Text(text) => ink_bounds(text.flattened()),
        usvg::Node::Path(path) => {
            let transform = path.abs_transform();
            let placed = |outline: tiny_skia::Path| {
                outline
                    .transform(transform)
                    .and_then(|p| p.compute_tight_bounds())
            };
            let fill = path.fill().and_then(|_| placed(path.data().clone()));
            let stroke = path.stroke().and_then(|stroke| {
                path.data()
                    .stroke(&stroke.to_tiny_skia(), 1.0)
                    .and_then(placed)
            });
            match (fill, stroke) {
                (Some(a), Some(b)) => tiny_skia::Rect::from_ltrb(
                    a.left().min(b.left()),
                    a.top().min(b.top()),
                    a.right().max(b.right()),
                    a.bottom().max(b.bottom()),
                ),
                (a, b) => a.or(b),
            }
        }
        other => Some(other.abs_bounding_box()),
    })
}

/// Bounds of the content without stroke width; empty groups do not count.
/// The laser cuts along the centre line, so with a gap of 0 mm adjacent
/// contours lie exactly on top of each other and "Doppelte Linien
/// entfernen" cuts them once.
fn content_bounds(group: &usvg::Group) -> Option<tiny_skia::Rect> {
    svg::visible_union(group, &|node| Some(node.abs_bounding_box()))
}

fn parts(project: &Project) -> Result<Parts, ComposeError> {
    let source = &project.svg;
    let doc = parse(source)?;
    let selectable = selection::selectable_nodes(&doc);
    let root = doc.root_element();
    let tree = usvg::Tree::from_str(source, &svg::options()).map_err(svg::SvgError::Unreadable)?;
    let size = tree.size();
    let root_start = root_start(source, root, size)?;
    let mut globals = String::new();
    let mut parts = Vec::new();
    for node in part_candidates(root) {
        let objects: Vec<usize> = selectable
            .iter()
            .enumerate()
            .filter(|(_, n)| **n == node || n.ancestors().any(|a| a == node))
            .map(|(i, _)| i)
            .collect();
        if objects.is_empty() {
            globals.push_str(&source[node.range()]);
            continue;
        }
        parts.push(source_part(source, root, node, objects)?);
    }
    let mut result = Parts {
        root_start,
        globals,
        parts,
    };
    let scale = (
        project.width_mm as f64 / size.width() as f64,
        project.height_mm as f64 / size.height() as f64,
    );
    let mut kept = Vec::new();
    for part in std::mem::take(&mut result.parts) {
        kept.extend(measured(project, &result, part, scale)?);
    }
    result.parts = kept;
    Ok(result)
}

/// Top-level elements and the elements of top-level layers.
fn part_candidates<'a, 'input>(
    root: roxmltree::Node<'a, 'input>,
) -> Vec<roxmltree::Node<'a, 'input>> {
    let mut candidates = Vec::new();
    for child in root.children().filter(|n| n.is_element()) {
        // The drawing clipped to its canvas (svg_import::clip_to_canvas):
        // its content counts as if it stood at the top level.
        if crate::svg_import::is_canvas_clip(child) {
            candidates.extend(part_candidates(child));
            continue;
        }
        let layer = child.tag_name().name() == "g"
            && child.attribute(("http://www.inkscape.org/namespaces/inkscape", "groupmode"))
                == Some("layer");
        if layer {
            candidates.extend(child.children().filter(|n| n.is_element()));
        } else {
            candidates.push(child);
        }
    }
    candidates
}

/// Where the part `node` with its `objects` lies in the source; bounds and
/// hull still empty.
fn source_part(
    source: &str,
    root: roxmltree::Node,
    node: roxmltree::Node,
    objects: Vec<usize>,
) -> Result<Part, ComposeError> {
    let mut opening = Vec::new();
    let mut closing = Vec::new();
    let ancestors: Vec<_> = node
        .ancestors()
        .skip(1)
        .take_while(|a| *a != root)
        .collect();
    for ancestor in ancestors.iter().rev() {
        let range = ancestor.range();
        let end = start_tag_end(source, range.start).ok_or(ComposeError::GroupIncomplete)?;
        opening.push(range.start..end);
        let close = source[range.clone()].rfind("</").map(|i| range.start + i);
        closing.push(close.map_or(String::new(), |c| source[c..range.end].to_string()));
    }
    let mut ids = Vec::new();
    for n in ancestors.iter().copied().chain(node.descendants()) {
        for attribute in n.attributes() {
            if attribute.namespace().is_none()
                && attribute.name() == "id"
                && let Some(value) = value_range(source, attribute.range())
            {
                ids.push(value.end);
            }
        }
    }
    ids.sort_unstable();
    Ok(Part {
        objects,
        bounds: [0.0; 4],
        hull: Vec::new(),
        pieces: vec![Piece {
            opening,
            closing,
            body: node.range(),
        }],
        ids,
    })
}

/// The part with its bounds and hull on the bed, measured alone with the
/// shared definitions; `scale` is mm per canvas pixel. `None` if it draws
/// nothing.
fn measured(
    project: &Project,
    shared: &Parts,
    mut part: Part,
    (sx, sy): (f64, f64),
) -> Result<Option<Part>, ComposeError> {
    let alone = format!(
        "{}{}{}</svg>",
        shared.root_start,
        shared.globals,
        shared.text(&project.svg, &part, None)
    );
    let tree = usvg::Tree::from_str(&alone, &svg::options())?;
    let Some(b) = content_bounds(tree.root()) else {
        return Ok(None);
    };
    part.bounds = [
        project.x_mm as f64 + b.x() as f64 * sx,
        project.y_mm as f64 + b.y() as f64 * sy,
        b.width() as f64 * sx,
        b.height() as f64 * sy,
    ];
    let mut points = Vec::new();
    content_points(tree.root(), &mut points);
    part.hull = convex_hull(
        points
            .into_iter()
            .map(|[x, y]| [project.x_mm as f64 + x * sx, project.y_mm as f64 + y * sy])
            .collect(),
    );
    Ok(Some(part))
}

/// Splits the free rectangles around a used one and drops contained ones.
fn split(free: &mut Vec<[f64; 4]>, used: [f64; 4]) {
    let mut next = Vec::new();
    for r in free.drain(..) {
        let overlaps = used[0] < r[0] + r[2]
            && used[0] + used[2] > r[0]
            && used[1] < r[1] + r[3]
            && used[1] + used[3] > r[1];
        if !overlaps {
            next.push(r);
            continue;
        }
        if used[0] > r[0] {
            next.push([r[0], r[1], used[0] - r[0], r[3]]);
        }
        if used[0] + used[2] < r[0] + r[2] {
            let x = used[0] + used[2];
            next.push([x, r[1], r[0] + r[2] - x, r[3]]);
        }
        if used[1] > r[1] {
            next.push([r[0], r[1], r[2], used[1] - r[1]]);
        }
        if used[1] + used[3] < r[1] + r[3] {
            let y = used[1] + used[3];
            next.push([r[0], y, r[2], r[1] + r[3] - y]);
        }
    }
    let contains = |a: &[f64; 4], b: &[f64; 4]| {
        a[0] <= b[0] && a[1] <= b[1] && a[0] + a[2] >= b[0] + b[2] && a[1] + a[3] >= b[1] + b[3]
    };
    let mut kept: Vec<[f64; 4]> = Vec::new();
    for (i, r) in next.iter().enumerate() {
        let inside = next
            .iter()
            .enumerate()
            .any(|(j, o)| j != i && contains(o, r) && (o != r || j < i));
        if !inside && r[2] > 1e-9 && r[3] > 1e-9 {
            kept.push(*r);
        }
    }
    *free = kept;
}

/// Explicit object lists of all steps after objects were copied or moved.
fn remap(project: &mut Project, map: impl Fn(usize) -> Vec<usize>) {
    for step in &mut project.steps {
        step.objects = step.objects.iter().flat_map(|o| map(*o)).collect();
        step.objects.sort_unstable();
    }
}

/// Steps list their objects (individual assignment).
fn individual(project: &Project) -> bool {
    !project.steps.is_empty() && project.steps.iter().all(|s| s.filters.is_none() && !s.rest)
}

fn style(operation: Operation) -> (&'static str, &'static str) {
    match operation {
        Operation::Cut => ("none", "#ff0000"),
        Operation::Mark => ("none", "#00ff00"),
        Operation::Engrave | Operation::Engrave3d => ("#000000", "none"),
    }
}

fn union(a: Option<[f64; 4]>, b: Option<[f64; 4]>) -> Option<[f64; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let x0 = a[0].min(b[0]);
            let y0 = a[1].min(b[1]);
            let x1 = (a[0] + a[2]).max(b[0] + b[2]);
            let y1 = (a[1] + a[3]).max(b[1] + b[3]);
            Some([x0, y0, x1 - x0, y1 - y0])
        }
        (a, None) => a,
        (None, b) => b,
    }
}

fn motif_bounds(project: &Project) -> Option<[f64; 4]> {
    (!project.svg.is_empty()).then_some([
        project.x_mm as f64,
        project.y_mm as f64,
        project.width_mm as f64,
        project.height_mm as f64,
    ])
}

/// The project with a new document in bed millimetres covering `bounds`.
fn with_document(project: &Project, body: &str, bounds: [f64; 4]) -> Result<Project, ComposeError> {
    let [x, y, w, h] = bounds;
    if !(w > 0.0 && h > 0.0) {
        return Err(ComposeError::NoArea);
    }
    let document = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}mm" height="{}mm" viewBox="{} {} {} {}">{body}</svg>"#,
        num(w),
        num(h),
        num(x),
        num(y),
        num(w),
        num(h)
    );
    check_size(&document)?;
    let mut result = Project {
        svg: document,
        x_mm: x as f32,
        y_mm: y as f32,
        width_mm: w as f32,
        height_mm: h as f32,
        // Gedreht, kopiert oder ergänzt passt der Text nicht mehr zur Zeichnung.
        part_text: None,
        part_rotation_deg: 0.0,
        ..project.clone()
    };
    if result.name.is_empty() {
        result.name = tr("Schild").into();
    }
    result.validate_document()?;
    Ok(result)
}

/// Path data of a shape at its own origin and its bounds `[x, y, w, h]`.
pub(crate) fn outline(shape: &Shape) -> Result<(String, [f64; 4]), ComposeError> {
    let positive = |v: f64| v.is_finite() && v > 0.0 && v <= 10_000.0;
    match shape {
        Shape::Rectangle {
            width_mm: w,
            height_mm: h,
            corner_mm: r,
        } => {
            if !positive(*w) || !positive(*h) || !r.is_finite() || *r < 0.0 {
                return Err(ComposeError::Rectangle);
            }
            let r = r.min(w / 2.0).min(h / 2.0);
            let d = if r > 0.0 {
                format!(
                    "M{r} 0H{}A{r} {r} 0 0 1 {w} {r}V{}A{r} {r} 0 0 1 {} {h}H{r}A{r} {r} 0 0 1 0 {}V{r}A{r} {r} 0 0 1 {r} 0Z",
                    w - r,
                    h - r,
                    w - r,
                    h - r
                )
            } else {
                format!("M0 0H{w}V{h}H0Z")
            };
            Ok((d, [0.0, 0.0, *w, *h]))
        }
        Shape::Ellipse {
            width_mm: w,
            height_mm: h,
        } => {
            if !positive(*w) || !positive(*h) {
                return Err(ComposeError::Ellipse);
            }
            let (rx, ry) = (w / 2.0, h / 2.0);
            Ok((
                format!("M0 {ry}A{rx} {ry} 0 1 0 {w} {ry}A{rx} {ry} 0 1 0 0 {ry}Z"),
                [0.0, 0.0, *w, *h],
            ))
        }
        Shape::Polygon { sides, diameter_mm } => {
            if !(3..=100).contains(sides) || !positive(*diameter_mm) {
                return Err(ComposeError::Polygon);
            }
            Ok(polygon(
                (0..*sides).map(|i| (diameter_mm / 2.0, i as f64 / *sides as f64)),
            ))
        }
        Shape::Star {
            points,
            diameter_mm,
            inner_percent,
        } => {
            if !(3..=100).contains(points)
                || !positive(*diameter_mm)
                || !(5.0..=95.0).contains(inner_percent)
            {
                return Err(ComposeError::Star);
            }
            let outer = diameter_mm / 2.0;
            let inner = outer * inner_percent / 100.0;
            Ok(polygon((0..2 * points).map(|i| {
                (
                    if i % 2 == 0 { outer } else { inner },
                    i as f64 / (2 * points) as f64,
                )
            })))
        }
        Shape::Text { .. } => text_outline(shape),
    }
}

/// Closed polygon from (radius, fraction of a turn) pairs, first at the top.
fn polygon(corners: impl Iterator<Item = (f64, f64)>) -> (String, [f64; 4]) {
    let points: Vec<(f64, f64)> = corners
        .map(|(r, t)| {
            let a = t * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            (r * a.cos(), r * a.sin())
        })
        .collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in &points {
        (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
    }
    let mut d = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        write!(
            d,
            "{}{} {}",
            if i == 0 { "M" } else { "L" },
            num(*x),
            num(*y)
        )
        .expect("Schreiben in einen String gelingt immer");
    }
    d.push('Z');
    (d, [x0, y0, x1 - x0, y1 - y0])
}

/// Text converted to outlines with the application's fonts.
fn text_outline(shape: &Shape) -> Result<(String, [f64; 4]), ComposeError> {
    let Shape::Text {
        text,
        font,
        size_mm,
        bold,
        italic,
        align,
        line_spacing,
    } = shape
    else {
        unreachable!()
    };
    if !size_mm.is_finite() || !(0.5..=1000.0).contains(size_mm) {
        return Err(ComposeError::FontSize);
    }
    if !line_spacing.is_finite() || !(0.5..=5.0).contains(line_spacing) {
        return Err(ComposeError::LineSpacing);
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines.iter().all(|l| l.trim().is_empty()) || text.chars().count() > 2000 {
        return Err(ComposeError::TextLength);
    }
    let anchor = match align {
        Align::Left => "start",
        Align::Center => "middle",
        Align::Right => "end",
    };
    let mut spans = String::new();
    for (i, line) in lines.iter().enumerate() {
        write!(
            spans,
            r#"<tspan x="0" y="{}">{}</tspan>"#,
            num(i as f64 * size_mm * line_spacing),
            escape(line)
        )
        .expect("Schreiben in einen String gelingt immer");
    }
    let source = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text xml:space="preserve" font-family="{}" font-size="{}" font-weight="{}" font-style="{}" text-anchor="{anchor}">{spans}</text></svg>"#,
        escape(font),
        num(*size_mm),
        if *bold { "bold" } else { "normal" },
        if *italic { "italic" } else { "normal" },
    );
    let tree = usvg::Tree::from_str(&source, &svg::options())?;
    let mut d = String::new();
    let mut bounds: Option<tiny_skia::Rect> = None;
    collect(tree.root(), &mut d, &mut bounds);
    let b = bounds.ok_or(ComposeError::NoOutlines)?;
    Ok((
        d,
        [
            b.x() as f64,
            b.y() as f64,
            b.width() as f64,
            b.height() as f64,
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ltt;

    #[test]
    fn files_as_parts_can_keep_the_whole_drawing() {
        let dir = std::env::temp_dir().join(format!("visicut-fit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("wide.svg");
        std::fs::write(
            &file,
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"><rect x="-50" y="0" width="150" height="50"/></svg>"#,
        )
        .unwrap();
        let width = |whole| {
            let (project, _) =
                add_files_as_parts(&demo(), std::slice::from_ref(&file), whole).unwrap();
            project.width_mm
        };
        let (clipped, whole) = (width(false), width(true));
        std::fs::remove_dir_all(&dir).ok();
        assert!(whole > clipped * 1.4, "{clipped} / {whole}");
    }

    fn demo() -> Project {
        Project {
            svg: include_str!("../examples/demo.svg").into(),
            x_mm: 20.0,
            y_mm: 30.0,
            width_mm: 100.0,
            height_mm: 60.0,
            ..Default::default()
        }
    }

    use crate::svg_edit::tests::STYLED;
    #[test]
    fn appending_places_drawing_beside_and_keeps_assignments() {
        let mut project = Project {
            svg: STYLED.into(),
            x_mm: 10.0,
            y_mm: 10.0,
            width_mm: 40.0,
            height_mm: 20.0,
            ..Default::default()
        };
        project.steps.push(JobStep {
            objects: vec![0, 1],
            ..JobStep::new(Operation::Cut)
        });
        let before = selection::objects(&project.svg).unwrap().len();
        let (result, notes) = append(&project, STYLED).unwrap();
        assert_eq!(selection::objects(&result.svg).unwrap().len(), 2 * before);
        assert_eq!(result.steps[0].objects, vec![0, 1]);
        assert!(notes[0].contains("keinem Schritt"));
        assert_eq!((result.x_mm, result.y_mm), (10.0, 10.0));
        assert!((result.width_mm - 85.0).abs() < 1e-3 && (result.height_mm - 20.0).abs() < 1e-3);
        // Names of the second drawing no longer collide.
        assert!(result.svg.contains(r#"id="r-2""#) && result.svg.contains(r##"href="#r-2""##));
        assert!(result.svg.contains(".cls-1-2{") && result.svg.contains(r#"class="cls-1-2""#));
        assert!(result.svg.contains("url(#g-2)") && result.svg.contains(r#"id="g-2""#));
        svg::render(&result.svg).unwrap();
    }

    #[test]
    fn appending_moves_below_when_the_right_side_is_full() {
        let project = Project {
            svg: STYLED.into(),
            x_mm: 940.0,
            y_mm: 10.0,
            width_mm: 40.0,
            height_mm: 20.0,
            ..Default::default()
        };
        let (result, notes) = append(&project, STYLED).unwrap();
        assert!(notes.is_empty());
        assert!((result.height_mm - 45.0).abs() < 1e-3 && (result.width_mm - 40.0).abs() < 1e-3);
        assert!(append(&Project::default(), STYLED).is_err());
    }

    #[test]
    fn shapes_have_exact_bounds() {
        let (_, b) = outline(&Shape::Polygon {
            sides: 4,
            diameter_mm: 20.0,
        })
        .unwrap();
        assert!((b[2] - 20.0).abs() < 1e-9 && (b[3] - 20.0).abs() < 1e-9);
        assert!(
            outline(&Shape::Star {
                points: 2,
                diameter_mm: 10.0,
                inner_percent: 50.0
            })
            .is_err()
        );
        assert!(
            outline(&Shape::Rectangle {
                width_mm: 0.0,
                height_mm: 1.0,
                corner_mm: 0.0
            })
            .is_err()
        );
    }

    #[test]
    fn text_becomes_outlines_in_millimetres() {
        let shape = Shape::Text {
            text: "Hallo\nWelt".into(),
            font: "sans-serif".into(),
            size_mm: 10.0,
            bold: false,
            italic: false,
            align: Align::Left,
            line_spacing: 1.2,
        };
        let (d, b) = outline(&shape).unwrap();
        assert!(d.starts_with('M') && d.contains('Z'));
        // Two lines of 10 mm text: roughly 7 + 12 mm high, wider than tall.
        assert!(b[3] > 15.0 && b[3] < 25.0, "{b:?}");
        assert!(b[2] > 20.0, "{b:?}");
    }

    #[test]
    fn adding_keeps_the_motif_and_its_assignments() {
        let mut project = demo();
        let count = selection::objects(&project.svg).unwrap().len();
        project.steps = vec![JobStep {
            objects: (0..count).collect(),
            ..JobStep::new(Operation::Engrave)
        }];
        let before = ltt::prepare(&project).unwrap();
        let (added, ids) = add_objects(
            &project,
            &[NewObject {
                shape: Shape::Rectangle {
                    width_mm: 20.0,
                    height_mm: 10.0,
                    corner_mm: 2.0,
                },
                operation: Operation::Cut,
                x_mm: 200.0,
                y_mm: 40.0,
            }],
        )
        .unwrap();
        assert_eq!(ids, vec![count]);
        assert_eq!(selection::objects(&added.svg).unwrap().len(), count + 1);
        assert_eq!((added.x_mm, added.y_mm), (20.0, 30.0));
        assert!((added.width_mm - 200.0).abs() < 1e-3);
        assert_eq!(added.steps[0].objects, (0..count).collect::<Vec<_>>());
        assert_eq!(added.steps[1].operation, Operation::Cut);
        assert_eq!(added.steps[1].objects, vec![count]);
        // The engraving of the motif is unchanged on the bed.
        let after = ltt::prepare(&added).unwrap();
        let engrave = |job: &ltt::PreparedJob| {
            job.jobs
                .iter()
                .find(|j| j.operation == Operation::Engrave)
                .unwrap()
                .bytes
                .clone()
        };
        let (a, b) = (engrave(&before), engrave(&after));
        // f32 transforms of the nested motif may move a raster edge by one
        // pixel; the engraving stays the same within that.
        assert!(
            a.len().abs_diff(b.len()) * 100 < a.len(),
            "{} {}",
            a.len(),
            b.len()
        );
        let lines = |job: &ltt::PreparedJob| job.steps[0].description.clone();
        let (l0, l1) = (lines(&before), lines(&after));
        let count_of = |text: &str| -> i64 { text.split(' ').next().unwrap().parse().unwrap() };
        assert!((count_of(&l0) - count_of(&l1)).abs() <= 1, "{l0} / {l1}");
        let cut = after
            .jobs
            .iter()
            .find(|j| j.operation == Operation::Cut)
            .unwrap();
        assert!(!cut.bytes.is_empty());
        // Adding again nests once more and keeps everything.
        let (twice, _) = add_objects(
            &added,
            &[NewObject {
                shape: Shape::Ellipse {
                    width_mm: 5.0,
                    height_mm: 5.0,
                },
                operation: Operation::Mark,
                x_mm: 5.0,
                y_mm: 5.0,
            }],
        )
        .unwrap();
        assert_eq!((twice.x_mm, twice.y_mm), (5.0, 5.0));
        assert_eq!(selection::objects(&twice.svg).unwrap().len(), count + 2);
        ltt::prepare(&twice).unwrap();
    }

    #[test]
    fn a_sign_starts_an_empty_project() {
        let objects = sign(&Sign::default()).unwrap();
        // Plate, two holes, text.
        assert_eq!(objects.len(), 4);
        let (project, ids) = add_objects(&Project::default(), &objects).unwrap();
        assert_eq!(project.steps.len(), 2);
        assert_eq!(ids.len(), 4);
        assert_eq!((project.x_mm, project.y_mm), (10.0, 10.0));
        assert!((project.width_mm - 150.0).abs() < 1e-3);
        let job = ltt::prepare(&project).unwrap();
        assert!(job.jobs.iter().any(|j| j.operation == Operation::Engrave));
        assert!(job.jobs.iter().any(|j| j.operation == Operation::Cut));
    }

    #[test]
    fn arrays_copy_the_motif_and_its_assignments() {
        let mut project = demo();
        let count = selection::objects(&project.svg).unwrap().len();
        project.steps = vec![JobStep {
            objects: vec![0],
            ..JobStep::new(Operation::Cut)
        }];
        let copies = array(&project, 3, 2, 5.0, 4.0).unwrap();
        assert_eq!(selection::objects(&copies.svg).unwrap().len(), 6 * count);
        assert!((copies.width_mm - 310.0).abs() < 1e-3);
        assert!((copies.height_mm - 124.0).abs() < 1e-3);
        assert_eq!(
            copies.steps[0].objects,
            (0..6).map(|c| c * count).collect::<Vec<_>>()
        );
        // Ids stay unique.
        assert!(copies.svg.contains("-k6\""));
        ltt::prepare(&copies).unwrap();
        assert!(array(&project, 1, 1, 0.0, 0.0).is_err());
        assert!(array(&project, 30, 30, 0.0, 0.0).is_err());
    }

    #[test]
    fn a_drawing_clipped_to_its_canvas_counts_only_what_is_shown() {
        // Page 100×50 with two shapes; a third at x = 400 lies beyond the page.
        let page = |extra: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="10" y="10" width="20" height="20" fill="none" stroke="red"/><circle cx="70" cy="25" r="10" fill="none" stroke="red"/>{extra}</svg>"#
            )
        };
        let shown = page("");
        let clipped = crate::svg_import::clip_to_canvas(&page(
            r#"<rect x="400" y="10" width="20" height="20" fill="none" stroke="red"/>"#,
        ))
        .expect("reaches beyond the page");
        // The frame for turning: the hidden object no longer widens it.
        let frame = [0.0, 0.0, 100.0, 50.0];
        let (a, b) = (
            content_mm(&clipped, frame).unwrap(),
            content_mm(&shown, frame).unwrap(),
        );
        for (a, b) in a.iter().zip(b) {
            assert!((a - b).abs() < 1e-3, "{a:?} {b:?}");
        }
        // Nesting still sees the shapes one by one, inside the clip.
        let project = |svg: String| Project {
            svg,
            width_mm: 100.0,
            height_mm: 50.0,
            ..Project::default()
        };
        // The hidden one draws nothing and is left out.
        let nested = parts(&project(clipped)).unwrap().parts;
        assert_eq!(nested.len(), 2);
        assert!(nested.iter().all(|p| p.bounds[0] + p.bounds[2] < 100.0));
        // A shape flush with the page edge is no reason to clip.
        let flush = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10"><rect width="20" height="10" fill="none" stroke="red"/></svg>"#;
        assert!(crate::svg_import::clip_to_canvas(flush).is_none());
    }

    #[test]
    fn reload_keeps_the_choice_between_page_and_whole_drawing() {
        let dir =
            std::env::temp_dir().join(format!("visicutr-reload-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("teil.svg");
        // Page 100×50 mm, one shape on it and `extra` beyond it.
        let drawing = |extra: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="10" y="10" width="20" height="20" fill="none" stroke="red"/><rect x="{extra}" y="10" width="20" height="20" fill="none" stroke="red"/></svg>"#
            )
        };
        std::fs::write(&file, drawing(150)).unwrap();
        let part = |svg: String| {
            let [width_mm, height_mm] = svg::natural_size_mm(&svg).unwrap();
            Project {
                svg,
                part_source_file: Some(file.display().to_string()),
                width_mm,
                height_mm,
                ..Project::default()
            }
        };
        let whole = part(crate::svg_import::frame_drawing(drawing(150), true));
        let page = part(crate::svg_import::frame_drawing(drawing(150), false));
        assert!(whole.svg != page.svg);
        // Unchanged file: neither part changes, whatever was chosen.
        for project in [&whole, &page] {
            let (same, changed, _) = reload_parts(project, false);
            assert_eq!(changed, 0);
            assert_eq!(same.svg, project.svg);
        }
        // The file changed: „Alles importieren“ still shows (and lasers)
        // the shape beyond the page, „Nur Zeichenfläche“ still hides it.
        std::fs::write(&file, drawing(200)).unwrap();
        let (reloaded, changed, _) = reload_parts(&whole, false);
        assert_eq!(changed, 1);
        assert!(!crate::svg_import::has_canvas_clip(&reloaded.svg));
        assert!(reloaded.width_mm > 200.0, "{}", reloaded.width_mm);
        let (reloaded, changed, _) = reload_parts(&page, false);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(changed, 1);
        assert!(crate::svg_import::has_canvas_clip(&reloaded.svg));
        assert!((reloaded.width_mm - 100.0).abs() < 0.01);
    }

    #[test]
    fn reload_keeps_position_scale_and_rules() {
        let dir = std::env::temp_dir().join(format!("visicutr-reload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("teil.svg");
        let drawing = |w: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="10mm" viewBox="0 0 {w} 10"><rect width="{w}" height="10" fill="none" stroke="red"/></svg>"#
            )
        };
        std::fs::write(&file, drawing(20)).unwrap();
        let project = Project {
            svg: drawing(20),
            part_source_file: Some(file.display().to_string()),
            x_mm: 30.0,
            y_mm: 40.0,
            // Auf das Doppelte skaliert.
            width_mm: 40.0,
            height_mm: 20.0,
            ..Project::default()
        };
        let (same, changed, notes) = reload_parts(&project, false);
        assert_eq!((changed, notes.len()), (0, 0));
        assert_eq!(same.svg, project.svg);
        std::fs::write(&file, drawing(30)).unwrap();
        let (reloaded, changed, notes) = reload_parts(&project, false);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!((changed, notes), (1, Vec::<String>::new()));
        assert!(reloaded.svg.contains(r#"width="30mm""#));
        assert_eq!((reloaded.x_mm, reloaded.y_mm), (30.0, 40.0));
        assert!((reloaded.width_mm - 60.0).abs() < 0.01);
        assert!((reloaded.height_mm - 20.0).abs() < 0.01);
        assert_eq!(reloaded.part_source_file, project.part_source_file);
        // Fehlt die Datei, bleibt alles wie es war.
        let (kept, changed, notes) = reload_parts(&reloaded, false);
        assert_eq!((changed, notes.len()), (0, 1));
        assert_eq!(kept.svg, reloaded.svg);
    }

    #[test]
    fn parameters_render_the_part_again_and_survive_a_reload() {
        use crate::import::ParameterValue;
        let dir = std::env::temp_dir().join(format!("visicutr-param-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("kiste.psvg");
        std::fs::write(
            &file,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><defs><ref param="$breite" default="20"/></defs><rect x="0" y="0" width="{$breite}" height="10" fill="none" stroke="red"/></svg>"#,
        )
        .unwrap();
        let (project, _) =
            add_files_as_parts(&Project::default(), std::slice::from_ref(&file), false).unwrap();
        assert!(project.part_parametric.is_some());
        let mut project = project;
        project.x_mm = 50.0;
        let (changed, _) = set_parameters(
            &project,
            vec![("breite".into(), ParameterValue::Number(35.0))],
        )
        .unwrap();
        assert!(changed.svg.contains(r#"width="35""#), "{}", changed.svg);
        assert_eq!(changed.x_mm, 50.0);
        assert_eq!(
            changed.part_parametric.as_ref().unwrap().values,
            [("breite".to_string(), ParameterValue::Number(35.0))]
        );
        // Neu laden nimmt die geänderte Vorlage, behält aber die Werte.
        std::fs::write(
            &file,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><defs><ref param="$breite" default="20"/></defs><rect x="0" y="0" width="{$breite}" height="20" fill="none" stroke="red"/></svg>"#,
        )
        .unwrap();
        let (reloaded, count, notes) = reload_parts(&changed, false);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!((count, notes), (1, Vec::<String>::new()));
        assert!(reloaded.svg.contains(r#"width="35""#) && reloaded.svg.contains(r#"height="20""#));
        assert!(set_parameters(&Project::default(), Vec::new()).is_err());
    }

    #[test]
    fn new_signs_become_parts_of_their_own() {
        let sign = super::sign(&Sign::default()).unwrap();
        let bed = [0.0, 0.0, 1000.0, 600.0];
        let first = add_objects_as_part(&Project::default(), &sign, "Schild", bed).unwrap();
        assert_eq!(first.part_count(), 1);
        let second = add_objects_as_part(&first, &sign, "Schild", bed).unwrap();
        assert_eq!(second.part_count(), 2);
        // Das erste Schild bleibt unverändert, das zweite ist gewählt.
        assert_eq!(second.parts[0].svg, first.svg);
        assert_eq!(second.active_part, 1);
        // Nicht auf das erste, sondern mit Abstand daneben.
        let [a, b] = [second.parts[0].clone(), second.active()];
        let gap = APPEND_GAP_MM as f32 - 0.01;
        assert!(
            b.x_mm >= a.x_mm + a.width_mm + gap
                || a.x_mm >= b.x_mm + b.width_mm + gap
                || b.y_mm >= a.y_mm + a.height_mm + gap
                || a.y_mm >= b.y_mm + b.height_mm + gap,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn text_parts_stay_editable() {
        let bed = [0.0, 0.0, 1000.0, 600.0];
        let source = TextSource {
            text: "Hallo".into(),
            font: "sans-serif".into(),
            size_mm: 10.0,
            bold: false,
            italic: false,
            align: Align::Left,
            line_spacing: 1.2,
            operation: Operation::Engrave,
            rotate_deg: 0.0,
            mirrored: false,
        };
        let first = add_text(&Project::default(), &source, bed).unwrap();
        assert_eq!(first.part_text.as_ref(), Some(&source));
        // Ein zweites Teil (Form) erbt den Text nicht; das erste behält ihn.
        let rectangle = NewObject {
            shape: Shape::Rectangle {
                width_mm: 20.0,
                height_mm: 10.0,
                corner_mm: 0.0,
            },
            operation: Operation::Cut,
            x_mm: 0.0,
            y_mm: 0.0,
        };
        let both = add_objects_as_part(&first, &[rectangle], "Form", bed).unwrap();
        assert_eq!(both.part_text, None);
        assert_eq!(both.parts[0].text.as_ref(), Some(&source));
        // Bearbeiten: neue Umrisse an derselben Stelle, länger mit mehr Text.
        let longer = TextSource {
            text: "Hallo Welt".into(),
            ..source.clone()
        };
        let edited = set_text(&first, &longer).unwrap();
        assert_eq!(edited.part_count(), 1);
        assert_eq!((edited.x_mm, edited.y_mm), (first.x_mm, first.y_mm));
        assert!(
            edited.width_mm > first.width_mm + 10.0,
            "{}",
            edited.width_mm
        );
        assert_eq!(edited.part_text.as_ref(), Some(&longer));
        assert_ne!(edited.svg, first.svg);
        // Im Projekt gespeichert und wieder geöffnet bleibt der Text erhalten.
        let saved = serde_json::to_string(&both).unwrap();
        let opened: Project = serde_json::from_str(&saved).unwrap();
        assert_eq!(opened.parts[0].text.as_ref(), Some(&source));
        // Gedreht bleibt der Text bearbeitbar und behält die Drehung.
        let turned = transform(&first, 90.0, false, false).unwrap();
        let stored = turned.part_text.as_ref().unwrap();
        assert_eq!((stored.rotate_deg, stored.mirrored), (90.0, false));
        assert!(turned.height_mm > turned.width_mm);
        let edited = set_text(&turned, &longer).unwrap();
        assert_eq!(edited.part_text.as_ref().unwrap().rotate_deg, 90.0);
        assert!(
            edited.height_mm > turned.height_mm + 10.0,
            "{}",
            edited.height_mm
        );
        assert!(
            (edited.width_mm - turned.width_mm).abs() < 0.5,
            "{}",
            edited.width_mm
        );
        // Gespiegelt ebenso.
        let mirrored = transform(&first, 0.0, true, false).unwrap();
        assert!(mirrored.part_text.as_ref().unwrap().mirrored);
        let edited = set_text(&mirrored, &longer).unwrap();
        assert!(edited.part_text.as_ref().unwrap().mirrored);
        assert!(edited.svg.contains("scale(-1 1)"), "{}", edited.svg);
    }

    #[test]
    fn copied_parts_paste_in_view_or_in_place() {
        let bed = [0.0, 0.0, 1000.0, 600.0];
        let sign = super::sign(&Sign::default()).unwrap();
        let project = add_objects_as_part(&Project::default(), &sign, "Schild", bed).unwrap();
        let part = project.active();
        let text = part_to_clipboard(&part);
        assert_eq!(part_from_clipboard(&text).as_ref(), Some(&part));
        assert_eq!(part_from_clipboard("Hallo"), None);
        assert_eq!(
            part_from_clipboard(&format!("{CLIPBOARD_MARK}\nkein JSON")),
            None
        );
        // An Originalposition: genau darauf, mit allen Einstellungen.
        let in_place = paste_part(&project, part.clone(), None).unwrap();
        assert_eq!(in_place.part_count(), 2);
        assert_eq!(in_place.active_part, 1);
        assert_eq!(in_place.active(), part);
        // Einfügen: im sichtbaren Ausschnitt neben dem Original.
        let view = [0.0, 0.0, 1000.0, 600.0];
        let pasted = paste_part(&project, part.clone(), Some(view)).unwrap();
        let copy = pasted.active();
        assert_eq!(
            (copy.width_mm, copy.svg.as_str()),
            (part.width_mm, part.svg.as_str())
        );
        assert!(
            copy.x_mm >= part.x_mm + part.width_mm
                || copy.y_mm >= part.y_mm + part.height_mm
                || copy.x_mm + copy.width_mm <= part.x_mm
                || copy.y_mm + copy.height_mm <= part.y_mm,
            "{copy:?}"
        );
        // Ein leeres Teil wird nicht eingefügt.
        let empty = crate::project::Part {
            svg: String::new(),
            ..part
        };
        assert!(paste_part(&project, empty, None).is_err());
    }

    #[test]
    fn removing_objects_from_a_drawing_without_a_size_moves_nothing() {
        let project = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="200" height="100"/><rect x="50" y="40" width="20" height="10"/></svg>"#.into(),
            width_mm: 200.0,
            height_mm: 100.0,
            ..Project::default()
        };
        let removed = remove_objects(&project, &[0]).unwrap();
        let content = removed.content_at(0.0, 0.0);
        assert!(
            content
                .iter()
                .zip([50.0, 40.0, 70.0, 50.0])
                .all(|(a, b)| (a - b).abs() < 1e-3),
            "{content:?}"
        );
    }

    #[test]
    fn ignored_objects_do_not_move_the_pivot() {
        // Der große Rahmen ist ignoriert, geschnitten wird nur das Rechteck
        // mit der Mitte bei 160/125 auf dem Bett.
        let mut project = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="100mm" viewBox="0 0 200 100"><rect x="1" y="1" width="198" height="98" stroke="blue" fill="none"/><rect x="50" y="20" width="20" height="10" stroke="red" fill="none"/></svg>"#.into(),
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 200.0,
            height_mm: 100.0,
            ..Project::default()
        };
        assert_eq!(project.pivot(), [200.0, 150.0]);
        let mut step = JobStep::new(Operation::Cut);
        step.objects = vec![1];
        project.steps = vec![step];
        let near = |a: [f64; 2], b: [f64; 2]| {
            assert!(
                (a[0] - b[0]).abs() < 0.02 && (a[1] - b[1]).abs() < 0.02,
                "{a:?} {b:?}"
            );
        };
        near(project.pivot(), [160.0, 125.0]);
        for degrees in [90.0, 180.0, 270.0, 30.0] {
            let turned = transform(&project, degrees, false, false).unwrap();
            near(turned.pivot(), [160.0, 125.0]);
            // Nichts wandert beim Zurückdrehen.
            let back = transform(&turned, -degrees, false, false).unwrap();
            near(back.pivot(), [160.0, 125.0]);
        }
        // Eine Vierteldrehung nimmt den ganzen Rahmen mit.
        let turned = transform(&project, 90.0, false, false).unwrap();
        near([turned.x_mm.into(), turned.y_mm.into()], [85.0, 65.0]);
        assert_eq!((turned.width_mm, turned.height_mm), (100.0, 200.0));
        // Nur gespiegelt bleibt der Rahmen stehen.
        let mirrored = transform(&project, 0.0, true, false).unwrap();
        assert_eq!((mirrored.x_mm, mirrored.y_mm), (100.0, 100.0));
    }

    #[test]
    fn a_part_remembers_how_far_it_is_turned() {
        let project = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20"><rect x="1" y="1" width="38" height="18" stroke="red" fill="none"/></svg>"#.into(),
            x_mm: 100.0,
            y_mm: 100.0,
            width_mm: 40.0,
            height_mm: 20.0,
            ..Project::default()
        };
        let turned = transform(&project, 30.0, false, false).unwrap();
        assert_eq!(turned.part_rotation_deg, 30.0);
        let further = transform(&turned, -90.0, false, false).unwrap();
        assert_eq!(further.part_rotation_deg, -60.0);
        // Spiegeln kehrt die Richtung um, beides zusammen nicht.
        let mirrored = transform(&turned, 0.0, true, false).unwrap();
        assert_eq!(mirrored.part_rotation_deg, -30.0);
        let both = transform(&turned, 0.0, true, true).unwrap();
        assert_eq!(both.part_rotation_deg, 30.0);
        let half = transform(&turned, 150.0, false, false).unwrap();
        assert_eq!(half.part_rotation_deg, 180.0);
        // Gespeichert nur, wenn gedreht; ältere Dateien haben 0°.
        let file = serde_json::to_string(&turned).unwrap();
        let read: Project = serde_json::from_str(&file).unwrap();
        assert_eq!(read.part_rotation_deg, 30.0);
        assert!(
            !serde_json::to_string(&project)
                .unwrap()
                .contains("rotation_deg")
        );
        // Kopien in einem Raster sind eine neue Zeichnung.
        let copies = duplicate(&turned, 5.0).unwrap();
        assert_eq!(copies.part_rotation_deg, 0.0);
    }

    #[test]
    fn text_orientation_follows_turns_and_mirrors() {
        // Lage als Matrix: erst waagrecht spiegeln, dann drehen (wie `transform`).
        type M = [[f64; 2]; 2];
        let mul = |a: M, b: M| -> M {
            [
                [
                    a[0][0] * b[0][0] + a[0][1] * b[1][0],
                    a[0][0] * b[0][1] + a[0][1] * b[1][1],
                ],
                [
                    a[1][0] * b[0][0] + a[1][1] * b[1][0],
                    a[1][0] * b[0][1] + a[1][1] * b[1][1],
                ],
            ]
        };
        let turn = |deg: f64| -> M {
            let (s, c) = deg.to_radians().sin_cos();
            [[c, -s], [s, c]]
        };
        let scale = |x: f64, y: f64| -> M { [[x, 0.0], [0.0, y]] };
        let orientation = |t: &TextSource| {
            mul(
                turn(t.rotate_deg),
                scale(if t.mirrored { -1.0 } else { 1.0 }, 1.0),
            )
        };
        let mut text = TextSource {
            text: "A".into(),
            font: "sans-serif".into(),
            size_mm: 10.0,
            bold: false,
            italic: false,
            align: Align::Left,
            line_spacing: 1.2,
            operation: Operation::Engrave,
            rotate_deg: 0.0,
            mirrored: false,
        };
        let mut expected = scale(1.0, 1.0);
        for (deg, h, v) in [
            (90.0, false, false),
            (0.0, true, false),
            (30.0, false, false),
            (0.0, false, true),
            (0.0, true, true),
            (45.0, true, false),
        ] {
            expected = mul(
                mul(
                    turn(deg),
                    scale(if h { -1.0 } else { 1.0 }, if v { -1.0 } else { 1.0 }),
                ),
                expected,
            );
            text = text.turned(deg, h, v);
            let got = orientation(&text);
            for (row, want) in got.iter().zip(expected) {
                for (g, w) in row.iter().zip(want) {
                    assert!(
                        (g - w).abs() < 1e-9,
                        "{deg} {h} {v}: {got:?} != {expected:?}"
                    );
                }
            }
        }
        // Zweimal spiegeln hebt sich auf.
        let back = text.turned(0.0, true, false).turned(0.0, true, false);
        assert_eq!(back.mirrored, text.mirrored);
        assert!((back.rotate_deg - text.rotate_deg).abs() < 1e-9);
    }

    #[test]
    fn new_parts_go_into_the_visible_part_of_the_bed() {
        let sign = super::sign(&Sign::default()).unwrap();
        // Auf 400 × 200 mm unten rechts gezoomt: mittig darin.
        let view = [500.0, 300.0, 400.0, 200.0];
        let first = add_objects_as_part(&Project::default(), &sign, "Schild", view).unwrap();
        let centre = |p: &Project| (p.x_mm + p.width_mm / 2.0, p.y_mm + p.height_mm / 2.0);
        let (cx, cy) = centre(&first);
        assert!(
            (cx - 700.0).abs() < 0.01 && (cy - 400.0).abs() < 0.01,
            "{cx} {cy}"
        );
        // Weitere Teile bleiben im Ausschnitt.
        let mut project = first;
        for _ in 0..3 {
            project = add_objects_as_part(&project, &sign, "Schild", view).unwrap();
            let p = project.active();
            assert!(p.x_mm >= 500.0 && p.x_mm + p.width_mm <= 900.0, "{p:?}");
            assert!(p.y_mm >= 300.0 && p.y_mm + p.height_mm <= 500.0, "{p:?}");
        }
        // Ausschnitt über den Bettrand hinaus: das Teil bleibt auf dem Bett.
        let edge = add_objects_as_part(
            &Project::default(),
            &sign,
            "Schild",
            [950.0, 0.0, 200.0, 600.0],
        )
        .unwrap();
        assert!(edge.x_mm + edge.width_mm <= 1000.0 + 0.01, "{}", edge.x_mm);
        // Ohne bekannten Ausschnitt mittig auf dem Bett.
        let unknown = add_objects_as_part(&Project::default(), &sign, "Schild", [0.0; 4]).unwrap();
        let (cx, cy) = centre(&unknown);
        assert!(
            (cx - 500.0).abs() < 0.01 && (cy - 300.0).abs() < 0.01,
            "{cx} {cy}"
        );
    }

    #[test]
    fn update_part_replaces_the_drawing_of_the_part_with_the_same_name() {
        let dir = std::env::temp_dir().join(format!("visicutr-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let drawing = |w: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="10mm" viewBox="0 0 {w} 10"><rect width="{w}" height="10" fill="none" stroke="red"/></svg>"#
            )
        };
        let mut project = Project {
            svg: drawing(20),
            part_name: "schild".into(),
            x_mm: 30.0,
            y_mm: 40.0,
            width_mm: 20.0,
            height_mm: 10.0,
            ..Project::default()
        };
        project
            .add_part(crate::project::Part {
                name: "anderes".into(),
                x_mm: 100.0,
                ..project.active()
            })
            .unwrap();
        let file = dir.join("schild.svg");
        std::fs::write(&file, drawing(30)).unwrap();
        let (updated, notes) = update_part(&project, &file, false).unwrap().unwrap();
        assert!(update_part(&project, &dir.join("neu.svg"), false).is_none());
        std::fs::remove_dir_all(&dir).ok();
        assert!(notes.is_empty());
        assert_eq!(updated.part_count(), 2);
        assert_eq!(
            (updated.active_part, updated.part_name.as_str()),
            (0, "schild")
        );
        assert!(updated.svg.contains(r#"width="30mm""#));
        assert_eq!((updated.x_mm, updated.y_mm), (30.0, 40.0));
        assert!((updated.width_mm - 30.0).abs() < 0.01);
        assert_eq!(updated.part_source_file, Some(file.display().to_string()));
        assert_eq!(updated.parts[0].x_mm, 100.0);
    }

    #[test]
    fn free_rotation_turns_slanted_parts_upright() {
        // A 100 × 10 bar slanted by 30°: only upright does it fit 105 × 15.
        let project = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="120mm" height="80mm" viewBox="0 0 120 80"><rect x="0" y="0" width="100" height="10" transform="translate(10 5) rotate(30)" fill="none" stroke="red" stroke-width="0.1"/></svg>"#.into(),
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 120.0,
            height_mm: 80.0,
            steps: vec![JobStep { objects: vec![0], ..JobStep::new(Operation::Cut) }],
            ..Default::default()
        };
        let mut settings = NestSettings {
            area_mm: [5.0, 5.0, 105.0, 15.0],
            gap_mm: 0.0,
            quantity: 1,
            rotation: NestRotation::Quarter,
        };
        assert!(nest(&project, &settings).is_err());
        settings.rotation = NestRotation::Free;
        let nested = nest(&project, &settings).unwrap();
        assert_eq!((nested.placed, nested.missing), (1, 0));
        let p = &nested.project;
        assert!((p.width_mm - 100.0).abs() < 0.1, "{}", p.width_mm);
        assert!((p.height_mm - 10.0).abs() < 0.1, "{}", p.height_mm);
        assert!(p.svg.contains("rotate(-30)"));
        ltt::prepare(p).unwrap();
    }

    fn remnant(outline: &[[f64; 2]]) -> crate::remnant::Remnant {
        let n = outline.len();
        let double: f64 = (0..n)
            .map(|i| {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        crate::remnant::Remnant {
            outline: outline.to_vec(),
            holes: Vec::new(),
            area_mm2: double.abs() / 2.0,
        }
    }

    const ON_REMNANTS: RemnantSettings = RemnantSettings {
        gap_mm: 1.0,
        rotation: NestRotation::Quarter,
        whole_files: false,
    };

    /// Two plates 90 mm apart, the first with a hole and an engraving.
    fn plates() -> Project {
        Project {
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" width="150mm" height="40mm" viewBox="0 0 150 40"><rect width="60" height="40" fill="none" stroke="#ff0000" stroke-width="0.1"/><rect x="110" width="40" height="40" fill="none" stroke="#ff0000" stroke-width="0.1"/><circle cx="10" cy="10" r="4" fill="none" stroke="#ff0000" stroke-width="0.1"/><rect x="30" y="20" width="20" height="10" fill="#0000ff"/></svg>"##.into(),
            x_mm: 300.0,
            y_mm: 200.0,
            width_mm: 150.0,
            height_mm: 40.0,
            steps: vec![
                JobStep { objects: vec![0, 1, 2], ..JobStep::new(Operation::Cut) },
                JobStep { objects: vec![3], ..JobStep::new(Operation::Engrave) },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn pieces_move_onto_the_remnant_with_what_lies_inside_them() {
        let project = plates();
        let sheet = remnant(&[[20.0, 30.0], [125.0, 30.0], [125.0, 75.0], [20.0, 75.0]]);
        let nested = nest_into(&project, &[sheet], &[], &ON_REMNANTS).unwrap();
        assert_eq!((nested.placed, nested.missing), (2, 0));
        let p = &nested.project;
        // Hole, engraving and plate keep their distances.
        let bounds = |object: usize| {
            let lines = part_lines(p, &[object]);
            let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for [x, y] in lines.into_iter().flatten() {
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
            b
        };
        let cut = &p.steps[0].objects;
        let engraved = &p.steps[1].objects;
        assert_eq!((cut.len(), engraved.len()), (3, 1));
        for object in cut.iter().chain(engraved) {
            let [x0, y0, x1, y1] = bounds(*object);
            assert!(x0 > 19.9 && y0 > 29.9 && x1 < 125.1 && y1 < 75.1);
        }
        let plate = cut
            .iter()
            .map(|o| bounds(*o))
            .find(|b| (b[2] - b[0] - 60.0).abs() < 0.1 || (b[3] - b[1] - 60.0).abs() < 0.1)
            .unwrap();
        let [x0, y0, x1, y1] = bounds(engraved[0]);
        assert!(x0 > plate[0] && y0 > plate[1] && x1 < plate[2] && y1 < plate[3]);
        ltt::prepare(p).unwrap();
        // As a whole the drawing is too long.
        let whole = RemnantSettings {
            whole_files: true,
            ..ON_REMNANTS
        };
        let sheet = remnant(&[[20.0, 30.0], [125.0, 30.0], [125.0, 75.0], [20.0, 75.0]]);
        assert!(matches!(
            nest_into(&project, &[sheet], &[], &whole),
            Err(ComposeError::NothingFits)
        ));
    }

    /// Centre of an object on the bed and the length of its longer side.
    fn centre(p: &Project, object: usize) -> [f64; 2] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for [x, y] in part_lines(p, &[object]).into_iter().flatten() {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
    }

    /// Four plates with a square engraving each, off-centre by (15, 5).
    fn engraved_plates(engravings: &str, steps: Vec<JobStep>) -> Project {
        let plates: String = (0..4)
            .map(|i| {
                format!(
                    r##"<rect id="plate{i}" x="{}" width="60" height="30" fill="none" stroke="#ff0000" stroke-width="0.1"/>"##,
                    i * 70
                )
            })
            .collect();
        Project {
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="270mm" height="30mm" viewBox="0 0 270 30">{plates}{engravings}</svg>"#
            ),
            width_mm: 270.0,
            height_mm: 30.0,
            steps,
            ..Default::default()
        }
    }

    fn engraving(i: usize) -> String {
        format!(
            r##"<rect id="engraving{i}" x="{}" y="17" width="6" height="6" fill="#000000"/>"##,
            i * 70 + 42
        )
    }

    /// Every engraving lies on its plate where it was, turned with it.
    fn check_engravings(p: &Project) {
        let ids: Vec<String> = selection::objects(&p.svg)
            .unwrap()
            .into_iter()
            .map(|o| o.label)
            .collect();
        let find = |name: String| ids.iter().position(|id| id.contains(&name)).unwrap();
        for i in 0..4 {
            let plate = centre(p, find(format!("plate{i}")));
            let engraving = centre(p, find(format!("engraving{i}")));
            let distance = (engraving[0] - plate[0]).hypot(engraving[1] - plate[1]);
            assert!(
                (distance - 15f64.hypot(5.0)).abs() < 0.05,
                "Gravur {i}: {distance} mm von der Plattenmitte"
            );
        }
    }

    #[test]
    fn engravings_stay_on_their_piece_even_if_not_assigned() {
        let cut = JobStep {
            objects: vec![0, 1, 2, 3],
            ..JobStep::new(Operation::Cut)
        };
        let engrave = JobStep {
            objects: vec![4, 5, 6, 7],
            ..JobStep::new(Operation::Engrave)
        };
        let single: String = (0..4).map(engraving).collect();
        let sheet = remnant(&[[20.0, 30.0], [170.0, 60.0], [150.0, 160.0], [0.0, 130.0]]);
        for rotation in [
            NestRotation::None,
            NestRotation::Quarter,
            NestRotation::Free,
        ] {
            let settings = RemnantSettings {
                rotation,
                ..ON_REMNANTS
            };
            for steps in [vec![cut.clone()], vec![cut.clone(), engrave.clone()]] {
                let project = engraved_plates(&single, steps);
                let nested =
                    nest_into(&project, std::slice::from_ref(&sheet), &[], &settings).unwrap();
                // Every plate is a piece of its own, the engraving part of it.
                assert_eq!(nested.placed + nested.missing, 4);
                check_engravings(&nested.project);
            }
        }
        // A frame around the page that is not processed changes nothing.
        let framed = single.clone()
            + r#"<rect id="page" width="270" height="30" fill="none" stroke="black" stroke-width="0.1"/>"#;
        let project = engraved_plates(&framed, vec![cut]);
        let nested = nest_into(&project, &[sheet], &[], &ON_REMNANTS).unwrap();
        assert_eq!(nested.placed + nested.missing, 4);
        check_engravings(&nested.project);
    }

    #[test]
    fn files_go_to_their_own_remnants_or_stay() {
        let plate = |name: &str, x: f32, y: f32| {
            crate::project::Part {
            name: name.into(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40"><rect width="60" height="40" fill="none" stroke="#ff0000" stroke-width="0.1"/></svg>"##.into(),
            x_mm: x,
            y_mm: y,
            width_mm: 60.0,
            height_mm: 40.0,
            steps: vec![JobStep { objects: vec![0], ..JobStep::new(Operation::Cut) }],
            ..Project::default().active()
        }
        };
        let mut project = Project::default();
        // The third lies in the corner of the second remnant already.
        project.set_all_parts(
            vec![
                plate("A", 0.0, 0.0),
                plate("B", 10.0, 10.0),
                plate("C", 200.0, 0.0),
            ],
            1,
        );
        let square = |x: f64| remnant(&[[x, 0.0], [x + 150.0, 0.0], [x + 150.0, 90.0], [x, 90.0]]);
        let sheets = [square(0.0), square(200.0), square(400.0)];
        let on = |p: &Project| -> Vec<usize> {
            p.all_parts()
                .iter()
                .map(|p| (p.x_mm / 200.0) as usize)
                .collect()
        };
        let targets = [Target::Remnant(2), Target::Remnant(1), Target::Stay];
        let nested = nest_into(&project, &sheets, &targets, &ON_REMNANTS).unwrap();
        assert_eq!((nested.placed, nested.missing), (2, 0));
        assert_eq!(on(&nested.project), [2, 1, 1]);
        let all = nested.project.all_parts();
        assert_eq!(all[2], project.all_parts()[2]);
        let (b, c) = (&all[1], &all[2]);
        assert!(
            b.x_mm >= c.x_mm + c.width_mm + 0.9 || b.y_mm >= c.y_mm + c.height_mm + 0.9,
            "{} {}",
            b.x_mm,
            b.y_mm
        );
        // Nothing left to place.
        assert!(matches!(
            nest_into(&project, &sheets, &[Target::Stay; 3], &ON_REMNANTS),
            Err(ComposeError::NoMotif)
        ));
    }

    #[test]
    fn a_group_of_engravings_keeps_its_pieces_together() {
        let cut = JobStep {
            objects: vec![0, 1, 2, 3],
            ..JobStep::new(Operation::Cut)
        };
        // Engravings of plates 1 to 3 in one group.
        let grouped = format!(
            "{}<g>{}{}{}</g>",
            engraving(0),
            engraving(1),
            engraving(2),
            engraving(3)
        );
        let project = engraved_plates(&grouped, vec![cut]);
        let sheet = remnant(&[[0.0, 0.0], [300.0, 0.0], [300.0, 100.0], [0.0, 100.0]]);
        let nested = nest_into(&project, &[sheet], &[], &ON_REMNANTS).unwrap();
        assert_eq!((nested.placed, nested.missing), (2, 0));
        check_engravings(&nested.project);
    }

    #[test]
    fn an_engraved_drawing_is_not_torn_apart() {
        let project = Project {
            steps: Vec::new(),
            operation: Operation::Engrave,
            ..plates()
        };
        let sheet = remnant(&[[10.0, 10.0], [170.0, 10.0], [170.0, 60.0], [10.0, 60.0]]);
        let nested = nest_into(&project, &[sheet], &[], &ON_REMNANTS).unwrap();
        assert_eq!((nested.placed, nested.missing), (1, 0));
        // Only moved: drawing and size are untouched.
        assert_eq!(nested.project.svg, project.svg);
        assert_eq!(nested.project.width_mm, 150.0);
        assert!(nested.project.x_mm < 25.0 && nested.project.y_mm < 25.0);
    }

    #[test]
    fn pieces_without_room_are_put_beside_the_bed() {
        let project = plates();
        let sheet = remnant(&[[20.0, 30.0], [70.0, 30.0], [70.0, 75.0], [20.0, 75.0]]);
        // The outlines were inserted as a part before; they stay in place.
        let with_outlines =
            crate::remnant::add_part(&project, std::slice::from_ref(&sheet)).unwrap();
        let nested = nest_into(&with_outlines, &[sheet], &[], &ON_REMNANTS).unwrap();
        assert_eq!((nested.placed, nested.missing), (1, 1));
        let all = nested.project.all_parts();
        assert_eq!(all[1], with_outlines.all_parts()[1]);
        assert_eq!(selection::objects(&all[0].svg).unwrap().len(), 4);
        assert!(all[0].x_mm + all[0].width_mm > project.bed_width_mm);
        assert!(all[0].x_mm < 71.0);
    }

    #[test]
    fn nesting_fills_the_sheet_and_reports_what_does_not_fit() {
        let project = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect id="a" width="40" height="20" fill="none" stroke="red" stroke-width="0.1"/><g><circle cx="70" cy="25" r="10" fill="none" stroke="red" stroke-width="0.1"/><circle cx="70" cy="25" r="3" fill="none" stroke="red" stroke-width="0.1"/></g></svg>"#.into(),
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 100.0,
            height_mm: 50.0,
            steps: vec![JobStep { objects: vec![0, 1, 2], ..JobStep::new(Operation::Cut) }],
            ..Default::default()
        };
        let settings = NestSettings {
            area_mm: [10.0, 10.0, 120.0, 60.0],
            gap_mm: 2.0,
            quantity: 4,
            rotation: NestRotation::Quarter,
        };
        let nested = nest(&project, &settings).unwrap();
        assert_eq!(nested.placed + nested.missing, 8);
        assert_eq!(nested.placed, 6);
        let p = &nested.project;
        assert!(p.x_mm >= 10.0 - 0.01 && p.y_mm >= 10.0 - 0.01);
        assert!(p.x_mm + p.width_mm <= 130.01 && p.y_mm + p.height_mm <= 70.01);
        let objects = selection::objects(&p.svg).unwrap().len();
        assert_eq!(p.steps[0].objects.len(), objects);
        ltt::prepare(p).unwrap();
        let tight = NestSettings {
            area_mm: [0.0, 0.0, 5.0, 5.0],
            ..settings
        };
        assert!(nest(&project, &tight).is_err());
    }

    #[test]
    fn quarter_turns_and_mirroring_keep_objects_and_swap_sizes() {
        let project = demo();
        let count = selection::objects(&project.svg).unwrap().len();
        let turned = transform(&project, 90.0, false, false).unwrap();
        assert!((turned.width_mm - 60.0).abs() < 1e-3 && (turned.height_mm - 100.0).abs() < 1e-3);
        // Turned about the centre (70, 60).
        assert!((turned.x_mm - 40.0).abs() < 1e-3 && (turned.y_mm - 10.0).abs() < 1e-3);
        assert_eq!(selection::objects(&turned.svg).unwrap().len(), count);
        let mirrored = transform(&project, 0.0, true, false).unwrap();
        assert_eq!((mirrored.width_mm, mirrored.height_mm), (100.0, 60.0));
        assert!(mirrored.svg.contains("scale(-1 1)"));
        let back = transform(&turned, -90.0, false, false).unwrap();
        assert!((back.width_mm - 100.0).abs() < 1e-3);
        ltt::prepare(&back).unwrap();
        let diagonal = transform(&project, 45.0, false, false).unwrap();
        // At most the turned frame; the content decides.
        assert!(diagonal.width_mm as f64 <= 160.0 / 2f64.sqrt() + 1e-2);
        assert!(diagonal.width_mm > 50.0);
        assert_eq!(
            transform(&project, 360.0, false, false).unwrap().svg,
            project.svg
        );
    }

    #[test]
    fn turning_and_mirroring_keep_the_scale_to_the_original() {
        let scale = |p: &Project| {
            let [w, h] = svg::natural_size_mm(&p.svg).unwrap();
            (
                (p.width_mm / w * 100.0).round(),
                (p.height_mm / h * 100.0).round(),
            )
        };
        let mut project = demo();
        assert_eq!(scale(&project), (100.0, 100.0));
        // Uniformly 200 %: still 200 % after turning or mirroring.
        project.width_mm *= 2.0;
        project.height_mm *= 2.0;
        for (deg, flip) in [(90.0, false), (180.0, false), (0.0, true), (30.0, false)] {
            let turned = transform(&project, deg, flip, false).unwrap();
            assert_eq!(scale(&turned), (200.0, 200.0), "{deg}° {flip}");
        }
        // 200 % wide, 100 % high: a quarter turn swaps the axes.
        project.height_mm /= 2.0;
        let turned = transform(&project, 90.0, false, false).unwrap();
        assert_eq!(scale(&turned), (100.0, 200.0));
        let back = transform(&turned, -90.0, false, false).unwrap();
        assert_eq!(scale(&back), (200.0, 100.0));
    }

    #[test]
    fn turning_back_and_forth_keeps_the_size() {
        // A 300 mm square filling its frame: +30° then −30° grew the frame
        // to 560 mm and after a few turns it no longer fitted the bed.
        let project = Project {
            svg: r#"<svg xmlns="http://www.w3.org/2000/svg" width="300mm" height="300mm" viewBox="0 0 300 300"><rect x="1" y="1" width="298" height="298" fill="none" stroke="red" stroke-width="2"/></svg>"#.into(),
            x_mm: 150.0,
            y_mm: 150.0,
            width_mm: 300.0,
            height_mm: 300.0,
            ..Default::default()
        };
        let turned = transform(&project, 30.0, false, false).unwrap();
        let side = 300.0 * (30f64.to_radians().cos() + 30f64.to_radians().sin());
        assert!(
            (turned.width_mm as f64 - side).abs() < 0.1,
            "{}",
            turned.width_mm
        );
        let mut back = transform(&turned, -30.0, false, false).unwrap();
        assert!((back.width_mm - 300.0).abs() < 0.1, "{}", back.width_mm);
        assert!((back.x_mm - 150.0).abs() < 0.5 && (back.y_mm - 150.0).abs() < 0.5);
        for _ in 0..6 {
            back = transform(&back, 30.0, false, false).unwrap();
            back = transform(&back, -30.0, false, false).unwrap();
        }
        // Rounding may add a few hundredths of a millimetre per turn.
        assert!((back.width_mm - 300.0).abs() < 0.5, "{}", back.width_mm);
        assert!(back.x_mm >= 0.0 && back.x_mm + back.width_mm <= back.bed_width_mm);
    }

    #[test]
    fn removing_objects_renumbers_assignments() {
        let mut project = demo();
        let count = selection::objects(&project.svg).unwrap().len();
        assert!(count >= 3);
        project.steps = vec![
            JobStep {
                objects: vec![0],
                ..JobStep::new(Operation::Cut)
            },
            JobStep {
                objects: (1..count).collect(),
                ..JobStep::new(Operation::Engrave)
            },
        ];
        let removed = remove_objects(&project, &[0]).unwrap();
        assert_eq!(selection::objects(&removed.svg).unwrap().len(), count - 1);
        // The cut step lost its only object; the engraving moved down by one.
        assert_eq!(removed.steps.len(), 1);
        assert_eq!(removed.steps[0].objects, (0..count - 1).collect::<Vec<_>>());
        let all: Vec<usize> = (0..count).collect();
        let empty = remove_objects(&project, &all).unwrap();
        assert!(empty.svg.is_empty() && empty.steps.is_empty());
        assert!(remove_objects(&project, &[count]).is_err());
    }

    #[test]
    fn duplicates_go_right_or_below() {
        let project = demo();
        let right = duplicate(&project, 5.0).unwrap();
        assert!((right.width_mm - 205.0).abs() < 1e-3);
        let far = Project {
            x_mm: 850.0,
            ..demo()
        };
        let below = duplicate(&far, 5.0).unwrap();
        assert!((below.height_mm - 125.0).abs() < 1e-3);
    }

    #[test]
    fn nesting_an_array_places_every_copy_compactly() {
        let copies = array(&demo(), 5, 5, 5.0, 5.0).unwrap();
        let settings = NestSettings {
            gap_mm: 1.0,
            ..NestSettings::default()
        };
        let nested = nest(&copies, &settings).unwrap();
        assert_eq!((nested.placed, nested.missing), (25, 0));
        let objects = selection::objects(&copies.svg).unwrap().len();
        assert_eq!(
            selection::objects(&nested.project.svg).unwrap().len(),
            objects
        );
        // Each copy is embedded once, not the whole document per copy.
        assert!(
            nested.project.svg.len() < 2 * copies.svg.len(),
            "{}",
            nested.project.svg.len()
        );
        let p = &nested.project;
        assert!(p.width_mm <= 990.0 + 1e-3 && p.height_mm <= 590.0 + 1e-3);
        ltt::prepare(p).unwrap();
    }

    #[test]
    fn nesting_keeps_one_millimetre_between_parts_by_default() {
        assert_eq!(NestSettings::default().gap_mm, 1.0);
    }

    #[test]
    fn nesting_arranges_the_parts_of_all_loaded_files() {
        let file = |w: u32, h: u32| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="none" stroke="red" stroke-width="0.1"/></svg>"#
            )
        };
        let first = Project {
            svg: file(60, 40),
            part_name: "A".into(),
            x_mm: 0.0,
            y_mm: 0.0,
            width_mm: 60.0,
            height_mm: 40.0,
            ..Default::default()
        };
        // Each further file is a part of its own; the second stays active.
        let (two, _) = add_part(&first, "B", &file(50, 30), Vec::new()).unwrap();
        let (mut three, _) = add_part(&two, "C", &file(30, 30), Vec::new()).unwrap();
        three.select_part(1);
        let area = [10.0, 10.0, 100.0, 80.0];
        let settings = NestSettings {
            area_mm: area,
            gap_mm: 2.0,
            quantity: 1,
            rotation: NestRotation::None,
        };
        let nested = nest(&three, &settings).unwrap();
        assert_eq!((nested.placed, nested.missing), (3, 0));
        let p = &nested.project;
        assert_eq!(p.active_part, 1);
        let all = p.all_parts();
        let names: Vec<&str> = all.iter().map(|q| q.name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C"]);
        let rects: Vec<[f32; 4]> = all
            .iter()
            .map(|q| [q.x_mm, q.y_mm, q.width_mm, q.height_mm])
            .collect();
        for (i, [x, y, w, h]) in rects.iter().enumerate() {
            assert!(*x >= 10.0 - 0.01 && *y >= 10.0 - 0.01, "{rects:?}");
            assert!(x + w <= 110.01 && y + h <= 90.01, "{rects:?}");
            for [ox, oy, ow, oh] in &rects[i + 1..] {
                let apart = x + w <= ox + 0.01
                    || ox + ow <= x + 0.01
                    || y + h <= oy + 0.01
                    || oy + oh <= y + 0.01;
                assert!(apart, "{rects:?}");
            }
            ltt::prepare(&p.part_view(&all[i])).unwrap();
        }
        // Every file nested with two copies keeps its copies in its part.
        let twice = nest(
            &three,
            &NestSettings {
                area_mm: [0.0, 0.0, 300.0, 100.0],
                quantity: 2,
                ..settings
            },
        )
        .unwrap();
        assert_eq!((twice.placed, twice.missing), (6, 0));
        for part in twice.project.all_parts() {
            assert_eq!(selection::objects(&part.svg).unwrap().len(), 2);
        }
    }

    #[test]
    fn nesting_several_files_places_each_file_as_a_whole() {
        // Two small squares in opposite corners of a 60 × 40 mm drawing.
        let file = r#"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40"><rect width="10" height="10" fill="none" stroke="red" stroke-width="0.1"/><rect x="50" y="30" width="10" height="10" fill="none" stroke="red" stroke-width="0.1"/></svg>"#;
        let first = Project {
            svg: file.into(),
            part_name: "A".into(),
            width_mm: 60.0,
            height_mm: 40.0,
            ..Default::default()
        };
        let (two, _) = add_part(&first, "B", file, Vec::new()).unwrap();
        let settings = NestSettings {
            area_mm: [0.0, 0.0, 200.0, 100.0],
            rotation: NestRotation::None,
            ..NestSettings::default()
        };
        let nested = nest(&two, &settings).unwrap();
        assert_eq!((nested.placed, nested.missing), (2, 0));
        for part in nested.project.all_parts() {
            // The squares keep their distance instead of moving together.
            assert!((part.width_mm - 60.0).abs() < 0.2, "{}", part.width_mm);
            assert!((part.height_mm - 40.0).abs() < 0.2, "{}", part.height_mm);
            assert_eq!(selection::objects(&part.svg).unwrap().len(), 2);
        }
        // A single file still nests its objects one by one.
        let single = nest(&first, &settings).unwrap();
        assert_eq!(single.placed, 2);
        assert!(
            single.project.width_mm < 30.0,
            "{}",
            single.project.width_mm
        );
    }

    #[test]
    fn nesting_without_gap_shares_edges_and_cuts_them_once() {
        let settings = NestSettings {
            gap_mm: 0.0,
            quantity: 4,
            ..NestSettings::default()
        };
        // Even if the project itself keeps duplicate lines.
        let separate_lines = Project {
            remove_duplicate_lines: false,
            ..demo()
        };
        let nested = nest(&separate_lines, &settings).unwrap();
        assert!(nested.project.remove_duplicate_lines);
        // The frames are stacked along their cut lines, not their 0.5 mm
        // strokes, so the shared straight edges are removed.
        let job = ltt::prepare(&nested.project).unwrap();
        assert!(
            job.description.contains("doppelte Abschnitte"),
            "{}",
            job.description
        );
        let separate = ltt::prepare(&Project {
            remove_duplicate_lines: false,
            ..nested.project.clone()
        })
        .unwrap();
        assert!(job.estimated_seconds < separate.estimated_seconds);
        let with_gap = nest(
            &separate_lines,
            &NestSettings {
                gap_mm: 1.0,
                ..settings
            },
        )
        .unwrap();
        assert!(!with_gap.project.remove_duplicate_lines);
    }

    #[test]
    fn nesting_lines_up_engravings_to_save_engrave_lines() {
        // Frame cut, circle engraved, triangle marked, as in the example.
        let step = |operation, object: usize| JobStep {
            objects: vec![object],
            ..JobStep::new(operation)
        };
        let project = Project {
            steps: vec![
                step(Operation::Cut, 0),
                step(Operation::Engrave, 1),
                step(Operation::Mark, 2),
            ],
            ..demo()
        };
        let settings = NestSettings {
            gap_mm: 0.0,
            quantity: 12,
            ..NestSettings::default()
        };
        let nested = nest(&project, &settings).unwrap();
        assert_eq!(nested.missing, 0);
        let job = ltt::prepare(&nested.project).unwrap();
        let engrave = job
            .steps
            .iter()
            .find(|s| s.operation == Operation::Engrave)
            .unwrap();
        // All twelve circles (32 mm) side by side: one band of engrave lines
        // instead of a column twelve circles high.
        let lines: usize = engrave
            .description
            .split(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(lines < 2 * 33 * 500 / 25, "{}", engrave.description);
    }

    #[test]
    fn fonts_include_generic_families() {
        let fonts = font_families();
        assert_eq!(fonts[0], "sans-serif");
        assert!(fonts.len() > 3);
        assert!(fonts.iter().all(|f| !f.starts_with('.')), "{fonts:?}");
    }

    #[test]
    fn hidden_macos_fonts_are_not_listed() {
        assert!(!is_listed_font(".SF NS"));
        assert!(!is_listed_font(".AppleSystemUIFont"));
        assert!(is_listed_font("Helvetica Neue"));
    }

    #[test]
    fn fonts_without_letters_are_not_listed() {
        assert!(draws_letters(epaint_default_fonts::UBUNTU_LIGHT, 0));
        assert!(draws_letters(epaint_default_fonts::HACK_REGULAR, 0));
        assert!(!draws_letters(epaint_default_fonts::NOTO_EMOJI_REGULAR, 0));
        assert!(!draws_letters(epaint_default_fonts::EMOJI_ICON, 0));
        assert!(!draws_letters(b"keine Schrift", 0));
    }

    #[test]
    fn font_sample_shows_the_text_in_the_font() {
        let one = font_sample("Hallo", "sans-serif", false, false, 30.0).unwrap();
        assert!(one.pixels().iter().any(|p| p.alpha() > 0));
        assert!(
            one.width() > one.height(),
            "{}x{}",
            one.width(),
            one.height()
        );
        let two = font_sample("Hallo\nWelt", "sans-serif", false, false, 30.0).unwrap();
        assert!(two.height() > one.height() + 20, "{}", two.height());
        // Leerer Text: Beispielzeichen statt nichts.
        assert!(font_sample("  ", "serif", true, true, 30.0).is_some());
    }
}
