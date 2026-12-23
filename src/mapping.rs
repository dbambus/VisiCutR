//! Rule-based assignment of SVG objects to processing steps, following
//! VisiCut's MappingSet/FilterSet/MappingFilter and SVG attribute rules
//! (SVGShape/SVGObject.getAttributeValues).
use crate::project::{JobStep, Operation, Project};
use crate::{i18n::tr, tr};
use resvg::usvg::{self, roxmltree};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum MappingError {
    /// A stroke width filter whose value is no number.
    StrokeWidthNotANumber(String),
    Xml(roxmltree::Error),
    Svg(usvg::Error),
    Selection(crate::selection::SelectionError),
    Io(std::io::Error),
    Json(serde_json::Error),
    /// The templates file cannot be read as templates.
    TemplatesDamaged {
        path: PathBuf,
        error: serde_json::Error,
    },
    TemplateWithoutName,
    TemplateWithoutRule,
    TemplateExists(String),
    TemplateMissing(String),
}

impl fmt::Display for MappingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::StrokeWidthNotANumber(value) => {
                tr!("Linienstärke „{value}“ ist keine Zahl", value = value)
            }
            Self::Xml(error) => error.to_string(),
            Self::Svg(error) => error.to_string(),
            Self::Selection(error) => error.to_string(),
            Self::Io(error) => error.to_string(),
            Self::Json(error) => error.to_string(),
            Self::TemplatesDamaged { path, error } => tr!(
                "Zuordnungsvorlagen {path} sind beschädigt: {error}",
                path = path.display(),
                error = error
            ),
            Self::TemplateWithoutName => tr("Die Vorlage braucht einen Namen").to_string(),
            Self::TemplateWithoutRule => tr("Die Vorlage enthält keine Regel").to_string(),
            Self::TemplateExists(name) => {
                tr!("Es gibt schon eine Vorlage „{name}“", name = name)
            }
            Self::TemplateMissing(name) => tr!("Vorlage „{name}“ fehlt", name = name),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for MappingError {}

impl From<crate::selection::SelectionError> for MappingError {
    fn from(error: crate::selection::SelectionError) -> Self {
        Self::Selection(error)
    }
}

impl From<std::io::Error> for MappingError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<MappingError> for String {
    fn from(error: MappingError) -> Self {
        error.to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Attribute {
    /// Stroke or fill colour (VisiCut "Color").
    Color,
    StrokeColor,
    FillColor,
    StrokeWidth,
    Type,
    Id,
    /// Enclosing groups and Inkscape layers, by label or id.
    Group,
}

impl Attribute {
    pub const ALL: [Attribute; 7] = [
        Self::Color,
        Self::StrokeColor,
        Self::FillColor,
        Self::StrokeWidth,
        Self::Group,
        Self::Type,
        Self::Id,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Color => tr("Farbe"),
            Self::StrokeColor => tr("Linienfarbe"),
            Self::FillColor => tr("Füllfarbe"),
            Self::StrokeWidth => tr("Linienstärke (mm)"),
            Self::Type => tr("Typ"),
            Self::Id => "ID",
            Self::Group => tr("Gruppe/Ebene"),
        }
    }
}

/// One condition. Colours are `#rrggbb` or `none`, stroke widths in mm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    pub attribute: Attribute,
    pub value: String,
    /// Stroke width: match values up to `value` instead of equality.
    #[serde(default)]
    pub compare: bool,
    #[serde(default)]
    pub inverted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ObjectAttributes {
    pub color: Vec<String>,
    pub stroke_color: Vec<String>,
    pub fill_color: Vec<String>,
    pub stroke_width: Vec<String>,
    pub r#type: Vec<String>,
    pub id: Vec<String>,
    pub group: Vec<String>,
}

impl ObjectAttributes {
    pub fn values(&self, attribute: Attribute) -> &[String] {
        match attribute {
            Attribute::Color => &self.color,
            Attribute::StrokeColor => &self.stroke_color,
            Attribute::FillColor => &self.fill_color,
            Attribute::StrokeWidth => &self.stroke_width,
            Attribute::Type => &self.r#type,
            Attribute::Id => &self.id,
            Attribute::Group => &self.group,
        }
    }
}

impl Filter {
    pub fn validate(&self) -> Result<(), MappingError> {
        if self.attribute == Attribute::StrokeWidth
            && !self.value.trim().parse::<f64>().is_ok_and(f64::is_finite)
        {
            return Err(MappingError::StrokeWidthNotANumber(self.value.clone()));
        }
        Ok(())
    }

