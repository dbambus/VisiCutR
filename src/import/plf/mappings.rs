//! Zuordnungen einer PLF-Datei (`mappings.xml`) als Bearbeitungsschritte.
//!
//! Die Datei ist die XStream-Serialisierung einer VisiCut-`MappingSet`: eine
//! Liste von `mapping`-Einträgen mit Filtersatz (Element `a`, fehlt bei `null`)
//! und Profil (Element `b`, fehlt bei `null`). Abbildung nach VisiCut:
//!
//! - Filtersatz und Profil gesetzt: ein Schritt. Die Filter werden wie
//!   `FilterSet.getMatchingObjects` ausgewertet (UND-Verknüpfung; eine leere
//!   Liste trifft alles). Stimmt die Auswahl im zusammengesetzten Motiv mit der
//!   Auswahl des Teils überein, bleibt der Schritt eine Regel. Sonst wird die
//!   Auswahl als feste Objektliste übernommen, damit ein Teil keine Objekte
//!   eines anderen Teils erhält.
//! - Kein Filtersatz (`null`): Rest. Der Rest eines Teils sind seine Objekte,
//!   die kein Filtersatz erfasst, auch nicht ein Ignorier-Eintrag
//!   (`PlfPart.getUnmatchedObjects`). Er wird als feste Objektliste übernommen.
//! - Kein Profil (`null`): ignorieren. Der Eintrag erzeugt keinen Schritt,
//!   schließt seine Objekte aber aus dem Rest aus.
//! - Profile: `vectorProfile` mit `isCut` ergibt Schneiden, ohne `isCut`
//!   Markieren (Java zeichnet nur mit anderer Farbe, die Verfahren sind
//!   gleich). `rasterProfile` ergibt Gravur, `raster3dProfile` 3D-Gravur.
//!
//! Laser-Einstellungen (Leistung, Geschwindigkeit, Durchgänge, Fokus) stehen
//! nicht in der PLF-Datei. VisiCut speichert sie lokal pro Gerät, Material,
//! Stärke und Profilname (`LaserPropertyManager`, Ablage
//! `laserprofiles/<Gerät>/<Material>/<Stärke>mm/<Profil>.xml`). Die Schritte
//! erhalten deshalb die Standardwerte von `JobStep::new`. Eine Umrechnung der
//! Java-Geschwindigkeit in Prozent ist ohne Quelldaten nicht möglich und
//! unterbleibt. Der Hinweis nennt die Standardwerte.
//!
//! Abweichungen von Java, die als Warnung gemeldet werden: Sortierung außer `INNER_FIRST` (die Schnittreihenfolge gilt
//! für das ganze Projekt), Vektor-Auflösung außer 500 DPI, Gravurauflösungen,
//! die der iLaser 4000 nicht kennt,
//! unbekannte Rasterverfahren und unbekannte Filter. Ein Filter, der nicht
//! übersetzt werden kann, verwirft nur seinen Eintrag. Ein Eintrag mit
//! unbekanntem Filter im Rest macht den Rest ungültig, damit kein Objekt
//! stillschweigend geschnitten wird.

use crate::import::ImportError;
use crate::mapping::{Attribute, Filter, ObjectAttributes, Predefined, Rule};
use crate::project::{JobStep, Operation};
use crate::raster::{Dithering, RASTER_DPIS, RasterSettings};
use crate::{i18n::tr, tr};
use roxmltree::Node;

/// Höchstzahl der Bearbeitungsschritte in einem Projekt (`Project::validate`).
const MAX_STEPS: usize = 64;
/// Auflösung, mit der VisiCutR rastert (`ltt::RASTER_DPI`) und der Java-Standard.
const SUPPORTED_DPI: f64 = 500.0;

/// Ein Wert eines Filters, so wie VisiCut ihn speichert.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `java.awt.Color` mit Alpha 255.
    Color([u8; 3]),
    /// Zahl (z. B. Linienstärke in mm).
    Number(f64),
    /// Zeichenkette (z. B. `none`, Gruppenname, ID).
    Text(String),
    /// Typ, den VisiCutR nicht kennt, mit seiner Bezeichnung.
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct JavaFilter {
    pub attribute: String,
    pub value: Value,
    pub inverted: bool,
    pub compare: bool,
}

/// Profil eines Eintrags mit den Feldern, die die PLF speichert.
#[derive(Clone, Debug, PartialEq)]
pub enum Profile {
    Vector {
        is_cut: bool,
        use_outline: bool,
        order: String,
        dpi: f64,
    },
    Raster {
        dpi: f64,
        invert: bool,
        color_shift: i32,
        /// Einfacher Klassenname des Rasterverfahrens, z. B. `FloydSteinberg`.
        dithering: Option<String>,
    },
    Raster3d {
        dpi: f64,
        invert: bool,
        color_shift: i32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// `None`: Rest (`null`). `Some(leer)`: alle Objekte.
    pub filters: Option<Vec<JavaFilter>>,
    /// `None`: ignorieren.
    pub profile: Option<Profile>,
}

/// Ein Teil der PLF-Datei, wie er im zusammengesetzten Motiv liegt.
pub struct Placed {
    pub name: String,
    /// Attribute der Objekte im SVG des Teils (`None`: nicht lesbar).
    pub objects: Option<Vec<ObjectAttributes>>,
    /// Das Teil ist SVG oder PSVG. Nur dafür kennt VisiCutR die Attribute
    /// so wie VisiCut.
    pub svg: bool,
    /// Inhalt von `mappings.xml` (`None`: die Datei fehlt).
    pub mapping: Option<Result<Vec<Entry>, ImportError>>,
}

#[derive(Debug, Default)]
pub struct Translation {
    pub steps: Vec<JobStep>,
    /// Deutsche Hinweise für den Import.
    pub warnings: Vec<String>,
}

/// Liest `mappings.xml`.
pub fn parse(bytes: &[u8]) -> Result<Vec<Entry>, ImportError> {
    parse_named(bytes).map(|(_, entries)| entries)
}

/// Liest einen Zuordnungssatz mit seinem Namen (`name`, fehlt in PLF-Dateien).
fn parse_named(bytes: &[u8]) -> Result<(Option<String>, Vec<Entry>), ImportError> {
    let source = String::from_utf8_lossy(bytes);
    crate::svg::check_nesting(&source)?;
    let document = roxmltree::Document::parse(&source).map_err(ImportError::Xml)?;
    let root = document.root_element();
    let name = text(child(root, "name"));
    parse_set(root).map(|entries| (name, entries))
}

fn parse_set(root: Node) -> Result<Vec<Entry>, ImportError> {
    if !root.tag_name().name().ends_with("MappingSet") {
        return Err(ImportError::NoMappingSet);
    }
    let list = child(root, "linked-list").ok_or(ImportError::MappingListMissing)?;
    list.children()
        .filter(|n| n.is_element() && n.has_tag_name("mapping"))
        .map(parse_entry)
        .collect()
}

fn parse_entry(node: Node) -> Result<Entry, ImportError> {
    let filters = match child(node, "a") {
        Some(set) => {
            let list = child(set, "linked-list").ok_or(ImportError::FilterSetWithoutList)?;
            Some(
                list.children()
                    .filter(|n| n.is_element() && n.has_tag_name("filter"))
                    .map(parse_filter)
                    .collect::<Result<Vec<_>, _>>()?,
            )
        }
        None => None,
    };
    let profile = child(node, "b").map(parse_profile).transpose()?;
    Ok(Entry { filters, profile })
}

fn parse_filter(node: Node) -> Result<JavaFilter, ImportError> {
    let attribute = text(child(node, "attribute")).ok_or(ImportError::FilterWithoutAttribute)?;
    let value = child(node, "value").ok_or(ImportError::FilterWithoutValue)?;
    Ok(JavaFilter {
        attribute,
        value: parse_value(value),
        inverted: flag(node, "inverted", false),
        compare: flag(node, "compare", false),
    })
}

fn parse_value(node: Node) -> Value {
    let class = node.attribute("class").unwrap_or("");
    let text = node.text().unwrap_or("").trim();
    match class {
        "awt-color" | "java.awt.Color" => color(node)
            .map(Value::Color)
            .unwrap_or_else(|| Value::Unsupported(class.into())),
        "string" => Value::Text(text.into()),
        "double" | "float" | "int" | "integer" | "long" | "short" => text
            .parse::<f64>()
            .map(Value::Number)
            .unwrap_or_else(|_| Value::Unsupported(class.into())),
        // Ohne Klasse: Farbe mit Komponenten oder Text.
        "" if child(node, "red").is_some() => color(node)
            .map(Value::Color)
            .unwrap_or_else(|| Value::Unsupported("Farbe".into())),
        "" => Value::Text(text.into()),
        other => Value::Unsupported(other.into()),
    }
}

/// `java.awt.Color` mit Alpha 255; andere Farben haben im SVG keine Entsprechung.
fn color(node: Node) -> Option<[u8; 3]> {
    let channel = |name: &str| -> Option<u8> { child(node, name)?.text()?.trim().parse().ok() };
    if let Some(alpha) = child(node, "alpha")
        && alpha.text().map(str::trim) != Some("255")
    {
        return None;
    }
    Some([channel("red")?, channel("green")?, channel("blue")?])
}

fn parse_profile(node: Node) -> Result<Profile, ImportError> {
    let dpi = number(node, "DPI").unwrap_or(SUPPORTED_DPI);
    match node.attribute("class").unwrap_or("") {
        "vectorProfile" => Ok(Profile::Vector {
            is_cut: flag(node, "isCut", true),
            use_outline: flag(node, "useOutline", false),
            order: text(child(node, "orderStrategy")).unwrap_or_else(|| "INNER_FIRST".into()),
            dpi,
        }),
        "rasterProfile" => Ok(Profile::Raster {
            dpi,
            invert: flag(node, "invertColors", false),
            color_shift: int(node, "colorShift"),
            dithering: child(node, "ditherAlgorithm")
                .and_then(|d| d.attribute("class"))
                .map(|class| class.rsplit('.').next().unwrap_or(class).to_string()),
        }),
        "raster3dProfile" => Ok(Profile::Raster3d {
            dpi,
            invert: flag(node, "invertColors", false),
            color_shift: int(node, "colorShift"),
        }),
        other => Err(ImportError::UnknownProfile(other.into())),
    }
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.has_tag_name(name))
}