    /// MappingFilter.matches: numbers compare the first value, other
    /// attributes match if any value is equal; missing values match only
    /// inverted filters.
    pub fn matches(&self, object: &ObjectAttributes) -> bool {
        self.matches_with(object, false)
    }

    /// [`Self::matches`]; with `similar` colours also match colours close to
    /// the wanted one (see [`similar_colors`]).
    pub fn matches_with(&self, object: &ObjectAttributes, similar: bool) -> bool {
        let values = object.values(self.attribute);
        let result = if self.attribute == Attribute::StrokeWidth {
            let (Some(first), Ok(limit)) = (values.first(), self.value.trim().parse::<f64>())
            else {
                return self.inverted;
            };
            let width: f64 = first.parse().unwrap_or(f64::NAN);
            if self.compare {
                width <= limit + 1e-6
            } else {
                (width - limit).abs() < 1e-6
            }
        } else {
            let wanted = normalise(self.attribute, &self.value);
            values.contains(&wanted)
                || (similar
                    && matches!(
                        self.attribute,
                        Attribute::Color | Attribute::StrokeColor | Attribute::FillColor
                    )
                    && values.iter().any(|v| similar_colors(v, &wanted)))
        };
        result != self.inverted
    }

    pub fn describe(&self) -> String {
        let operator = match (self.compare, self.inverted) {
            (true, false) => "≤",
            (true, true) => ">",
            (false, false) => "=",
            (false, true) => "≠",
        };
        format!("{} {operator} {}", self.attribute.title(), self.value)
    }
}

fn normalise(attribute: Attribute, value: &str) -> String {
    match attribute {
        Attribute::Color | Attribute::StrokeColor | Attribute::FillColor => {
            let value = value.trim();
            if value.eq_ignore_ascii_case("none") {
                return "none".into();
            }
            if value.len() == 7 && value.starts_with('#') {
                return value.to_lowercase();
            }
            svgtypes_color(value).unwrap_or_else(|| value.to_lowercase())
        }
        _ => value.trim().to_string(),
    }
}

/// Hue, saturation and value (0…360°, 0…1, 0…1) of `#rrggbb`.
pub(crate) fn hsv(color: &str) -> Option<[f64; 3]> {
    let hex = color.strip_prefix('#').filter(|h| h.len() == 6)?;
    let channel = |i: usize| {
        u8::from_str_radix(&hex[i..i + 2], 16)
            .ok()
            .map(|v| v as f64 / 255.0)
    };
    let (r, g, b) = (channel(0)?, channel(2)?, channel(4)?);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    Some([hue, if max > 0.0 { delta / max } else { 0.0 }, max])
}

/// Colours that count as the same for rules with tolerance: equal hue (within
/// 35°) for clearly coloured values, similar brightness for grey ones. Pure
/// red, green and blue thus also match their usual CMYK conversions such as
/// `#ed1c24`, `#00a651` and `#2e3192`.
pub fn similar_colors(a: &str, b: &str) -> bool {
    let (Some([ha, sa, va]), Some([hb, sb, vb])) = (hsv(a), hsv(b)) else {
        return false;
    };
    let colourful = |s: f64, v: f64| s >= 0.4 && v >= 0.25;
    if colourful(sa, va) && colourful(sb, vb) {
        let d = (ha - hb).abs();
        d.min(360.0 - d) <= 35.0
    } else if sa < 0.2 && sb < 0.2 {
        (va - vb).abs() <= 0.15
    } else {
        false
    }
}

fn hex(color: usvg::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.red, color.green, color.blue)
}

/// Accepts `red`, `#f00`, `rgb(…)` etc. and returns `#rrggbb`.
fn svgtypes_color(value: &str) -> Option<String> {
    // Resolve through usvg by styling a tiny document; keeps the CSS colour
    // grammar identical to the renderer's.
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1" fill="{}"/></svg>"#,
        value.replace(['"', '<', '>'], "")
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let usvg::Node::Path(path) = tree.root().children().first()? else {
        return None;
    };
    match path.fill()?.paint() {
        usvg::Paint::Color(c) => Some(hex(*c)),
        _ => None,
    }
}

/// Selectable objects (see selection.rs) with their mapping attributes.
pub fn attributes(svg: &str) -> Result<Vec<ObjectAttributes>, MappingError> {
    if svg.is_empty() {
        return Ok(Vec::new());
    }
    let doc = roxmltree::Document::parse(svg).map_err(MappingError::Xml)?;
    let nodes = crate::selection::selectable_nodes(&doc);
    let mut result: Vec<ObjectAttributes> = nodes
        .iter()
        .map(|node| {
            let mut a = ObjectAttributes::default();
            a.id.extend(node.attribute("id").map(str::to_string));
            a.r#type.push(type_name(node.tag_name().name()).into());
            a.r#type.push("Shape".into());
            for group in node.ancestors().skip(1).filter(|n| n.has_tag_name("g")) {
                let label = group
                    .attribute(("http://www.inkscape.org/namespaces/inkscape", "label"))
                    .or_else(|| group.attribute("id"));
                a.group.extend(label.map(str::to_string));
            }
            a
        })
        .collect();
    // Tag every object so usvg's resolved paints can be attributed to it.
    let mut tagged = svg.to_string();
    for (index, node) in nodes.iter().enumerate().rev() {
        let start = node.range().start;
        let name_end = svg[start + 1..]
            .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .map_or(start + 1, |i| start + 1 + i);
        if node.attribute("id").is_none() {
            tagged.insert_str(name_end, &format!(" id=\"__visicut_object_{index}\""));
        }
    }
    let ids: Vec<String> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            n.attribute("id")
                .map_or(format!("__visicut_object_{i}"), str::to_string)
        })
        .collect();
    let tree = usvg::Tree::from_str(&tagged, &crate::svg::options()).map_err(MappingError::Svg)?;
    let mut widths: Vec<BTreeSet<String>> = vec![BTreeSet::new(); nodes.len()];
    collect(tree.root(), None, &ids, &mut result, &mut widths);
    for (object, widths) in result.iter_mut().zip(widths) {
        object.stroke_width = widths.into_iter().collect();
        for list in [
            &mut object.color,
            &mut object.stroke_color,
            &mut object.fill_color,
        ] {
            let mut seen = BTreeSet::new();
            list.retain(|v| seen.insert(v.clone()));
        }
    }
    Ok(result)
}

fn type_name(tag: &str) -> &'static str {
    match tag {
        "path" => "Path",
        "rect" => "Rect",
        "circle" => "Circle",
        "ellipse" => "Ellipse",
        "line" => "Line",
        "polyline" => "Polyline",
        "polygon" => "Polygon",
        "text" => "Text",
        "image" => "Image",
        "use" => "Use",
        _ => "Shape",
    }
}

fn paint(paint: Option<&usvg::Paint>) -> Option<String> {
    match paint? {
        usvg::Paint::Color(c) => Some(hex(*c)),
        // Gradients and patterns have no single colour.
        _ => Some("pattern".into()),
    }
}

fn collect(
    group: &usvg::Group,
    current: Option<usize>,
    ids: &[String],
    result: &mut [ObjectAttributes],
    widths: &mut [BTreeSet<String>],
) {
    let owner = |id: &str, current: Option<usize>| ids.iter().position(|i| i == id).or(current);
    for node in group.children() {
        let object = owner(node.id(), current);
        match node {
            usvg::Node::Group(g) => collect(g, object, ids, result, widths),
            usvg::Node::Text(t) => collect(t.flattened(), object, ids, result, widths),
            usvg::Node::Path(path) => {
                let Some(index) = object else { continue };
                let a = &mut result[index];
                let stroke = path.stroke().and_then(|s| paint(Some(s.paint())));
                let fill = path.fill().and_then(|f| paint(Some(f.paint())));
                a.stroke_color.push(stroke.clone().unwrap_or("none".into()));
                a.fill_color.push(fill.clone().unwrap_or("none".into()));
                a.color.push(stroke.unwrap_or("none".into()));
                a.color.push(fill.unwrap_or("none".into()));
                if let Some(s) = path.stroke() {
                    let t = path.abs_transform();
                    let scale = ((t.sx * t.sy - t.kx * t.ky).abs() as f64).sqrt();
                    let mm = s.width().get() as f64 * scale * 25.4 / 96.0;
                    widths[index].insert(format!("{:.3}", mm));
                }
            }
            usvg::Node::Image(_) => {}
        }
    }
}