fn text(node: Option<Node>) -> Option<String> {
    node.and_then(|n| n.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn flag(node: Node, name: &str, default: bool) -> bool {
    match child(node, name).and_then(|c| c.text()).map(str::trim) {
        Some("true") => true,
        Some("false") => false,
        _ => default,
    }
}

fn number(node: Node, name: &str) -> Option<f64> {
    child(node, name)?.text()?.trim().parse().ok()
}

fn int(node: Node, name: &str) -> i32 {
    child(node, name)
        .and_then(|c| c.text())
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0)
}

/// Rasterverfahren nach dem Klassennamen in VisiCut (`liblasercut.dithering`).
fn dithering_named(name: &str) -> Option<Dithering> {
    Some(match name {
        "Threshold" => Dithering::Threshold,
        "FloydSteinberg" => Dithering::FloydSteinberg,
        "Average" => Dithering::Average,
        "Random" => Dithering::Random,
        "Ordered" => Dithering::Ordered,
        "Grid" => Dithering::Grid,
        "Halftone" => Dithering::Halftone,
        "BrightenedHalftone" => Dithering::BrightenedHalftone,
        _ => return None,
    })
}

/// Übersetzt die Zuordnungen aller Teile. `composed` sind die Attribute des
/// zusammengesetzten Motivs; die Objekte der Teile liegen darin in
/// derselben Reihenfolge hintereinander.
pub fn translate(
    parts: &[Placed],
    composed: Result<Vec<ObjectAttributes>, crate::mapping::MappingError>,
) -> Translation {
    // Called only when the PLF file has a mappings.xml somewhere.
    let mut out = Translation::default();
    let composed = match composed {
        Ok(objects) => objects,
        Err(error) => {
            out.warnings
                .push(tr!("Zuordnungen nicht übernommen: {error}", error = error));
            return out;
        }
    };
    let mut offsets = Vec::with_capacity(parts.len());
    let mut total = 0;
    for part in parts {
        let Some(objects) = &part.objects else {
            out.warnings.push(tr!(
                "Zuordnungen nicht übernommen: Objekte von „{name}“ sind nicht lesbar",
                name = part.name
            ));
            return out;
        };
        offsets.push(total);
        total += objects.len();
    }
    if total != composed.len() {
        out.warnings.push(
            tr("Zuordnungen nicht übernommen: \
                Das zusammengesetzte Motiv hat andere Objekte als die Teile")
            .into(),
        );
        return out;
    }
    for (part, offset) in parts.iter().zip(offsets) {
        let entries = match &part.mapping {
            None => {
                out.warnings.push(tr!(
                    "Teil „{name}“ hat keine Zuordnung; seine Objekte werden nicht bearbeitet",
                    name = part.name
                ));
                continue;
            }
            Some(Err(error)) => {
                out.warnings.push(tr!(
                    "Zuordnung von Teil „{name}“ nicht lesbar ({error}); \
                     seine Objekte werden nicht bearbeitet",
                    name = part.name,
                    error = error
                ));
                continue;
            }
            Some(Ok(entries)) => entries,
        };
        // Bedingungen kennt VisiCutR nur für SVG-Teile so wie VisiCut.
        // Zuordnungen ohne Bedingung (alle Objekte oder Rest) gelten für jedes Teil.
        let unconditional = entries
            .iter()
            .all(|e| e.filters.as_ref().is_none_or(Vec::is_empty));
        if !part.svg && !unconditional {
            out.warnings.push(tr!(
                "Zuordnung von Teil „{name}“ nicht übernommen: Bedingungen lassen sich nur \
                 bei SVG-Teilen übernehmen; seine Objekte werden nicht bearbeitet",
                name = part.name
            ));
            continue;
        }
        if let Some(objects) = &part.objects {
            translate_part(&part.name, entries, objects, offset, &composed, &mut out);
        }
    }
    if out.steps.len() > MAX_STEPS {
        out.steps.truncate(MAX_STEPS);
        out.warnings.push(tr!(
            "Mehr als {count} Bearbeitungsschritte; \
             die übrigen Zuordnungen wurden nicht übernommen",
            count = MAX_STEPS
        ));
    }
    if out.steps.is_empty() {
        // Ohne Schritt würde VisiCutR das ganze Motiv bearbeiten. Ein leerer
        // Schritt verhindert das, wie VisiCut keine Objekte ohne Zuordnung schneidet.
        out.steps.push(JobStep::new(Operation::Cut));
        out.warnings.push(
            tr(
                "Keine Zuordnung übernommen: Ohne Bearbeitungsschritt wird kein Objekt \
                bearbeitet; bitte Schritte anlegen",
            )
            .into(),
        );
    } else {
        let count = match out.steps.len() {
            1 => tr("1 Bearbeitungsschritt").to_string(),
            n => tr!("{count} Bearbeitungsschritte", count = n),
        };
        out.warnings.insert(
            0,
            tr!(
                "Zuordnungen übernommen: {count}. Laser-Einstellungen (Leistung, \
                 Geschwindigkeit, Durchgänge) stehen nicht in der PLF-Datei, sondern lokal \
                 in VisiCut pro Gerät, Material und Stärke; die Schritte verwenden die \
                 Standardwerte 20 % Leistung, 100 % Geschwindigkeit, 1 Durchgang und müssen \
                 angepasst werden.",
                count = count
            ),
        );
    }
    out
}

fn translate_part(
    name: &str,
    entries: &[Entry],
    objects: &[ObjectAttributes],
    offset: usize,
    composed: &[ObjectAttributes],
    out: &mut Translation,
) {
    // Filter umwandeln. Ein Fehler betrifft nur den Eintrag mit diesem Filter.
    let converted: Vec<Result<Option<Vec<Filter>>, ImportError>> = entries
        .iter()
        .map(|entry| match &entry.filters {
            None => Ok(None),
            Some(list) => list
                .iter()
                .map(|f| convert(f, name, &mut out.warnings))
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
        })
        .collect();
    for result in &converted {
        if let Err(error) = result {
            out.warnings.push(tr!(
                "Zuordnung in Teil „{name}“ nicht übernommen: {error}",
                name = name,
                error = error
            ));
        }
    }

    // Rest des Teils (VisiCut: alles, was kein Filtersatz erfasst).
    let rest_wanted = entries
        .iter()
        .any(|e| e.profile.is_some() && e.filters.is_none());
    let rest: Option<Vec<usize>> = if !rest_wanted {
        None
    } else if converted.iter().any(Result::is_err) {
        out.warnings.push(tr!(
            "Rest von Teil „{name}“ nicht übernommen: Ein Filter ist unbekannt, \
             der Rest ließe sich nicht bestimmen",
            name = name
        ));
        None
    } else {
        let mut remaining = vec![true; objects.len()];
        for list in converted.iter().flatten().flatten() {
            for (i, object) in objects.iter().enumerate() {
                if list.iter().all(|f| f.matches(object)) {
                    remaining[i] = false;
                }
            }
        }
        Some((0..objects.len()).filter(|i| remaining[*i]).collect())
    };

    for (entry, condition) in entries.iter().zip(&converted) {
        let (Some(profile), Ok(condition)) = (&entry.profile, condition) else {
            continue;
        };
        let (selected, filters): (Vec<usize>, Option<Vec<Filter>>) = match condition {
            None => match &rest {
                Some(rest) => (rest.clone(), None),
                None => continue,
            },
            Some(list) => (
                (0..objects.len())
                    .filter(|i| list.iter().all(|f| f.matches(&objects[*i])))
                    .collect(),
                Some(list.clone()),
            ),
        };
        if selected.is_empty() {
            out.warnings.push(tr!(
                "Teil „{name}“: Eine Zuordnung trifft kein Objekt und wurde nicht übernommen",
                name = name
            ));
            continue;
        }
        let (operation, raster) = profile_settings(profile, name, &mut out.warnings);
        let expected: Vec<usize> = selected.iter().map(|i| i + offset).collect();
        let mut step = JobStep::new(operation);
        step.raster = raster;
        // „Kontur“ (useOutline): nur der Rand der gemeinsamen Fläche.
        step.outline = matches!(
            profile,
            Profile::Vector {
                use_outline: true,
                ..
            }
        );
        match filters {
            // Die Bedingungen gelten im ganzen Motiv nur dann genauso, wenn sie
            // im ganzen Motiv dieselben Objekte treffen wie in diesem Teil.
            Some(list) if matching(&list, composed) == expected => step.filters = Some(list),
            // Ohne Bedingung: alle Objekte dieses Teils.
            Some(list) if list.is_empty() => step.objects = expected,
            Some(_) => {
                out.warnings.push(tr!(
                    "Teil „{name}“: Die Bedingungen würden auch Objekte anderer Teile \
                     treffen; die Objekte dieses Teils wurden fest übernommen",
                    name = name
                ));
                step.objects = expected;
            }
            None => step.objects = expected,
        }
        out.steps.push(step);
    }
}

/// Indizes der Objekte im ganzen Motiv, die alle Filter treffen.
fn matching(filters: &[Filter], objects: &[ObjectAttributes]) -> Vec<usize> {
    objects
        .iter()
        .enumerate()
        .filter(|(_, o)| filters.iter().all(|f| f.matches(o)))
        .map(|(i, _)| i)
        .collect()
}

/// Filter von VisiCut in einen Filter von VisiCutR.
///
/// Java wertet „Color“ bei SVG-Objekten nur als Linienfarbe aus, deshalb
/// entspricht es hier `StrokeColor`. Die Linienstärke vergleicht Java genau,
/// VisiCutR mit 1e-6 mm Toleranz.
fn convert(
    filter: &JavaFilter,
    part: &str,
    warnings: &mut Vec<String>,
) -> Result<Filter, ImportError> {
    let attribute = match filter.attribute.as_str() {
        "Stroke Color" | "Color" => Attribute::StrokeColor,
        "Fill Color" => Attribute::FillColor,
        "Stroke Width" => Attribute::StrokeWidth,
        "Type" => Attribute::Type,
        "Id" | "ID" => Attribute::Id,
        "Group" => Attribute::Group,
        other => {
            return Err(ImportError::UnknownFilter(other.into()));
        }
    };
    let value = match (&filter.value, attribute) {
        (Value::Color([r, g, b]), Attribute::StrokeColor | Attribute::FillColor) => {
            format!("#{r:02x}{g:02x}{b:02x}")
        }
        (Value::Text(text), Attribute::StrokeColor | Attribute::FillColor) => text.clone(),
        (Value::Number(width), Attribute::StrokeWidth) => width.to_string(),
        (Value::Text(text), Attribute::StrokeWidth) => {
            let width: f64 = text
                .parse()
                .map_err(|_| ImportError::StrokeWidthNotANumber(text.clone()))?;
            // VisiCut vergleicht eine Zeichenkette nie mit der Zahl und trifft
            // daher nichts. Übernommen wird der erkennbare Wert.
            warnings.push(tr!(
                "Teil „{part}“: Die Linienstärke {text} ist als Text gespeichert; \
                 VisiCut wendet einen solchen Filter nicht an, übernommen als Zahl",
                part = part,
                text = text
            ));
            width.to_string()
        }
        (Value::Text(text), _) => text.clone(),
        _ => {
            return Err(ImportError::UnsupportedFilterValue(
                filter.attribute.clone(),
            ));
        }
    };
    Ok(Filter {
        attribute,
        value,
        compare: filter.compare,
        inverted: filter.inverted,
    })
}

/// Verfahren und Rastereinstellungen eines Profils; meldet, was nicht übernommen wird.
fn profile_settings(
    profile: &Profile,
    part: &str,
    warnings: &mut Vec<String>,
) -> (Operation, RasterSettings) {
    match profile {
        Profile::Vector {
            is_cut,
            use_outline: _,
            order,
            dpi,
        } => {
            check_vector_dpi(*dpi, part, warnings);
            if order != "INNER_FIRST" {
                warnings.push(tr!(
                    "Teil „{part}“: Sortierung „{order}“ wird nicht übernommen; \
                     die Schnittreihenfolge gilt in VisiCutR für das ganze Projekt \
                     (Menü Job → Schnittreihenfolge)",
                    part = part,
                    order = order
                ));
            }
            let operation = if *is_cut {
                Operation::Cut
            } else {
                Operation::Mark
            };
            (operation, RasterSettings::default())
        }
        Profile::Raster {
            dpi,
            invert,
            color_shift: shift,
            dithering,
        } => {
            let dpi = raster_dpi(*dpi, part, warnings);
            let default = RasterSettings::default();
            let dithering = match dithering.as_deref() {
                None => default.dithering,
                Some(name) => dithering_named(name).unwrap_or_else(|| {
                    warnings.push(tr!(
                        "Teil „{part}“: Rasterverfahren „{name}“ ist unbekannt; \
                         Halbton aufgehellt wird verwendet",
                        part = part,
                        name = name
                    ));
                    default.dithering
                }),
            };
            (
                Operation::Engrave,
                RasterSettings {
                    dithering,
                    invert: *invert,
                    color_shift: clamped_color_shift(*shift, part, warnings),
                    dpi,
                    ..RasterSettings::default()
                },
            )
        }
        Profile::Raster3d {
            dpi,
            invert,
            color_shift: shift,
        } => {
            let dpi = raster_dpi(*dpi, part, warnings);
            (
                Operation::Engrave3d,
                RasterSettings {
                    invert: *invert,
                    color_shift: clamped_color_shift(*shift, part, warnings),
                    dpi,
                    ..RasterSettings::default()
                },
            )
        }
    }
}

/// Warns when a vector profile asks for a resolution other than the LTT's.
fn check_vector_dpi(dpi: f64, part: &str, warnings: &mut Vec<String>) {
    if (dpi - SUPPORTED_DPI).abs() > 1e-6 {
        warnings.push(tr!(
            "Teil „{part}“: Vektor-Auflösung {dpi} DPI wird nicht übernommen; \
             der LTT schneidet wie in VisiCut mit {supported} DPI",
            part = part,
            dpi = dpi,
            supported = SUPPORTED_DPI
        ));
    }
}

/// Gravuren übernehmen die Auflösungen des iLaser 4000 (166 … 1000 DPI).
fn raster_dpi(dpi: f64, part: &str, warnings: &mut Vec<String>) -> u32 {
    match RASTER_DPIS
        .iter()
        .find(|&&d| (f64::from(d) - dpi).abs() < 1.0)
    {
        Some(&d) => d,
        None => {
            warnings.push(tr!(
                "Teil „{part}“: Gravurauflösung {dpi} DPI gibt es am iLaser 4000 nicht; \
             es wird mit {supported} DPI graviert",
                part = part,
                dpi = dpi,
                supported = SUPPORTED_DPI
            ));
            SUPPORTED_DPI as u32
        }
    }
}

/// Brightness shift limited to -255 … 255, with a warning when it was outside.
fn clamped_color_shift(value: i32, part: &str, warnings: &mut Vec<String>) -> i32 {
    if !(-255..=255).contains(&value) {
        warnings.push(tr!(
            "Teil „{part}“: Helligkeitsverschiebung {value} auf den zulässigen Bereich \
             begrenzt",
            part = part,
            value = value
        ));
    }
    value.clamp(-255, 255)
}

/// Zuordnungsvorlagen aus VisiCut-Einstellungen: eine Datei `mappings/<Name>.xml`
/// oder ein `.vcsettings`-Archiv mit dem Ordner `mappings/`. Liefert die
/// Vorlagen und Hinweise zu nicht übernommenen Einträgen.
///
/// Wie beim PLF-Import: Filtersatz ohne Profil ergibt eine Ignorierregel,
/// Profil ohne Filtersatz den Rest. Vom Profil zählen nur Verfahren und
/// „Kontur“; Laser- und Rastereinstellungen kommen aus dem Materialprofil.
pub fn import_templates(
    bytes: &[u8],
    file_name: &str,
) -> Result<(Vec<Predefined>, Vec<String>), ImportError> {
    let mut warnings = Vec::new();
    if !bytes.starts_with(b"PK") {
        let stem = file_name.strip_suffix(".xml").unwrap_or(file_name);
        let template = template(bytes, stem, &mut warnings)?;
        return Ok((vec![template], warnings));
    }
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(ImportError::Zip)?;
    let mut templates = Vec::new();
    let mut budget = crate::import::ZipBudget::new(50 * 1024 * 1024);
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(ImportError::Zip)?;
        let name = file.name().map_err(ImportError::Zip)?.to_string();
        // Einstellungsarchive legen Zuordnungen in mappings/ ab, GitHub davor
        // einen Ordner.
        let in_mappings = name.split('/').rev().nth(1) == Some("mappings");
        if !in_mappings || !name.ends_with(".xml") || file.size() > 5 * 1024 * 1024 {
            continue;
        }
        let Some(source) = budget.read(&mut file, 5 * 1024 * 1024)? else {
            continue;
        };
        let stem = name.rsplit('/').next().unwrap_or(&name);
        let stem = stem.strip_suffix(".xml").unwrap_or(stem);
        match template(&source, stem, &mut warnings) {
            Ok(template) => templates.push(template),
            Err(error) => warnings.push(tr!(
                "Zuordnung „{name}“ nicht übernommen: {error}",
                name = stem,
                error = error
            )),
        }
    }
    if templates.is_empty() {
        return Err(match warnings.is_empty() {
            true => ImportError::NoMappingsInArchive,
            false => ImportError::NoUsableMappings(warnings),
        });
    }
    Ok((templates, warnings))
}