/// Indices of objects processed by every step. Manual steps list objects,
/// rule steps match filters (an empty filter list matches everything), and
/// rest steps take objects matched by no rule, ignore rule or manual step.
pub fn resolve(project: &Project) -> Result<Vec<Vec<usize>>, MappingError> {
    resolve_steps(
        &project.svg,
        &project.steps,
        &project.ignore_filters,
        project.similar_colors,
    )
}

/// [`resolve`] for the drawing and assignment of any part.
pub(crate) fn resolve_steps(
    svg: &str,
    steps: &[JobStep],
    ignore_filters: &[Vec<Filter>],
    similar_colors: bool,
) -> Result<Vec<Vec<usize>>, MappingError> {
    for filter in steps
        .iter()
        .flat_map(|s| s.filters.iter().chain(&s.alternatives).flatten())
        .chain(ignore_filters.iter().flatten())
    {
        filter.validate()?;
    }
    let rules = steps.iter().any(|s| s.filters.is_some() || s.rest) || !ignore_filters.is_empty();
    let objects = if rules { attributes(svg)? } else { Vec::new() };
    let count = if rules {
        objects.len()
    } else {
        crate::selection::objects(svg)?.len()
    };
    let matching = |filters: &[Filter]| -> Vec<usize> {
        (0..count)
            .filter(|i| {
                filters
                    .iter()
                    .all(|f| f.matches_with(&objects[*i], similar_colors))
            })
            .collect()
    };
    let mut claimed = vec![false; count];
    let mut selections: Vec<Option<Vec<usize>>> = steps
        .iter()
        .map(|step: &JobStep| {
            let selected = match &step.filters {
                _ if step.rest => return None,
                Some(filters) if step.alternatives.is_empty() => matching(filters),
                Some(filters) => {
                    let mut all = matching(filters);
                    all.extend(step.alternatives.iter().flat_map(|f| matching(f)));
                    all.sort_unstable();
                    all.dedup();
                    all
                }
                None => step.objects.clone(),
            };
            for i in &selected {
                if let Some(c) = claimed.get_mut(*i) {
                    *c = true;
                }
            }
            Some(selected)
        })
        .collect();
    for filters in ignore_filters {
        for i in matching(filters) {
            claimed[i] = true;
        }
    }
    let rest: Vec<usize> = (0..count).filter(|i| !claimed[*i]).collect();
    Ok(selections
        .iter_mut()
        .map(|s| s.take().unwrap_or_else(|| rest.clone()))
        .collect())
}

/// Objects of the active part that no rule selects and no ignore rule
/// excludes: they are not lasered. Empty when nothing is assigned by rules
/// (objects left out by hand are left out on purpose).
pub fn unmatched(project: &Project) -> Vec<usize> {
    if project.steps.iter().any(|s| s.rest) || project.steps.iter().all(|s| s.filters.is_none()) {
        return Vec::new();
    }
    // A step for the rest would get exactly these.
    let mut steps = project.steps.clone();
    steps.push(JobStep {
        rest: true,
        ..JobStep::new(Operation::Cut)
    });
    resolve_steps(
        &project.svg,
        &steps,
        &project.ignore_filters,
        project.similar_colors,
    )
    .ok()
    .and_then(|mut selections| selections.pop())
    .unwrap_or_default()
}

/// Hint for `count` (at least one) [`unmatched`] objects.
pub fn unmatched_hint(count: usize) -> String {
    if count == 1 {
        tr("1 Objekt passt zu keiner Regel und wird nicht gelasert.").into()
    } else {
        tr!(
            "{count} Objekte passen zu keiner Regel und werden nicht gelasert.",
            count = count
        )
    }
}

/// Values of one attribute with the number of objects having them.
pub type ValueCounts = Vec<(String, usize)>;

/// Distinct values per attribute in the document, for the mapping table.
pub fn values(svg: &str) -> Result<Vec<(Attribute, ValueCounts)>, MappingError> {
    let objects = attributes(svg)?;
    Ok(Attribute::ALL
        .iter()
        .map(|attribute| {
            let mut counts = std::collections::BTreeMap::<String, usize>::new();
            for object in &objects {
                for value in object.values(*attribute).iter().collect::<BTreeSet<_>>() {
                    *counts.entry(value.clone()).or_default() += 1;
                }
            }
            (*attribute, counts.into_iter().collect())
        })
        .collect())
}

/// One step of a mapping template: operation and conditions, without laser
/// parameters (they come from the material profile).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub operation: Operation,
    /// `None` together with `rest`: the objects no other rule takes.
    #[serde(default)]
    pub filters: Option<Vec<Filter>>,
    /// See [`JobStep::alternatives`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Vec<Filter>>,
    #[serde(default)]
    pub rest: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub outline: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl Rule {
    fn new(operation: Operation, filters: Option<Vec<Filter>>, rest: bool) -> Self {
        Self {
            operation,
            filters,
            alternatives: Vec::new(),
            rest,
            outline: false,
        }
    }
}

/// A mapping template (VisiCut "mappings/*.xml"): rule steps and ignore rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Predefined {
    pub name: String,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub ignore: Vec<Vec<Filter>>,
}

impl Predefined {
    /// The rule steps and ignore rules of a project; steps with a fixed object
    /// list are left out.
    pub fn from_project(name: &str, project: &Project) -> Self {
        Self {
            name: name.trim().into(),
            rules: project
                .steps
                .iter()
                .filter(|s| s.filters.is_some() || s.rest)
                .map(|s| Rule {
                    outline: s.outline,
                    alternatives: s.alternatives.clone(),
                    ..Rule::new(s.operation, s.filters.clone(), s.rest)
                })
                .collect(),
            ignore: project.ignore_filters.clone(),
        }
    }
}

fn color(value: &str) -> Vec<Filter> {
    vec![Filter {
        attribute: Attribute::Color,
        value: value.into(),
        compare: false,
        inverted: false,
    }]
}

/// Templates for rule mappings. "Everything one operation" is not offered:
/// the assignment "Gesamt" does exactly that.
pub fn predefined() -> Vec<Predefined> {
    let rule = Rule::new;
    vec![
        // The default for new projects. Pictures are always engraved.
        Predefined {
            name: tr("Farben: Schwarz und Bilder gravieren, Rot schneiden, Grün markieren, Blau ignorieren").into(),
            rules: vec![
                Rule {
                    alternatives: vec![vec![Filter {
                        attribute: Attribute::Type,
                        value: "Image".into(),
                        compare: false,
                        inverted: false,
                    }]],
                    ..rule(Operation::Engrave, Some(color("#000000")), false)
                },
                rule(Operation::Mark, Some(color("#00ff00")), false),
                rule(Operation::Cut, Some(color("#ff0000")), false),
            ],
            ignore: vec![color("#0000ff")],
        },
        // fau-fablab/visicut-settings/mappings
        Predefined {
            name: tr("FAU: rot schneiden, grün markieren, blau ignorieren, Rest gravieren").into(),
            rules: vec![
                rule(Operation::Mark, Some(color("#00ff00")), false),
                rule(Operation::Cut, Some(color("#ff0000")), false),
                rule(Operation::Engrave, None, true),
            ],
            ignore: vec![color("#0000ff")],
        },
        Predefined {
            name: tr("FAU: grün markieren, rot und blau ignorieren, Rest gravieren").into(),
            rules: vec![
                rule(Operation::Mark, Some(color("#00ff00")), false),
                rule(Operation::Engrave, None, true),
            ],
            ignore: vec![color("#0000ff"), color("#ff0000")],
        },
        Predefined {
            name: tr("Rot schneiden, Rest gravieren").into(),
            rules: vec![
                rule(Operation::Cut, Some(color("#ff0000")), false),
                rule(Operation::Engrave, None, true),
            ],
            ignore: vec![],
        },
        // Last, as a chosen default is stored by position.
        Predefined {
            name: tr("Farben: Rot schneiden, Blau gravieren, Grün markieren").into(),
            rules: vec![
                rule(Operation::Engrave, Some(color("#0000ff")), false),
                rule(Operation::Mark, Some(color("#00ff00")), false),
                rule(Operation::Cut, Some(color("#ff0000")), false),
            ],
            ignore: vec![],
        },
    ]
}

/// A template in the list of built-in and own templates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateRef {
    /// Position in [`predefined`]; built-in names change with the language.
    Builtin(usize),
    Own(String),
}

/// File with the user's own templates in the settings folder.
const TEMPLATES_FILE: &str = "mapping-templates.json";

/// The user's own mapping templates and the template new projects start with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Templates {
    pub own: Vec<Predefined>,
    /// `None`: the first built-in template.
    pub default: Option<TemplateRef>,
}