/// Ein Zuordnungssatz als Vorlage; `fallback` ist der Name ohne `name`-Eintrag.
fn template(
    bytes: &[u8],
    fallback: &str,
    warnings: &mut Vec<String>,
) -> Result<Predefined, ImportError> {
    let (name, entries) = parse_named(bytes)?;
    let name = name.unwrap_or_else(|| fallback.to_string());
    let mut template = Predefined {
        name: name.clone(),
        rules: Vec::new(),
        ignore: Vec::new(),
    };
    for entry in entries {
        let filters = match &entry.filters {
            None => None,
            Some(list) => match list
                .iter()
                .map(|f| convert(f, &name, warnings))
                .collect::<Result<Vec<_>, _>>()
            {
                Ok(filters) => Some(filters),
                Err(error) => {
                    warnings.push(tr!(
                        "Zuordnung in „{name}“ nicht übernommen: {error}",
                        name = name,
                        error = error
                    ));
                    continue;
                }
            },
        };
        match (&entry.profile, filters) {
            (Some(profile), filters) => {
                let (operation, outline) = match profile {
                    Profile::Vector {
                        is_cut,
                        use_outline,
                        ..
                    } => (
                        if *is_cut {
                            Operation::Cut
                        } else {
                            Operation::Mark
                        },
                        *use_outline,
                    ),
                    Profile::Raster { .. } => (Operation::Engrave, false),
                    Profile::Raster3d { .. } => (Operation::Engrave3d, false),
                };
                template.rules.push(Rule {
                    alternatives: Vec::new(),
                    operation,
                    rest: filters.is_none(),
                    filters,
                    outline,
                });
            }
            (None, Some(filters)) => template.ignore.push(filters),
            (None, None) => {}
        }
    }
    if template.rules.is_empty() {
        return Err(crate::mapping::MappingError::TemplateWithoutRule.into());
    }
    Ok(template)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: &str = r#"<com.t_oster.visicut.model.mapping.MappingSet>
  <linked-list>
    <default/>
    <int>3</int>
    <mapping>
      <a class="filters">
        <linked-list><default/><int>1</int>
          <filter><inverted>false</inverted><attribute>Stroke Color</attribute>
            <value class="awt-color"><red>255</red><green>0</green><blue>0</blue><alpha>255</alpha></value>
          </filter>
        </linked-list>
      </a>
      <b class="rasterProfile">
        <DPI>500.0</DPI>
        <invertColors>true</invertColors>
        <colorShift>12</colorShift>
        <ditherAlgorithm class="com.t_oster.liblasercut.dithering.FloydSteinberg"><progress>99</progress></ditherAlgorithm>
      </b>
    </mapping>
    <mapping>
      <b class="vectorProfile"><DPI>1000.0</DPI><isCut>false</isCut><useOutline>true</useOutline><orderStrategy>NEAREST</orderStrategy></b>
    </mapping>
    <mapping>
      <a class="filters">
        <linked-list><default/><int>1</int>
          <filter><inverted>false</inverted><attribute>Stroke Width</attribute><value class="string">0.5</value></filter>
        </linked-list>
      </a>
      <b class="raster3dProfile"><DPI>500.0</DPI><invertColors>false</invertColors><colorShift>0</colorShift></b>
    </mapping>
  </linked-list>
</com.t_oster.visicut.model.mapping.MappingSet>"#;

    #[test]
    fn parses_filters_profiles_and_missing_parts() {
        let entries = parse(SET.as_bytes()).unwrap();
        assert_eq!(entries.len(), 3);
        let first = entries[0].filters.as_ref().unwrap();
        assert_eq!(first[0].value, Value::Color([255, 0, 0]));
        assert_eq!(
            entries[0].profile,
            Some(Profile::Raster {
                dpi: 500.0,
                invert: true,
                color_shift: 12,
                dithering: Some("FloydSteinberg".into()),
            })
        );
        // Fehlt `a`, ist der Filtersatz null (Rest).
        assert_eq!(entries[1].filters, None);
        assert_eq!(
            entries[2].filters.as_ref().unwrap()[0].value,
            Value::Text("0.5".into())
        );
        assert!(parse(b"<mapping/>").is_err());
    }

    #[test]
    fn engraving_profiles_keep_the_resolutions_of_the_ilaser() {
        let raster = |dpi| Profile::Raster {
            dpi,
            invert: false,
            color_shift: 0,
            dithering: None,
        };
        let mut warnings = Vec::new();
        let (_, settings) = profile_settings(&raster(1000.0), "t", &mut warnings);
        assert_eq!(settings.dpi, 1000);
        let (_, settings) = profile_settings(&raster(333.333), "t", &mut warnings);
        assert_eq!(settings.dpi, 333);
        assert!(warnings.is_empty(), "{warnings:?}");
        let (_, settings) = profile_settings(&raster(300.0), "t", &mut warnings);
        assert_eq!((settings.dpi, warnings.len()), (500, 1));
    }

    #[test]
    fn colour_filters_become_hex_and_widths_numbers() {
        let mut warnings = Vec::new();
        let colour = JavaFilter {
            attribute: "Fill Color".into(),
            value: Value::Color([0, 170, 255]),
            inverted: true,
            compare: false,
        };
        let filter = convert(&colour, "t", &mut warnings).unwrap();
        assert_eq!(filter.attribute, Attribute::FillColor);
        assert_eq!(filter.value, "#00aaff");
        assert!(filter.inverted);
        assert!(warnings.is_empty());
        let width = JavaFilter {
            attribute: "Stroke Width".into(),
            value: Value::Text("0.5".into()),
            inverted: false,
            compare: true,
        };
        let filter = convert(&width, "t", &mut warnings).unwrap();
        assert_eq!(
            (filter.attribute, filter.value.as_str()),
            (Attribute::StrokeWidth, "0.5")
        );
        assert!(filter.compare);
        assert_eq!(warnings.len(), 1);
        let unknown = JavaFilter {
            attribute: "Ebene 7".into(),
            value: Value::Text("x".into()),
            inverted: false,
            compare: false,
        };
        assert!(matches!(
            convert(&unknown, "t", &mut warnings),
            Err(ImportError::UnknownFilter(name)) if name == "Ebene 7"
        ));
    }

    #[test]
    fn parts_without_a_mapping_cut_nothing() {
        // A file with a mapping elsewhere: the part without one gets no step,
        // and the empty placeholder step keeps VisiCutR from cutting the motif.
        let placed = [Placed {
            name: "a.svg".into(),
            objects: Some(vec![ObjectAttributes::default()]),
            svg: true,
            mapping: None,
        }];
        let out = translate(&placed, Ok(vec![ObjectAttributes::default()]));
        assert_eq!(out.steps.len(), 1);
        assert!(out.steps[0].objects.is_empty() && out.steps[0].filters.is_none());
        assert!(out.warnings.iter().any(|w| w.contains("keine Zuordnung")));
    }

    #[test]
    fn profiles_map_to_operations_and_report_unsupported_fields() {
        let entries = parse(SET.as_bytes()).unwrap();
        let mut warnings = Vec::new();
        let (op, raster) =
            profile_settings(entries[0].profile.as_ref().unwrap(), "t", &mut warnings);
        assert_eq!(op, Operation::Engrave);
        assert!(raster.invert);
        assert_eq!(raster.color_shift, 12);
        assert_eq!(raster.dithering, Dithering::FloydSteinberg);
        assert!(warnings.is_empty());
        let (op, _) = profile_settings(entries[1].profile.as_ref().unwrap(), "t", &mut warnings);
        assert_eq!(op, Operation::Mark);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("Auflösung 1000")));
        assert!(warnings.iter().any(|w| w.contains("NEAREST")));
    }

    #[test]
    fn visicut_mappings_become_templates_from_files_and_archives() {
        use std::io::Write;
        // Rule, rest (outline) and 3D engraving; no name: the file name counts.
        let (templates, warnings) = import_templates(SET.as_bytes(), "Holz.xml").unwrap();
        assert_eq!(templates.len(), 1);
        let template = &templates[0];
        assert_eq!(template.name, "Holz");
        let operations: Vec<_> = template
            .rules
            .iter()
            .map(|r| (r.operation, r.rest, r.outline))
            .collect();
        assert_eq!(
            operations,
            [
                (Operation::Engrave, false, false),
                (Operation::Mark, true, true),
                (Operation::Engrave3d, false, false),
            ]
        );
        assert_eq!(
            template.rules[0].filters.as_deref().unwrap()[0],
            Filter {
                attribute: Attribute::StrokeColor,
                value: "#ff0000".into(),
                compare: false,
                inverted: false,
            }
        );
        assert!(template.rules[1].filters.is_none());
        assert!(template.ignore.is_empty());
        assert!(!warnings.is_empty(), "Linienstärke als Text wird gemeldet");

        // A filter set without profile is an ignore rule; the set's name wins.
        let ignore = SET
            .replace(
                "</linked-list>\n</com",
                r#"<mapping><a class="filters"><linked-list><default/><int>1</int>
                    <filter><inverted>false</inverted><attribute>Type</attribute><value class="string">Text</value></filter>
                </linked-list></a></mapping>
                </linked-list><name>Mit Ignorieren</name>
</com"#,
            );
        let (templates, _) = import_templates(ignore.as_bytes(), "datei.xml").unwrap();
        assert_eq!(templates[0].name, "Mit Ignorieren");
        assert_eq!(templates[0].rules.len(), 3);
        assert_eq!(templates[0].ignore[0][0].attribute, Attribute::Type);
        // "Gravur-Ebene" is unknown: that entry is skipped with a warning.
        let (templates, warnings) = import_templates(
            include_str!("testdata/zuordnung.xml").as_bytes(),
            "datei.xml",
        )
        .unwrap();
        assert_eq!(templates[0].rules.len(), 1);
        assert_eq!(warnings.len(), 1);

        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("settings/mappings/Holz.xml", options)
                .unwrap();
            zip.write_all(SET.as_bytes()).unwrap();
            zip.start_file("settings/mappings/kaputt.xml", options)
                .unwrap();
            zip.write_all(b"<kein/>").unwrap();
            zip.start_file("settings/devices/LTT.xml", options).unwrap();
            zip.write_all(SET.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let (templates, warnings) = import_templates(&bytes, "x.vcsettings").unwrap();
        assert_eq!(templates.len(), 1);
        assert_eq!(templates[0].name, "Holz");
        assert!(
            warnings.iter().any(|w| w.contains("kaputt")),
            "{warnings:?}"
        );
        assert!(import_templates(b"<kein/>", "a.xml").is_err());
    }
}