impl Templates {
    /// Own templates in `dir`; none if the file is missing.
    pub fn load(dir: &Path) -> Result<Self, MappingError> {
        let path = dir.join(TEMPLATES_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let source = std::fs::read_to_string(&path)?;
        serde_json::from_str(&source)
            .map_err(|error| MappingError::TemplatesDamaged { path, error })
    }

    pub fn save(&self, dir: &Path) -> Result<(), MappingError> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(MappingError::Json)?;
        Ok(crate::atomic::write(
            &dir.join(TEMPLATES_FILE),
            json.as_bytes(),
            false,
        )?)
    }

    /// Built-in templates followed by the own ones.
    pub fn all(&self) -> Vec<(TemplateRef, Predefined)> {
        predefined()
            .into_iter()
            .enumerate()
            .map(|(i, p)| (TemplateRef::Builtin(i), p))
            .chain(
                self.own
                    .iter()
                    .map(|p| (TemplateRef::Own(p.name.clone()), p.clone())),
            )
            .collect()
    }

    pub fn get(&self, reference: &TemplateRef) -> Option<Predefined> {
        match reference {
            TemplateRef::Builtin(i) => predefined().into_iter().nth(*i),
            TemplateRef::Own(name) => self.own.iter().find(|p| p.name == *name).cloned(),
        }
    }

    /// The template for new projects; the first built-in one if the chosen
    /// one no longer exists.
    pub fn default_template(&self) -> Predefined {
        self.default
            .as_ref()
            .and_then(|r| self.get(r))
            .unwrap_or_else(|| predefined().swap_remove(0))
    }

    pub fn is_default(&self, reference: &TemplateRef) -> bool {
        match &self.default {
            Some(default) => default == reference,
            None => *reference == TemplateRef::Builtin(0),
        }
    }

    fn check_name(&self, name: &str) -> Result<(), MappingError> {
        if name.trim().is_empty() {
            return Err(MappingError::TemplateWithoutName);
        }
        Ok(())
    }

    /// `base`, or `base (2)`, `base (3)` … if an own template has that name.
    pub fn free_name(&self, base: &str) -> String {
        let base = base.trim();
        let taken = |name: &str| self.own.iter().any(|p| p.name == name);
        (1..)
            .map(|n| match n {
                1 => base.to_string(),
                n => format!("{base} ({n})"),
            })
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    /// Adds a template or replaces the own one with the same name.
    pub fn store(&mut self, template: Predefined) -> Result<(), MappingError> {
        self.check_name(&template.name)?;
        if template.rules.is_empty() {
            return Err(MappingError::TemplateWithoutRule);
        }
        match self.own.iter_mut().find(|p| p.name == template.name) {
            Some(existing) => *existing = template,
            None => self.own.push(template),
        }
        Ok(())
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), MappingError> {
        let new = new.trim();
        self.check_name(new)?;
        if new == old {
            return Ok(());
        }
        if self.own.iter().any(|p| p.name == new) {
            return Err(MappingError::TemplateExists(new.into()));
        }
        let template = self
            .own
            .iter_mut()
            .find(|p| p.name == old)
            .ok_or_else(|| MappingError::TemplateMissing(old.into()))?;
        template.name = new.into();
        if self.default == Some(TemplateRef::Own(old.into())) {
            self.default = Some(TemplateRef::Own(new.into()));
        }
        Ok(())
    }

    /// Removes an own template; new projects then start with the first
    /// built-in one if it was the default.
    pub fn remove(&mut self, name: &str) {
        self.own.retain(|p| p.name != name);
        if self.default == Some(TemplateRef::Own(name.into())) {
            self.default = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="100mm" height="50mm" viewBox="0 0 100 50">
        <g inkscape:label="Schnitt" id="layer1"><rect x="1" y="1" width="98" height="48" fill="none" stroke="red" stroke-width="0.2"/></g>
        <circle id="dot" cx="20" cy="20" r="5" style="fill:#000"/>
        <g style="stroke:#00ff00"><path d="M30 10 L60 10" fill="none" stroke-width="0.5"/></g>
        <path d="M30 30 L60 30" stroke="blue" fill="none" transform="scale(2)"/>
    </svg>"##;

    #[test]
    fn extracts_resolved_colours_widths_types_ids_and_layers() {
        let objects = attributes(SVG).unwrap();
        assert_eq!(objects.len(), 4);
        assert_eq!(objects[0].stroke_color, ["#ff0000"]);
        assert_eq!(objects[0].fill_color, ["none"]);
        assert_eq!(objects[0].group, ["Schnitt"]);
        assert_eq!(objects[0].r#type, ["Rect", "Shape"]);
        assert_eq!(objects[0].stroke_width, ["0.200"]);
        assert_eq!(objects[1].id, ["dot"]);
        assert_eq!(objects[1].color, ["none", "#000000"]);
        assert_eq!(objects[2].stroke_color, ["#00ff00"]);
        assert_eq!(objects[3].stroke_width, ["2.000"]);
        assert!(objects[0].id.is_empty());
    }

    #[test]
    fn filters_follow_visicut_semantics() {
        let objects = attributes(SVG).unwrap();
        let red = Filter {
            attribute: Attribute::Color,
            value: "red".into(),
            compare: false,
            inverted: false,
        };
        assert!(red.matches(&objects[0]) && !red.matches(&objects[1]));
        let thin = Filter {
            attribute: Attribute::StrokeWidth,
            value: "0.5".into(),
            compare: true,
            inverted: false,
        };
        assert!(
            thin.matches(&objects[0]) && thin.matches(&objects[2]) && !thin.matches(&objects[3])
        );
        // Objects without a stroke have no width: they only match inverted filters.
        assert!(!thin.matches(&objects[1]));
        assert!(
            Filter {
                inverted: true,
                ..thin.clone()
            }
            .matches(&objects[1])
        );
        let layer = Filter {
            attribute: Attribute::Group,
            value: "Schnitt".into(),
            compare: false,
            inverted: false,
        };
        assert!(layer.matches(&objects[0]) && !layer.matches(&objects[2]));
        assert!(
            Filter {
                attribute: Attribute::StrokeWidth,
                value: "x".into(),
                compare: false,
                inverted: false
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn resolve_assigns_rules_rest_ignore_and_overlaps() {
        let mut project = Project {
            svg: SVG.into(),
            ..Default::default()
        };
        let fau = predefined()
            .into_iter()
            .find(|p| p.name.starts_with("FAU: rot"))
            .unwrap();
        let fau = &fau;
        for rule in &fau.rules {
            project.steps.push(JobStep {
                filters: rule.filters.clone(),
                rest: rule.rest,
                ..JobStep::new(rule.operation)
            });
        }
        project.ignore_filters = fau.ignore.clone();
        let selections = resolve(&project).unwrap();
        assert_eq!(selections, [vec![2], vec![0], vec![1]]);
        // A second rule may select the same object again (e.g. engrave and cut).
        project.steps.push(JobStep {
            filters: Some(vec![]),
            ..JobStep::new(Operation::Engrave3d)
        });
        assert_eq!(resolve(&project).unwrap()[3], [0, 1, 2, 3]);
        assert!(values(SVG).unwrap().iter().any(
            |(a, v)| *a == Attribute::Color && v.iter().any(|(c, n)| c == "#ff0000" && *n == 1)
        ));
    }

    #[test]
    fn similar_colors_catch_cmyk_conversions_but_keep_colours_apart() {
        for (pure, converted) in [
            ("#ff0000", "#ed1c24"),
            ("#ff0000", "#e30613"),
            ("#00ff00", "#00a651"),
            ("#00ff00", "#009640"),
            ("#0000ff", "#2e3192"),
            ("#0000ff", "#312783"),
            ("#000000", "#231f20"),
        ] {
            assert!(similar_colors(pure, converted), "{pure} {converted}");
        }
        for (a, b) in [
            ("#ff0000", "#00ff00"),
            ("#ff0000", "#0000ff"),
            ("#00ff00", "#0000ff"),
            ("#ff0000", "#ffff00"),
            ("#ff0000", "#000000"),
            ("#ff0000", "#ffcccc"),
            ("#000000", "#ffffff"),
            ("#ff0000", "none"),
        ] {
            assert!(!similar_colors(a, b), "{a} {b}");
        }
        // Mit Toleranz greift die Farbvorlage auch nach CMYK-Umwandlung.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
            <path d="M0 0H10" stroke="#ed1c24" fill="none"/>
            <path d="M0 10H10" stroke="#00a651" fill="none"/>
            <path d="M0 20H10" stroke="#231f20" fill="none"/></svg>"##;
        let mut project = Project {
            svg: svg.into(),
            ..Default::default()
        };
        for rule in &predefined()[0].rules {
            project.steps.push(JobStep {
                filters: rule.filters.clone(),
                rest: rule.rest,
                ..JobStep::new(rule.operation)
            });
        }
        let by_operation = |project: &Project| -> Vec<(Operation, Vec<usize>)> {
            project
                .steps
                .iter()
                .map(|s| s.operation)
                .zip(resolve(project).unwrap())
                .collect()
        };
        assert!(project.similar_colors);
        let tolerant = by_operation(&project);
        assert!(
            tolerant.contains(&(Operation::Cut, vec![0])),
            "{tolerant:?}"
        );
        assert!(
            tolerant.contains(&(Operation::Mark, vec![1])),
            "{tolerant:?}"
        );
        assert!(
            tolerant.contains(&(Operation::Engrave, vec![2])),
            "{tolerant:?}"
        );
        project.similar_colors = false;
        assert!(
            by_operation(&project)
                .iter()
                .all(|(_, objects)| objects.is_empty())
        );
    }

    #[test]
    fn own_templates_save_load_rename_remove_and_default() {
        let dir = std::env::temp_dir().join(format!("visicut-templates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut templates = Templates::load(&dir).unwrap();
        assert_eq!(templates, Templates::default());
        assert_eq!(templates.default_template(), predefined()[0]);

        // Only rule steps and ignore rules go into the template.
        let mut project = Project::default();
        project.steps.push(JobStep {
            filters: Some(color("#ff0000")),
            outline: true,
            power_percent: 77.0,
            ..JobStep::new(Operation::Cut)
        });
        project.steps.push(JobStep {
            objects: vec![1],
            ..JobStep::new(Operation::Mark)
        });
        project.steps.push(JobStep {
            rest: true,
            ..JobStep::new(Operation::Engrave)
        });
        project.ignore_filters = vec![color("#0000ff")];
        let own = Predefined::from_project(" Werkstatt ", &project);
        assert_eq!(own.name, "Werkstatt");
        assert_eq!(
            own.rules,
            [
                Rule {
                    outline: true,
                    ..Rule::new(Operation::Cut, Some(color("#ff0000")), false)
                },
                Rule::new(Operation::Engrave, None, true),
            ]
        );
        assert_eq!(own.ignore, [color("#0000ff")]);
        templates.store(own.clone()).unwrap();
        assert!(
            templates
                .store(Predefined::from_project("  ", &project))
                .is_err()
        );
        assert!(
            templates
                .store(Predefined::from_project("Leer", &Project::default()))
                .is_err()
        );
        // Same name replaces.
        let mut changed = own.clone();
        changed.ignore.clear();
        templates.store(changed.clone()).unwrap();
        assert_eq!(templates.own, [changed.clone()]);
        assert_eq!(templates.free_name("Werkstatt"), "Werkstatt (2)");
        assert_eq!(templates.free_name("Neu"), "Neu");

        let reference = TemplateRef::Own("Werkstatt".into());
        assert!(templates.is_default(&TemplateRef::Builtin(0)));
        templates.default = Some(reference.clone());
        assert!(templates.is_default(&reference));
        assert_eq!(templates.default_template(), changed);
        let all = templates.all();
        assert_eq!(all.len(), predefined().len() + 1);
        assert_eq!(all.last().unwrap().0, reference);

        templates.save(&dir).unwrap();
        let loaded = Templates::load(&dir).unwrap();
        assert_eq!(loaded, templates);

        templates
            .store(Predefined {
                name: "Andere".into(),
                ..changed.clone()
            })
            .unwrap();
        assert!(templates.rename("Werkstatt", "Andere").is_err());
        assert!(templates.rename("Werkstatt", " ").is_err());
        templates.rename("Werkstatt", " Halle ").unwrap();
        assert_eq!(templates.default, Some(TemplateRef::Own("Halle".into())));
        assert_eq!(templates.default_template().name, "Halle");
        templates.remove("Halle");
        assert_eq!(templates.default, None);
        assert_eq!(templates.default_template(), predefined()[0]);
        // A default that is gone falls back to the first built-in template.
        templates.default = Some(TemplateRef::Builtin(99));
        assert_eq!(templates.default_template(), predefined()[0]);
        templates.default = Some(TemplateRef::Builtin(1));
        assert_eq!(templates.default_template(), predefined()[1]);

        std::fs::write(dir.join(TEMPLATES_FILE), "{").unwrap();
        assert!(Templates::load(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
