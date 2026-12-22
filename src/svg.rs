use crate::{i18n::tr, tr};
use resvg::usvg::fontdb;
use resvg::{tiny_skia, usvg};
use std::fmt;
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub enum SvgError {
    /// Nested deeper than [`MAX_NESTING`].
    TooDeep,
    TooLarge,
    /// Entity declarations that carry markup or expand too far.
    Entities,
    /// `<use>` references expand beyond [`MAX_EXPANSION`].
    TooMuchWork,
    Unreadable(usvg::Error),
    PreviewTooLarge,
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::TooDeep => tr!(
                "SVG ist tiefer als {depth} Ebenen verschachtelt",
                depth = MAX_NESTING
            ),
            Self::TooLarge => tr("SVG ist größer als 20 MB").to_string(),
            Self::Entities => {
                tr("SVG enthält Entity-Definitionen mit Elementen oder zu großer Ausdehnung")
                    .to_string()
            }
            Self::TooMuchWork => tr(
                "SVG vervielfacht über Verweise (<use>) zu viel Inhalt; bitte Verweise in Pfade umwandeln oder die Zeichnung vereinfachen",
            )
            .to_string(),
            Self::Unreadable(error) => {
                tr!("SVG konnte nicht gelesen werden: {error}", error = error)
            }
            Self::PreviewTooLarge => tr("Vorschau zu groß").to_string(),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for SvgError {}

impl From<SvgError> for String {
    fn from(error: SvgError) -> Self {
        error.to_string()
    }
}

/// Deepest element nesting accepted in XML from files. roxmltree and usvg
/// walk the tree recursively; 256 levels need less than 384 KB of stack,
/// so they also fit the 1 MB main thread on Windows. Far deeper files
/// (100 000 nested groups take 700 KB) overflowed the stack and ended the
/// application.
pub const MAX_NESTING: usize = 256;

/// Refuses XML nested deeper than [`MAX_NESTING`]. Counts start and end
/// tags without building a tree (and without recursion), skipping comments,
/// CDATA, processing instructions, declarations and quoted attribute values.
///
/// Entities are checked too, since roxmltree parses their values as content:
/// elements inside an entity escape the count above, and many references to
/// a large entity are not caught by roxmltree's own limits.
pub fn check_nesting(text: &str) -> Result<(), SvgError> {
    let body_start = check_entities(text)?;
    // Counted after the internal subset, which is read strictly above: a
    // quote in a comment there must not hide the elements (audit 1.0.3, M6).
    if nesting_depth(&text[body_start..]) > MAX_NESTING {
        return Err(SvgError::TooDeep);
    }
    check_expansion(text)
}

/// Most work all `<use>` references of a drawing may expand to, measured
/// in bytes of markup (embedded SVG images unpacked). usvg copies the
/// referenced element for every `<use>` and limits only the number of
/// nodes; a few KB could keep the application busy for minutes and take
/// gigabytes (audit 1.0.4, M3).
pub const MAX_EXPANSION: u64 = 64 * 1024 * 1024;

/// What one `<use>` costs on its own, beyond the copied element: every
/// copy is a group with transform, styles and bounding boxes.
const USE_COST: u64 = 1024;

/// What one marker on one vertex costs beyond its content, and how much
/// heavier a drawn marker is than its markup: usvg turns every marker
/// instance into paths of its own (20 000 vertices with a marker of 50
/// shapes, 100 KB of SVG, took 3 s and 500 MB; follow-up audit 1.0.4, M8).
const MARKER_COST: u64 = 256;
const MARKER_WEIGHT: u64 = 4;

/// Refuses documents whose `<use>` references expand beyond
/// [`MAX_EXPANSION`]. Each element's expanded size is computed once,
/// without recursion (a chain of thousands of `<use>` must not need
/// stack), and references in a cycle count as nothing, as usvg drops them.
fn check_expansion(text: &str) -> Result<(), SvgError> {
    if !text.contains("<use") && !text.contains(":use") && !text.contains("marker") {
        return Ok(());
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    // What cannot be parsed is reported by the parser that follows.
    let Ok(document) = roxmltree::Document::parse_with_options(text, options) else {
        return Ok(());
    };
    const SVG_NS: &str = "http://www.w3.org/2000/svg";
    const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
    fn href<'a>(node: roxmltree::Node<'a, '_>) -> Option<&'a str> {
        node.attribute((XLINK_NS, "href"))
            .or_else(|| node.attribute("href"))
            .map(str::trim)
    }
    let is_svg = |node: roxmltree::Node<'_, '_>, name: &str| {
        node.is_element()
            && node.tag_name().name() == name
            && node.tag_name().namespace() == Some(SVG_NS)
    };
    let mut ids = std::collections::HashMap::new();
    for node in document.descendants().filter(|n| n.is_element()) {
        if let Some(id) = node.attribute("id") {
            ids.entry(id).or_insert(node);
        }
    }
    // Markers: drawn once per vertex of the shape that names them, so one
    // path multiplies a marker's content without any `<use>`. The marker
    // properties are inherited; `inherited` holds start, mid and end for
    // the elements where one is set (parents come first in document order).
    fn marker_id(value: &str) -> Option<&str> {
        let inner = value.trim().strip_prefix("url(")?.trim_end();
        let inner = inner.strip_suffix(')')?.trim();
        let inner = inner.trim_matches(|c| c == '"' || c == '\'');
        Some(inner.trim().strip_prefix('#')?.trim())
    }
    type Markers<'a> = [Option<&'a str>; 3];
    const MARKER_PROPERTIES: [&str; 3] = ["marker-start", "marker-mid", "marker-end"];
    fn set_marker<'a>(markers: &mut Markers<'a>, name: &str, value: &'a str) {
        let id = marker_id(value);
        match MARKER_PROPERTIES.iter().position(|p| *p == name) {
            Some(at) => markers[at] = id,
            None if name == "marker" => *markers = [id; 3],
            None => {}
        }
    }
    let mut inherited: std::collections::HashMap<roxmltree::NodeId, Markers<'_>> =
        std::collections::HashMap::new();
    let mut any_marker = false;
    // A style sheet can set markers on anything.
    let mut styled_markers = false;
    for node in document.descendants().filter(|n| n.is_element()) {
        if is_svg(node, "style") {
            styled_markers |= node
                .children()
                .any(|c| c.text().is_some_and(|t| t.contains("marker")));
        }
        let mut markers: Markers<'_> = node
            .parent()
            .and_then(|p| inherited.get(&p.id()).copied())
            .unwrap_or_default();
        for attribute in node.attributes() {
            if attribute.namespace().is_none() {
                set_marker(&mut markers, attribute.name(), attribute.value());
            }
        }
        for declaration in node.attribute("style").unwrap_or("").split(';') {
            if let Some((name, value)) = declaration.split_once(':') {
                let value = value.trim().trim_end_matches("!important");
                set_marker(&mut markers, name.trim(), value);
            }
        }
        if markers.iter().any(Option::is_some) {
            any_marker = true;
            inherited.insert(node.id(), markers);
        }
    }
    // Most vertices a shape can have (markers stand on vertices): two
    // characters of path data or points make at most one.
    let vertices = |node: roxmltree::Node<'_, '_>| -> u64 {
        if node.tag_name().namespace() != Some(SVG_NS) {
            return 0;
        }
        match node.tag_name().name() {
            "path" => node.attribute("d").map_or(0, |d| d.len() as u64 / 2 + 1),
            "polyline" | "polygon" => node
                .attribute("points")
                .map_or(0, |p| p.len() as u64 / 2 + 1),
            "line" => 2,
            _ => 0,
        }
    };
    // The markers of a shape with how often each is drawn.
    let shape_markers = |node: roxmltree::Node<'_, '_>| {
        let count = if any_marker { vertices(node) } else { 0 };
        let markers = if count == 0 {
            None
        } else {
            inherited.get(&node.id()).copied()
        };
        markers
            .unwrap_or_default()
            .into_iter()
            .zip([1, count, 1])
            .filter_map(|(id, times)| Some((ids.get(id?).copied()?, times)))
            .filter(|(target, _)| is_svg(*target, "marker"))
    };
    // Embedded SVG images: usvg unpacks and parses them for every copy.
    let mut images = 0u64;
    let mut image_cost = |node: roxmltree::Node<'_, '_>| -> Result<u64, SvgError> {
        let left = MAX_EXPANSION.saturating_sub(images);
        let cost = href(node).map_or(0, |href| svg_image_size(href, left));
        images = images.saturating_add(cost);
        if images > MAX_EXPANSION {
            return Err(SvgError::TooMuchWork);
        }
        Ok(cost)
    };
    // Expanded size of each element: its markup, plus for every `<use>`
    // inside it the expanded size of the target, plus unpacked images.
    // Post-order walk with an explicit stack; `None` while in progress.
    let mut expanded: std::collections::HashMap<roxmltree::NodeId, Option<u64>> =
        std::collections::HashMap::new();
    let root = document.root_element();
    let mut stack = vec![(root, false)];
    while let Some((node, children_done)) = stack.pop() {
        let target = is_svg(node, "use")
            .then(|| href(node))
            .flatten()
            .and_then(|href| href.strip_prefix('#'))
            .and_then(|id| ids.get(id).copied());
        if !children_done {
            if expanded.contains_key(&node.id()) {
                continue;
            }
            expanded.insert(node.id(), None);
            stack.push((node, true));
            for child in node.children().filter(|c| c.is_element()) {
                if !expanded.contains_key(&child.id()) {
                    stack.push((child, false));
                }
            }
            if let Some(target) = target
                && !expanded.contains_key(&target.id())
            {
                stack.push((target, false));
            }
            for (marker, _) in shape_markers(node) {
                if !expanded.contains_key(&marker.id()) {
                    stack.push((marker, false));
                }
            }
            continue;
        }
        // A finished child's markup is part of this element's range; only
        // its expansion beyond that is added, and only for children that
        // are drawn where they stand (not definitions, which count where
        // they are used).
        let mut total = node.range().len() as u64;
        let drawn = node
            .children()
            .filter(|c| c.is_element() && !is_svg(*c, "symbol"))
            .filter(|_| !is_svg(node, "defs"));
        for child in drawn {
            let grown = expanded.get(&child.id()).copied().flatten().unwrap_or(0);
            total = total.saturating_add(grown.saturating_sub(child.range().len() as u64));
        }
        if let Some(target) = target {
            let copied = expanded.get(&target.id()).copied().flatten().unwrap_or(0);
            total = total.saturating_add(USE_COST).saturating_add(copied);
        }
        for (marker, times) in shape_markers(node) {
            let drawn = expanded.get(&marker.id()).copied().flatten().unwrap_or(0);
            let each = MARKER_COST.saturating_add(drawn.saturating_mul(MARKER_WEIGHT));
            total = total.saturating_add(times.saturating_mul(each));
        }
        if is_svg(node, "image") {
            total = total.saturating_add(image_cost(node)?);
        }
        if total > MAX_EXPANSION {
            return Err(SvgError::TooMuchWork);
        }
        expanded.insert(node.id(), Some(total));
    }
    // Markers set by a style sheet cannot be told per shape: every shape
    // counts with the largest marker.
    if styled_markers {
        let largest = document
            .descendants()
            .filter(|n| is_svg(*n, "marker"))
            .filter_map(|n| expanded.get(&n.id()).copied().flatten())
            .max();
        if let Some(largest) = largest {
            let each = MARKER_COST.saturating_add(largest.saturating_mul(MARKER_WEIGHT));
            let all: u64 = document
                .descendants()
                .fold(0u64, |sum, n| sum.saturating_add(vertices(n)));
            if all.saturating_mul(each) > MAX_EXPANSION {
                return Err(SvgError::TooMuchWork);
            }
        }
    }
    Ok(())
}

/// Unpacked size of an SVG image in a `data:` URI (0 for other images),
/// counted up to `limit` + 1 bytes. The URI is read by the reader usvg uses
/// (`data-url`), and the type is compared like [`resolve_data`] does: any
/// other reading lets a spelling through that usvg still unpacks (type in
/// capitals, `;BASE64`, base64 without padding, percent-encoded gzip;
/// follow-up audit 1.0.4, M7).
fn svg_image_size(href: &str, limit: u64) -> u64 {
    use std::io::Read as _;
    let Ok(url) = data_url::DataUrl::process(href) else {
        return 0;
    };
    let mime = url.mime_type();
    if !matches!(
        (mime.type_.as_str(), mime.subtype.as_str()),
        ("image", "svg+xml") | ("text", "plain")
    ) {
        return 0;
    }
    let Ok((bytes, _)) = url.decode_to_vec() else {
        return 0;
    };
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return bytes.len() as u64;
    }
    let decoder = flate2::read::GzDecoder::new(bytes.as_slice());
    std::io::copy(&mut decoder.take(limit + 1), &mut std::io::sink()).unwrap_or(0)
}

/// End of a DOCTYPE with internal subset (after its `]>`), read as strictly
/// as [`check_nesting`] does; `None` without one or when it is refused.
pub fn doctype_end(text: &str) -> Option<usize> {
    entity_declarations(text).ok().flatten().map(|(_, end)| end)
}

/// Most entities an internal subset may declare (Illustrator declares about
/// a dozen namespace URIs).
const MAX_ENTITIES: usize = 256;

/// Most text all entity references of a document may expand to.
pub const MAX_ENTITY_EXPANSION: usize = 20 * 1024 * 1024;

/// Internal entities of the DOCTYPE may hold text (Illustrator declares
/// namespace URIs this way) but no markup, no parameter entities, and all
/// references together expand to at most [`MAX_ENTITY_EXPANSION`]. Returns
/// where the document after the DOCTYPE's internal subset starts (0
/// without one).
fn check_entities(text: &str) -> Result<usize, SvgError> {
    let Some((entities, body_start)) = entity_declarations(text)? else {
        return Ok(0);
    };
    if entities.is_empty() {
        return Ok(body_start);
    }
    if entities.len() > MAX_ENTITIES {
        return Err(SvgError::Entities);
    }
    // Expanded length of each entity, each computed once (audit 1.0.3, M7:
    // without the table the work grew with the product of the levels);
    // references nest at most 8 deep.
    type Lengths<'a> = std::collections::HashMap<&'a str, usize>;
    fn expanded<'a>(
        name: &'a str,
        entities: &[(&'a str, &'a str)],
        known: &mut Lengths<'a>,
        depth: usize,
    ) -> Result<usize, SvgError> {
        if let Some(length) = known.get(name) {
            return Ok(*length);
        }
        let Some((_, value)) = entities.iter().find(|(n, _)| *n == name) else {
            return Ok(0);
        };
        if depth > 8 {
            return Err(SvgError::Entities);
        }
        let mut total = value.len();
        for reference in references(value) {
            let inner = expanded(reference, entities, known, depth + 1)?;
            total = total
                .checked_add(inner)
                .filter(|t| *t <= MAX_ENTITY_EXPANSION)
                .ok_or(SvgError::Entities)?;
        }
        known.insert(name, total);
        Ok(total)
    }
    let mut known = Lengths::new();
    for (name, _) in &entities {
        expanded(name, &entities, &mut known, 0)?;
    }
    let lengths = known;
    let mut total = 0usize;
    for reference in references(&text[body_start..]) {
        if let Some(length) = lengths.get(reference) {
            total = total
                .checked_add(*length)
                .filter(|t| *t <= MAX_ENTITY_EXPANSION)
                .ok_or(SvgError::Entities)?;
        }
    }
    Ok(body_start)
}

/// Names of general entity references (`&name;`, not `&#…;`) in `text`.
fn references(text: &str) -> impl Iterator<Item = &str> {
    text.split('&').skip(1).filter_map(|rest| {
        let name = &rest[..rest.find(';')?];
        let valid = !name.is_empty()
            && !name.starts_with('#')
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'));
        valid.then_some(name)
    })
}

/// The internal entities `(name, value)` of the DOCTYPE and where the
/// document after it starts; `None` without an internal subset. Values with
/// markup and parameter entities are refused.
#[allow(clippy::type_complexity)]
fn entity_declarations(text: &str) -> Result<Option<(Vec<(&str, &str)>, usize)>, SvgError> {
    let Some(doctype) = doctype_start(text) else {
        return Ok(None);
    };
    let bytes = text.as_bytes();
    // The internal subset starts at '[' before the DOCTYPE's '>'.
    let mut i = doctype + 9;
    let mut quote = None;
    loop {
        match (quote, bytes.get(i)) {
            (_, None) => return Ok(None),
            (None, Some(b'"' | b'\'')) => quote = Some(bytes[i]),
            (Some(q), Some(c)) if *c == q => quote = None,
            (None, Some(b'>')) => return Ok(None),
            (None, Some(b'[')) => break,
            _ => {}
        }
        i += 1;
    }
    i += 1;
    // Strict: only white space, comments and internal general entities with
    // a literal value, each read the way roxmltree reads it. Anything else
    // (`<!ELEMENT`, `<!ATTLIST`, processing instructions …) is refused: a
    // reader that skips it differently than roxmltree can be led to miss
    // entities or elements (audit 1.0.3, M6: a single `'` in a comment).
    let mut entities = Vec::new();
    let skip_space = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    };
    loop {
        i = skip_space(i);
        let rest = &text[i..];
        if rest.is_empty() {
            return Err(SvgError::Entities);
        } else if rest.starts_with(']') {
            let close = skip_space(i + 1);
            if bytes.get(close) != Some(&b'>') {
                return Err(SvgError::Entities);
            }
            return Ok(Some((entities, close + 1)));
        } else if let Some(comment) = rest.strip_prefix("<!--") {
            i += 4 + comment.find("-->").ok_or(SvgError::Entities)? + 3;
        } else if rest.starts_with("<!ENTITY") {
            let at = i + 8;
            let name_start = skip_space(at);
            if name_start == at || bytes.get(name_start) == Some(&b'%') {
                return Err(SvgError::Entities);
            }
            let name_len = text[name_start..]
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .ok_or(SvgError::Entities)?;
            let name = &text[name_start..name_start + name_len];
            let value_start = skip_space(name_start + name_len);
            let q = *bytes.get(value_start).ok_or(SvgError::Entities)?;
            // A literal value only; external entities (SYSTEM, PUBLIC) are
            // not loaded anyway.
            if !matches!(q, b'"' | b'\'') || name_start + name_len == value_start {
                return Err(SvgError::Entities);
            }
            let close = text[value_start + 1..]
                .find(q as char)
                .ok_or(SvgError::Entities)?;
            let value = &text[value_start + 1..value_start + 1 + close];
            // `&#60;` turns into markup when the entity is declared.
            if value.contains('<') || value.contains('%') || value.contains("&#") {
                return Err(SvgError::Entities);
            }
            let end = skip_space(value_start + 1 + close + 1);
            if bytes.get(end) != Some(&b'>') {
                return Err(SvgError::Entities);
            }
            entities.push((name, value));
            i = end + 1;
        } else {
            return Err(SvgError::Entities);
        }
    }
}

/// Where the DOCTYPE starts: in the prolog, after the byte order mark, the
/// XML declaration, comments, processing instructions and white space.
/// `<!DOCTYPE` inside a comment before it is not the DOCTYPE; searching for
/// the first occurrence let a comment hide the real one from the checks.
pub fn doctype_start(text: &str) -> Option<usize> {
    let mut i = text.len() - text.trim_start_matches('\u{feff}').len();
    loop {
        i = text.len() - text[i..].trim_start().len();
        let rest = &text[i..];
        if rest.starts_with("<!DOCTYPE") {
            return Some(i);
        }
        let (close, from) = if rest.starts_with("<!--") {
            ("-->", 4)
        } else if rest.starts_with("<?") {
            ("?>", 2)
        } else {
            return None;
        };
        i += from + rest[from..].find(close)? + close.len();
    }
}

fn nesting_depth(text: &str) -> usize {
    let bytes = text.as_bytes();
    let find = |from: usize, needle: &[u8]| {
        bytes[from.min(bytes.len())..]
            .windows(needle.len())
            .position(|w| w == needle)
            .map_or(bytes.len(), |p| from + p + needle.len())
    };
    // End of a tag at `from`: the '>' outside quotes, and whether "/>".
    let tag_end = |from: usize| {
        let mut quote = None;
        let mut i = from;
        while i < bytes.len() {
            match (quote, bytes[i]) {
                (None, b'"' | b'\'') => quote = Some(bytes[i]),
                (Some(q), c) if c == q => quote = None,
                (None, b'>') => return (i + 1, i > from && bytes[i - 1] == b'/'),
                _ => {}
            }
            i += 1;
        }
        (bytes.len(), false)
    };
    let (mut depth, mut deepest, mut i) = (0usize, 0usize, 0usize);
    while let Some(offset) = bytes[i..].iter().position(|b| *b == b'<') {
        let start = i + offset + 1;
        let rest = &bytes[start..];
        i = if rest.starts_with(b"!--") {
            find(start, b"-->")
        } else if rest.starts_with(b"![CDATA[") {
            find(start, b"]]>")
        } else if rest.starts_with(b"?") {
            find(start, b"?>")
        } else if rest.starts_with(b"!") {
            tag_end(start).0
        } else if rest.starts_with(b"/") {
            depth = depth.saturating_sub(1);
            tag_end(start).0
        } else {
            let (end, empty) = tag_end(start);
            if !empty {
                depth += 1;
                deepest = deepest.max(depth);
            }
            end
        };
    }
    deepest
}

pub struct Preview {
    pub width_mm: f32,
    pub height_mm: f32,
    /// The drawing rendered at preview resolution (premultiplied RGBA).
    pub pixmap: tiny_skia::Pixmap,
}

static SYSTEM_FONTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Without system fonts, text comes out the same on every computer (tests
/// that freeze output). Takes effect only before the first [`fonts`] call.
pub fn use_system_fonts(used: bool) {
    SYSTEM_FONTS.store(used, std::sync::atomic::Ordering::Relaxed);
}

/// System fonts plus the fonts bundled with egui (Ubuntu Light, Hack), loaded once.
///
/// Preview, engraving, cutting and the mapping all share this database so text
/// is laid out identically everywhere. The bundled fonts guarantee that the
/// generic families (`serif`, `sans-serif`, …) resolve even on machines without
/// any system fonts, e.g. minimal CI images.
pub fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = fontdb::Database::new();
            if SYSTEM_FONTS.load(std::sync::atomic::Ordering::Relaxed) {
                db.load_system_fonts();
            }
            let mut family = |data: &'static [u8]| {
                let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(data)));
                ids.first()
                    .and_then(|id| db.face(*id))
                    .and_then(|face| face.families.first())
                    .map(|(name, _)| name.clone())
            };
            let sans = family(epaint_default_fonts::UBUNTU_LIGHT).unwrap_or_default();
            let mono = family(epaint_default_fonts::HACK_REGULAR).unwrap_or_default();
            let pick = |db: &fontdb::Database, candidates: &[&str], fallback: &str| {
                candidates
                    .iter()
                    .find(|name| {
                        db.query(&fontdb::Query {
                            families: &[fontdb::Family::Name(name)],
                            ..Default::default()
                        })
                        .is_some()
                    })
                    .map_or(fallback.to_string(), |name| name.to_string())
            };
            let sans = pick(
                &db,
                &[
                    "Arial",
                    "Helvetica",
                    "Liberation Sans",
                    "DejaVu Sans",
                    "Noto Sans",
                ],
                &sans,
            );
            let serif = pick(
                &db,
                &[
                    "Times New Roman",
                    "Times",
                    "Liberation Serif",
                    "DejaVu Serif",
                    "Noto Serif",
                ],
                &sans,
            );
            let mono = pick(
                &db,
                &[
                    "Courier New",
                    "Courier",
                    "Liberation Mono",
                    "DejaVu Sans Mono",
                ],
                &mono,
            );
            let cursive = pick(&db, &["Comic Sans MS"], &sans);
            let fantasy = pick(&db, &["Impact"], &sans);
            db.set_sans_serif_family(sans);
            db.set_serif_family(serif);
            db.set_monospace_family(mono);
            db.set_cursive_family(cursive);
            db.set_fantasy_family(fantasy);
            Arc::new(db)
        })
        .clone()
}

/// `edited` is `original` with objects taken out. Without `viewBox` and
/// with a missing or percent `width` or `height`, usvg takes the bounds of
/// the objects as the page, so the remaining ones would be moved and
/// stretched over the part. Such a drawing gets the original's size.
pub(crate) fn keep_size(edited: String, original: &str) -> String {
    let attributes = page_size_from_objects(&edited)
        .then(|| usvg::Tree::from_str(original, &options()).ok())
        .flatten()
        .map(|tree| tree.size())
        .map(|size| format!(" width=\"{}\" height=\"{}\"", size.width(), size.height()));
    let Some(attributes) = attributes else {
        return edited;
    };
    replace_root_size(&edited, &attributes).unwrap_or(edited)
}

/// The page of the drawing depends on its objects, see [`keep_size`].
fn page_size_from_objects(source: &str) -> bool {
    let Ok(document) = usvg::roxmltree::Document::parse(source) else {
        return false;
    };
    let root = document.root_element();
    let view_box = root.attribute("viewBox").is_some_and(|v| {
        let numbers: Vec<f32> = v
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|t| t.parse().ok())
            .collect();
        matches!(numbers[..], [_, _, w, h] if w > 0.0 && h > 0.0)
    });
    let relative = |name| {
        root.attribute(name)
            .is_none_or(|v: &str| v.trim().ends_with('%'))
    };
    !view_box && (relative("width") || relative("height"))
}

/// The document with `attributes` instead of `width` and `height` in its
/// root element.
fn replace_root_size(source: &str, attributes: &str) -> Option<String> {
    let document = usvg::roxmltree::Document::parse(source).ok()?;
    let root = document.root_element();
    let start = root.range().start;
    let name_end =
        start + source[start..].find(|c: char| c.is_whitespace() || c == '/' || c == '>')?;
    let mut cuts: Vec<_> = root
        .attributes()
        .filter(|a| a.namespace().is_none() && matches!(a.name(), "width" | "height"))
        .map(|a| a.range())
        .collect();
    cuts.sort_by_key(|r| std::cmp::Reverse(r.start));
    let mut result = source.to_owned();
    for cut in cuts {
        result.replace_range(cut, "");
    }
    result.insert_str(name_end, attributes);
    Some(result)
}

/// Size of the document in mm, as VisiCut's SVG importer sees it
/// (`determineResolution`, `determineTransformation`): width and height in
/// absolute units together with a viewBox are exact; user units (px,
/// unitless, missing or percent sizes, no viewBox) count at the resolution
/// of the editor that wrote the file: 90 DPI (Inkscape before 0.92 and files
/// without editor hints), 96 DPI from Inkscape 0.92 on, 72 DPI for Adobe
/// Illustrator exports.
pub fn document_size_mm(source: &str, size: usvg::Size) -> (f32, f32) {
    let dpi = editor_dpi(source);
    let fallback = || (size.width() * 25.4 / dpi, size.height() * 25.4 / dpi);
    let Ok(document) = usvg::roxmltree::Document::parse_with_options(
        source,
        usvg::roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    ) else {
        return fallback();
    };
    let root = document.root_element();
    let view_box: Option<Vec<f32>> = root.attribute("viewBox").map(|v| {
        v.split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .filter_map(|t| t.parse().ok())
            .collect()
    });
    if !matches!(view_box.as_deref(), Some(&[_, _, w, h]) if w > 0.0 && h > 0.0) {
        return fallback();
    }
    match (
        root.attribute("width").and_then(|v| length_mm(v, dpi)),
        root.attribute("height").and_then(|v| length_mm(v, dpi)),
    ) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (w, h),
        _ => fallback(),
    }
}

/// An SVG length in mm; `None` for percentages or unknown units.
fn length_mm(value: &str, dpi: f32) -> Option<f32> {
    let value = value.trim();
    let digits = value
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(value.len());
    let number: f32 = value[..digits].parse().ok()?;
    let per_unit = match value[digits..].trim() {
        "" | "px" => 25.4 / dpi,
        "mm" => 1.0,
        "cm" => 10.0,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        "pc" => 25.4 / 6.0,
        _ => return None,
    };
    Some(number * per_unit)
}

/// VisiCut's `determineResolution`: the resolution the writing program used
/// for user units, from comments and namespaces in the file.
fn editor_dpi(source: &str) -> f32 {
    let mut illustrator = false;
    let mut inkscape = false;
    let mut inkscape_092 = false;
    for line in source.lines() {
        if line.starts_with("<!-- Generator: Adobe Illustrator") {
            illustrator = true;
        }
        if line.contains("www.inkscape.org/namespaces") {
            inkscape = true;
        }
        if let Some(at) = line.find("inkscape:version") {
            let rest = line[at + "inkscape:version".len()..]
                .trim_start()
                .trim_start_matches('=')
                .trim_start()
                .trim_start_matches(['"', '\'']);
            let mut parts = rest.split(|c: char| !c.is_ascii_digit());
            let major: i32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(-1);
            let minor: i32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(-1);
            if major > 0 || (major == 0 && minor >= 92) {
                inkscape_092 = true;
            }
        }
    }
    if inkscape_092 {
        96.0
    } else if inkscape {
        90.0
    } else if illustrator {
        72.0
    } else {
        90.0
    }
}

/// Bounds of a group's `clip-path` in canvas pixels, `None` without one.
/// usvg leaves clip paths out of every bounding box, so the bounds of what
/// is drawn are cut down with this (see [`visible_union`]); a drawing clipped
/// to its canvas ([`crate::svg_import::clip_to_canvas`]) then no longer
/// counts the hidden objects. The clip lies in the group's user space.
pub(crate) fn clip_rect(group: &usvg::Group) -> Option<tiny_skia::Rect> {
    let clip = group.clip_path()?;
    let local = clip.root().abs_bounding_box();
    local.transform(group.abs_transform().pre_concat(clip.transform()))
}

/// Union of `leaf` over everything drawn below `group` (groups are walked,
/// every other node is a leaf), each leaf cut down to the clip paths of its
/// groups. usvg leaves clip paths out of its bounding boxes.
pub(crate) fn visible_union(
    group: &usvg::Group,
    leaf: &dyn Fn(&usvg::Node) -> Option<tiny_skia::Rect>,
) -> Option<tiny_skia::Rect> {
    fn walk(
        group: &usvg::Group,
        clip: Option<tiny_skia::Rect>,
        leaf: &dyn Fn(&usvg::Node) -> Option<tiny_skia::Rect>,
    ) -> Option<tiny_skia::Rect> {
        let clip = match (group.clip_path().is_some(), clip) {
            (false, clip) => clip,
            // A clip path that shows nothing hides everything below it.
            (true, None) => Some(clip_rect(group)?),
            (true, Some(outer)) => Some(clip_rect(group)?.intersect(&outer)?),
        };
        let mut bounds: Option<tiny_skia::Rect> = None;
        for node in group.children() {
            let b = match node {
                usvg::Node::Group(g) => walk(g, clip, leaf),
                other => leaf(other).and_then(|r| match clip {
                    Some(c) => r.intersect(&c),
                    None => Some(r),
                }),
            };
            bounds = match (bounds, b) {
                (Some(a), Some(b)) => tiny_skia::Rect::from_ltrb(
                    a.left().min(b.left()),
                    a.top().min(b.top()),
                    a.right().max(b.right()),
                    a.bottom().max(b.bottom()),
                ),
                (a, b) => a.or(b),
            };
        }
        bounds
    }
    walk(group, None, leaf)
}

/// Stroke bounds of what is drawn in canvas pixels, clip paths included.
pub(crate) fn visible_stroke_bounds(group: &usvg::Group) -> Option<tiny_skia::Rect> {
    visible_union(group, &|node| Some(node.abs_stroke_bounding_box()))
}

/// usvg options shared by preview, engraving, cutting and the mapping.
pub fn options() -> usvg::Options<'static> {
    // Embedded projects must remain portable: external resources are not resolved.
    usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|mime, data, _| resolve_data(mime, data)),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: fonts(),
        ..Default::default()
    }
}

/// Largest embedded raster image decoded (pixels). tiny-skia allocates the
/// whole image from the size in its header: a PNG of a few bytes stating
/// 100 000 × 100 000 pixels asked for 40 GB and ended the application.
pub const MAX_IMAGE_PIXELS: u64 = 64_000_000;

/// Largest GIF resvg draws: its decoder stops at 50 MB of RGBA pixels.
pub const MAX_GIF_PIXELS: u64 = 12_500_000;

/// Format of a raster image resvg will draw, if it stays within
/// [`MAX_IMAGE_PIXELS`] ([`MAX_GIF_PIXELS`] for GIF); `None` otherwise.
pub fn drawable_raster(data: &[u8]) -> Option<imagesize::ImageType> {
    use imagesize::ImageType;
    let size = imagesize::blob_size(data).ok()?;
    let pixels = (size.width as u64).checked_mul(size.height as u64)?;
    let kind = imagesize::image_type(data).ok()?;
    let limit = match kind {
        ImageType::Jpeg => {
            // imagesize reads the first frame header it meets, resvg's
            // decoder may read another one: check the size it decodes.
            if jpeg_size(data)? != (size.width, size.height) {
                return None;
            }
            MAX_IMAGE_PIXELS
        }
        ImageType::Gif => MAX_GIF_PIXELS,
        ImageType::Png | ImageType::Webp => MAX_IMAGE_PIXELS,
        _ => return None,
    };
    (pixels <= limit).then_some(kind)
}

/// usvg's `data:` resolver with limits: raster images as in
/// [`drawable_raster`], SVG images unpacked to at most 20 MB and checked
/// like any other drawing (usvg would unpack gzip without limit and parse
/// the inner document unchecked).
fn resolve_data(mime: &str, data: std::sync::Arc<Vec<u8>>) -> Option<usvg::ImageKind> {
    use imagesize::ImageType;
    use usvg::ImageKind;
    let raster = |data: std::sync::Arc<Vec<u8>>| {
        Some(match drawable_raster(&data)? {
            ImageType::Jpeg => ImageKind::JPEG(data),
            ImageType::Png => ImageKind::PNG(data),
            ImageType::Gif => ImageKind::GIF(data),
            ImageType::Webp => ImageKind::WEBP(data),
            _ => return None,
        })
    };
    match mime {
        "image/jpg" | "image/jpeg" | "image/png" | "image/gif" | "image/webp" => raster(data),
        "image/svg+xml" => sub_svg(&data),
        "text/plain" => raster(data.clone()).or_else(|| sub_svg(&data)),
        _ => None,
    }
}

/// Width and height of a JPEG as resvg's decoder (zune-jpeg) reads them.
fn jpeg_size(data: &[u8]) -> Option<(usize, usize)> {
    let mut decoder = zune_jpeg::JpegDecoder::new(data);
    decoder.decode_headers().ok()?;
    let info = decoder.info()?;
    Some((usize::from(info.width), usize::from(info.height)))
}

/// An SVG image inside a drawing, without images of its own (like usvg).
fn sub_svg(data: &[u8]) -> Option<usvg::ImageKind> {
    const LIMIT: usize = 20 * 1024 * 1024;
    let plain = if data.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        let mut plain = Vec::new();
        flate2::read::GzDecoder::new(data)
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut plain)
            .ok()?;
        plain
    } else {
        data.to_vec()
    };
    if plain.len() > LIMIT {
        return None;
    }
    let text = std::str::from_utf8(&plain).ok()?;
    check_nesting(text).ok()?;
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: fonts(),
        ..Default::default()
    };
    usvg::Tree::from_str(text, &options)
        .ok()
        .map(usvg::ImageKind::SVG)
}

/// Bounding box of what is drawn (without stroke widths, clip paths
/// applied) as fractions of the page, `[left, top, right, bottom]`; the whole page `[0, 0, 1, 1]` for
/// documents without content or that cannot be read. The placement is
/// checked every frame, so results are cached by document content.
pub fn content_fraction(source: &str) -> [f32; 4] {
    use std::hash::{Hash, Hasher};
    static CACHE: std::sync::Mutex<Vec<(u64, [f32; 4])>> = std::sync::Mutex::new(Vec::new());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    let key = hasher.finish();
    // A panic while holding the lock leaves a valid cache behind.
    let lock = || {
        CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((_, fraction)) = lock().iter().find(|(k, _)| *k == key) {
        return *fraction;
    }
    let fraction = measure_content(source).unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let mut cache = lock();
    if cache.len() >= 64 {
        cache.remove(0);
    }
    cache.push((key, fraction));
    fraction
}

/// The checks before every parse of a drawing: at most 20 MB, nesting and
/// entities within limits ([`check_nesting`]).
pub fn check_before_parsing(source: &str) -> Result<(), SvgError> {
    if source.len() > 20 * 1024 * 1024 {
        return Err(SvgError::TooLarge);
    }
    check_nesting(source)
}

fn measure_content(source: &str) -> Option<[f32; 4]> {
    check_before_parsing(source).ok()?;
    let tree = usvg::Tree::from_str(source, &options()).ok()?;
    let size = tree.size();
    if !tree.root().has_children() {
        return None;
    }
    // Clipped away parts do not count: PDF diagrams often draw curves far
    // past the page and clip them to the plot area.
    let bbox = visible_union(tree.root(), &|node| Some(node.abs_bounding_box()))?;
    Some([
        bbox.left() / size.width(),
        bbox.top() / size.height(),
        bbox.right() / size.width(),
        bbox.bottom() / size.height(),
    ])
    .filter(|f| f.iter().all(|v| v.is_finite()))
}

/// Original size of the drawing in mm (before any scaling of the part).
pub fn natural_size_mm(source: &str) -> Option<[f32; 2]> {
    check_before_parsing(source).ok()?;
    let tree = usvg::Tree::from_str(source, &options()).ok()?;
    let (w, h) = document_size_mm(source, tree.size());
    (w > 0.0 && h > 0.0).then_some([w, h])
}

/// Longest side of a preview in pixels.
pub const PREVIEW_SIDE: f32 = 1600.0;

/// Pixels all previews of a project may have together (256 MB of RGBA).
/// 1000 different parts at full size asked for 10 GB when a project file
/// of less than 1 MB was opened (follow-up audit 1.0.4, M9).
pub const PREVIEW_PIXELS: f32 = 64_000_000.0;

/// Longest side for each preview of a project with `drawings` different
/// drawings: full size for up to 25, smaller beyond, so that all together
/// stay within [`PREVIEW_PIXELS`].
pub fn preview_side(drawings: usize) -> f32 {
    (PREVIEW_PIXELS / drawings.max(1) as f32)
        .sqrt()
        .clamp(64.0, PREVIEW_SIDE)
}

pub fn render(source: &str) -> Result<Preview, SvgError> {
    render_within(source, PREVIEW_SIDE)
}

/// [`render`] with the longest side limited to `side` pixels.
pub fn render_within(source: &str, side: f32) -> Result<Preview, SvgError> {
    check_before_parsing(source)?;
    let tree = usvg::Tree::from_str(source, &options()).map_err(SvgError::Unreadable)?;
    let size = tree.size();
    let side = side.clamp(1.0, PREVIEW_SIDE);
    let scale = (side / size.width().max(size.height())).min(2.0);
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or(SvgError::PreviewTooLarge)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let (width_mm, height_mm) = document_size_mm(source, size);
    Ok(Preview {
        width_mm,
        height_mm,
        pixmap,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn natural_size_is_the_documents_own_size_in_mm() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="20mm" viewBox="0 0 50 20"><rect width="50" height="20"/></svg>"#;
        let [w, h] = super::natural_size_mm(svg).unwrap();
        assert!((w - 50.0).abs() < 0.01 && (h - 20.0).abs() < 0.01);
        assert!(super::natural_size_mm("kein svg").is_none());
    }

    #[test]
    fn content_fraction_leaves_out_what_a_clip_path_hides() {
        // Like a PDF diagram: the curve reaches far past the page and is
        // clipped to the plot area. The page could otherwise not be moved
        // to the bed's origin.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><clipPath id="c"><rect x="20" y="30" width="40" height="20"/></clipPath><g clip-path="url(#c)"><path d="M -500 -300 L 600 400" stroke="black"/></g></svg>"#;
        let f = super::content_fraction(svg);
        let want = [0.2, 0.3, 0.6, 0.5];
        assert!(
            f.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3),
            "{f:?}"
        );
    }

    #[test]
    fn nesting_counts_elements_but_not_markup_in_quotes_comments_or_cdata() {
        use super::nesting_depth;
        assert_eq!(nesting_depth("<svg/>"), 0);
        assert_eq!(nesting_depth("<svg><g><rect/></g><g></g></svg>"), 2);
        assert_eq!(
            nesting_depth(
                r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "x">]><!-- <g><g> --><svg a="1 > 0" b='<'><![CDATA[<g><g>]]><g th:if="a > b"/></svg>"#
            ),
            1
        );
        let deep = |n: usize| format!("<svg>{}{}</svg>", "<g>".repeat(n), "</g>".repeat(n));
        assert!(super::check_nesting(&deep(super::MAX_NESTING - 1)).is_ok());
        assert!(super::check_nesting(&deep(super::MAX_NESTING)).is_err());
        // 100 000 levels ended the application in roxmltree.
        assert!(matches!(
            super::render(&deep(100_000)),
            Err(super::SvgError::TooDeep)
        ));
    }

    #[test]
    fn entities_with_elements_or_large_expansion_are_refused() {
        use super::{SvgError, check_nesting};
        // Illustrator: namespace URIs as entities.
        let illustrator = r#"<?xml version="1.0"?><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "x.dtd" [
  <!ENTITY ns_svg "http://www.w3.org/2000/svg">
  <!-- a comment with ] and > -->
  <!ENTITY ns_flows "http://ns.adobe.com/Flows/1.0/">
]><svg xmlns="&ns_svg;" xmlns:f="&ns_flows;">&amp;&#38;</svg>"#;
        assert!(check_nesting(illustrator).is_ok());
        // Elements in an entity overflowed the stack in roxmltree.
        let markup = format!(
            r#"<!DOCTYPE svg [<!ENTITY a "{}{}">]><svg>&a;</svg>"#,
            "<g>".repeat(1000),
            "</g>".repeat(1000)
        );
        assert!(matches!(check_nesting(&markup), Err(SvgError::Entities)));
        // 12 MB entity referenced 255 times from a second one.
        let big = format!(
            r#"<!DOCTYPE svg [<!ENTITY a "{}"><!ENTITY b "{}">]><svg x="&b;&b;"/>"#,
            "x".repeat(12 * 1024 * 1024),
            "&a;".repeat(255)
        );
        assert!(matches!(check_nesting(&big), Err(SvgError::Entities)));
        let many = format!(
            r#"<!DOCTYPE svg [<!ENTITY a "{}">]><svg x="{}"/>"#,
            "x".repeat(1024 * 1024),
            "&a;".repeat(21)
        );
        assert!(matches!(check_nesting(&many), Err(SvgError::Entities)));
        let escaped = r#"<!DOCTYPE svg [<!ENTITY a "&#60;g>&#60;/g>">]><svg>&a;</svg>"#;
        assert!(matches!(check_nesting(escaped), Err(SvgError::Entities)));
        let parameter = r#"<!DOCTYPE svg [<!ENTITY % p "<!ENTITY a 'x'>"> %p;]><svg/>"#;
        assert!(matches!(check_nesting(parameter), Err(SvgError::Entities)));
        // A comment or processing instruction before the DOCTYPE that
        // mentions `<!DOCTYPE` does not hide the real one.
        for prefix in [
            "<!-- <!DOCTYPE x> -->",
            "\u{feff}<?xml version=\"1.0\"?>\n<!-- a -->\n<?pi <!DOCTYPE x> ?>",
        ] {
            let hidden = format!("{prefix}{markup}");
            assert!(
                roxmltree::Document::parse_with_options(
                    &hidden.replace("&a;", ""),
                    roxmltree::ParsingOptions {
                        allow_dtd: true,
                        ..Default::default()
                    }
                )
                .is_ok()
            );
            assert!(
                matches!(check_nesting(&hidden), Err(SvgError::Entities)),
                "{prefix}"
            );
            let hidden = format!("{prefix}{many}");
            assert!(
                matches!(check_nesting(&hidden), Err(SvgError::Entities)),
                "{prefix}"
            );
        }
    }

    #[test]
    fn internal_subset_is_read_like_roxmltree() {
        // Audit 1.0.3, M6: one quote in a comment, an element declaration
        // or a processing instruction made the pre-check blind.
        let deep = |subset: &str| {
            format!(
                "<!DOCTYPE svg [{subset}]><svg xmlns=\"http://www.w3.org/2000/svg\">{}{}</svg>",
                "<g>".repeat(300),
                "</g>".repeat(300)
            )
        };
        assert!(matches!(
            super::check_nesting(&deep("<!-- ' -->")),
            Err(super::SvgError::TooDeep)
        ));
        for subset in ["<!ELEMENT a '>", "<?x '?>", "<!ATTLIST svg a CDATA '>'>"] {
            assert!(
                matches!(
                    super::check_nesting(&deep(subset)),
                    Err(super::SvgError::Entities)
                ),
                "{subset}"
            );
        }
        // An entity hidden between two element declarations.
        let hidden =
            "<!DOCTYPE svg [<!ELEMENT a '><!ENTITY b \"<g/>\"><!ELEMENT c '>]><svg>&b;</svg>";
        assert!(super::check_nesting(hidden).is_err());
        // Illustrator's namespace entities and comments still pass.
        let illustrator = "<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"x.dtd\" [\n  <!ENTITY ns_svg \"http://www.w3.org/2000/svg\">\n  <!-- it's fine -->\n  <!ENTITY ns_x 'http://ns.adobe.com/x/'>\n]>\n<svg xmlns=\"&ns_svg;\"><g/></svg>";
        assert!(super::check_nesting(illustrator).is_ok());
        let end = super::doctype_end(illustrator).unwrap();
        assert!(illustrator[end..].trim_start().starts_with("<svg"));
        // Whatever passes is what roxmltree reads.
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        assert!(roxmltree::Document::parse_with_options(illustrator, options).is_ok());
    }

    #[test]
    fn many_entities_are_checked_quickly() {
        // Audit 1.0.3, M7: three levels and 300 entities on the third took
        // 9.5 s; each length is now computed once.
        let mut subset = String::from("<!ENTITY a \"xxxxxxxxxx\">");
        subset.push_str("<!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\">");
        subset.push_str("<!ENTITY c \"&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;\">");
        for n in 0..240 {
            subset.push_str(&format!("<!ENTITY e{n} \"&c;&c;\">"));
        }
        let svg = format!("<!DOCTYPE svg [{subset}]><svg/>");
        let started = std::time::Instant::now();
        assert!(super::check_nesting(&svg).is_ok());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        // More than 256 declarations are refused.
        let many: String = (0..300).map(|n| format!("<!ENTITY e{n} \"x\">")).collect();
        assert!(super::check_nesting(&format!("<!DOCTYPE svg [{many}]><svg/>")).is_err());
    }

    #[test]
    fn doctype_only_in_the_prolog() {
        assert_eq!(
            super::doctype_start("<!-- <!DOCTYPE x> --> <!DOCTYPE y>"),
            Some(22)
        );
        assert_eq!(super::doctype_start("<svg/><!DOCTYPE x>"), None);
        assert_eq!(super::doctype_start("<!-- unclosed <!DOCTYPE x>"), None);
    }

    #[test]
    fn every_parse_is_checked_first() {
        let deep = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm">{}{}</svg>"#,
            "<g>".repeat(100_000),
            "</g>".repeat(100_000)
        );
        assert!(super::check_before_parsing(&deep).is_err());
        assert_eq!(super::natural_size_mm(&deep), None);
        let flat = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm"/>"#;
        assert!(super::natural_size_mm(flat).is_some());
    }

    #[test]
    fn jpeg_size_is_read_like_the_decoder() {
        // A real 64 × 64 JPEG.
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(64, 64, image::Rgb([0, 0, 0]))
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        let data = |bytes: Vec<u8>| std::sync::Arc::new(bytes);
        assert!(super::resolve_data("image/jpeg", data(jpeg.clone())).is_some());
        // After the start, `FF FF FE FF FF` is a comment of 65 535 bytes for the
        // decoder (FF FF is padding) but a block of 0xFEFF bytes for
        // imagesize, which then lands on a 1 × 1 frame header inside the comment.
        let mut forged = jpeg[..2].to_vec();
        forged.extend([0xFF, 0xFF, 0xFE, 0xFF, 0xFF]);
        let mut comment = vec![0u8; 65_533];
        let fake = [
            0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00,
        ];
        // imagesize jumps to byte 6 + 0xFEFF - 2; the comment starts at byte 7.
        let at = 6 + 0xFEFF - 2 - 7;
        comment[at..at + fake.len()].copy_from_slice(&fake);
        forged.extend(comment);
        forged.extend(&jpeg[2..]);
        let read = imagesize::blob_size(&forged).unwrap();
        assert_eq!((read.width, read.height), (1, 1));
        assert_eq!(super::jpeg_size(&forged), Some((64, 64)));
        assert!(super::resolve_data("image/jpeg", data(forged)).is_none());
    }

    #[test]
    fn embedded_images_are_checked_before_decoding() {
        use base64::Engine;
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let image = |mime: &str, data: &[u8]| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image width="10" height="10" href="data:{mime};base64,{}"/></svg>"#,
                encode(data)
            )
        };
        let images = |source: &str| {
            let tree = usvg::Tree::from_str(source, &super::options()).unwrap();
            tree.root().children().len()
        };
        // A real PNG is drawn.
        let mut pixmap = tiny_skia::Pixmap::new(2, 2).unwrap();
        pixmap.fill(tiny_skia::Color::BLACK);
        let png = pixmap.encode_png().unwrap();
        assert_eq!(images(&image("image/png", &png)), 1);
        // The same PNG claiming 100 000 × 100 000 pixels is not decoded.
        let mut bomb = png.clone();
        bomb[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        bomb[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        assert_eq!(images(&image("image/png", &bomb)), 0);
        assert_eq!(images(&image("text/plain", &bomb)), 0);
        // SVG images: deep nesting and gzip beyond 20 MB are refused.
        let small = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1"/></svg>"#;
        assert_eq!(images(&image("image/svg+xml", small.as_bytes())), 1);
        let deep = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg">{}{}</svg>"#,
            "<g>".repeat(100_000),
            "</g>".repeat(100_000)
        );
        assert_eq!(images(&image("image/svg+xml", deep.as_bytes())), 0);
        let gzip = |bytes: &[u8]| {
            use std::io::Write;
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        };
        assert_eq!(images(&image("image/svg+xml", &gzip(small.as_bytes()))), 1);
        let padded = small.replace("<rect", &format!("<!--{}--><rect", " ".repeat(21 << 20)));
        assert_eq!(images(&image("image/svg+xml", &gzip(padded.as_bytes()))), 0);
    }

    use super::*;
    #[test]
    fn respects_physical_svg_dimensions() {
        let preview = render(include_str!("../examples/demo.svg")).unwrap();
        assert!((preview.width_mm - 100.0).abs() < 0.01);
        assert!((preview.height_mm - 60.0).abs() < 0.01);
        assert!(preview.pixmap.pixels().iter().any(|p| p.alpha() > 0));
    }
    #[test]
    fn rejects_malformed_svg() {
        assert!(render("not an SVG").is_err());
    }

    #[test]
    fn sizes_user_units_like_visicut() {
        let size = |svg: &str| {
            let preview = render(svg).unwrap();
            (preview.width_mm, preview.height_mm)
        };
        // Unitless without hints: 90 DPI; the same file from Inkscape 0.92: 96 DPI.
        let (w, _) = size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="90" height="45"><rect width="9" height="9"/></svg>"#,
        );
        assert!((w - 25.4).abs() < 1e-4, "{w}");
        let (w, _) = size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" inkscape:version="0.92.4 (5da689c313, 2019-01-14)" width="96" height="48"><rect width="9" height="9"/></svg>"#,
        );
        assert!((w - 25.4).abs() < 1e-4, "{w}");
        let (w, _) = size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" inkscape:version="0.91 r13725" width="90" height="45"><rect width="9" height="9"/></svg>"#,
        );
        assert!((w - 25.4).abs() < 1e-4, "{w}");
        let (w, _) = size(
            "<!-- Generator: Adobe Illustrator 24.0.0, SVG Export Plug-In -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"72\" height=\"36\"><rect width=\"9\" height=\"9\"/></svg>",
        );
        assert!((w - 25.4).abs() < 1e-4, "{w}");
        // Absolute units with a viewBox are exact; without a viewBox the user
        // units count at 90 DPI even if the width is given in mm.
        let (w, h) = size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="7cm" height="50mm" viewBox="0 0 70 50"><rect width="9" height="9"/></svg>"#,
        );
        assert!(
            (w - 70.0).abs() < 1e-4 && (h - 50.0).abs() < 1e-4,
            "{w} {h}"
        );
        let (w, _) = size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="90mm" height="45mm"><rect width="9" height="9"/></svg>"#,
        );
        assert!((w - 90.0 * 96.0 / 90.0).abs() < 1e-3, "{w}");
        // Percent sizes fall back to the viewBox in user units.
        let (w, _) = size(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%" viewBox="0 0 90 45"><rect width="9" height="9"/></svg>"#,
        );
        assert!((w - 25.4).abs() < 1e-4, "{w}");
    }

    #[test]
    fn use_references_that_multiply_too_much_are_refused() {
        use super::{SvgError, check_before_parsing};
        let doc = |body: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10mm" height="10mm" viewBox="0 0 10 10">{body}</svg>"#
            )
        };
        // A large path drawn a thousand times (audit 1.0.4, M3).
        let path = format!(r#"<path id="p" d="M0 0{}"/>"#, " L1 1".repeat(20_000));
        let uses = r##"<use xlink:href="#p"/>"##.repeat(1000);
        let many = doc(&format!("<defs>{path}</defs>{uses}"));
        assert!(matches!(
            check_before_parsing(&many),
            Err(SvgError::TooMuchWork)
        ));
        // Ten copies of ten copies …: 10⁴ instances are fine, 10⁵ are not.
        let mut levels = String::from(r#"<rect id="l0" width="1" height="1"/>"#);
        for level in 1..=5 {
            let ten = format!(r##"<use href="#l{}"/>"##, level - 1).repeat(10);
            levels += &format!(r#"<g id="l{level}">{ten}</g>"#);
            let used = doc(&format!(
                r##"<defs>{levels}</defs><use href="#l{level}"/>"##
            ));
            let result = check_before_parsing(&used);
            if level < 5 {
                assert!(result.is_ok(), "{level}");
            } else {
                assert!(matches!(result, Err(SvgError::TooMuchWork)));
            }
        }
        // A small compressed SVG image that unpacks to 8 MB, used ten times.
        let big = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>",
            " ".repeat(8 << 20)
        );
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, big.as_bytes()).unwrap();
        let data = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            gz.finish().unwrap(),
        );
        let image = format!(
            r#"<image id="i" width="1" height="1" href="data:image/svg+xml;base64,{data}"/>"#
        );
        let once = doc(&format!("<defs>{image}</defs>"));
        assert!(check_before_parsing(&once).is_ok());
        let uses = r##"<use href="#i"/>"##.repeat(10);
        let bomb = doc(&format!("<defs>{image}</defs>{uses}"));
        assert!(matches!(
            check_before_parsing(&bomb),
            Err(SvgError::TooMuchWork)
        ));
        // Ordinary reuse stays possible: a few hundred copies of a glyph.
        let glyph = format!(r#"<path id="g" d="M0 0{}Z"/>"#, " L1 2".repeat(100));
        let text = r##"<use href="#g" x="1"/>"##.repeat(5000);
        assert!(check_before_parsing(&doc(&format!("<defs>{glyph}</defs>{text}"))).is_ok());
        // The same SVG image in spellings usvg reads as well (follow-up
        // audit 1.0.4, M7).
        let packed =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &data).unwrap();
        let percent: String = packed.iter().map(|b| format!("%{b:02X}")).collect();
        for href in [
            format!("data:IMAGE/SVG+XML;base64,{data}"),
            format!("data:image/svg+xml;BASE64,{data}"),
            format!("data:image/svg+xml;charset=utf-8;base64,{data}"),
            format!("data:image/svg+xml;base64,{}", data.trim_end_matches('=')),
            format!("data:;base64,{data}"),
            format!("data:image/svg+xml,{percent}"),
        ] {
            let image = format!(r#"<image id="i" width="1" height="1" href="{href}"/>"#);
            let bomb = doc(&format!("<defs>{image}</defs>{uses}"));
            assert!(
                matches!(check_before_parsing(&bomb), Err(SvgError::TooMuchWork)),
                "{}",
                &href[..40]
            );
        }
        // A reference to itself or an ancestor counts as nothing.
        let cycle =
            doc(r##"<g id="a"><use href="#a"/><use href="#b"/></g><use id="b" href="#a"/>"##);
        assert!(check_before_parsing(&cycle).is_ok());
    }

    #[test]
    fn previews_of_many_drawings_share_a_pixel_budget() {
        use super::{PREVIEW_PIXELS, preview_side, render_within};
        assert_eq!(preview_side(1), 1600.0);
        assert_eq!(preview_side(25), 1600.0);
        let page = r#"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="400"/>"#;
        let full = super::render(page).unwrap();
        for drawings in [26, 100, 1000] {
            let preview = render_within(page, preview_side(drawings)).unwrap();
            let pixels = preview.pixmap.width() * preview.pixmap.height();
            assert!(
                (pixels as f32) * (drawings as f32) <= PREVIEW_PIXELS,
                "{drawings}"
            );
            // The size in mm does not depend on the resolution.
            assert_eq!(preview.width_mm, full.width_mm);
        }
        assert_eq!((full.pixmap.width(), full.pixmap.height()), (1600, 800));
    }

    #[test]
    fn markers_that_multiply_too_much_are_refused() {
        use super::{SvgError, check_before_parsing};
        let doc = |body: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">{body}</svg>"#
            )
        };
        let marker = |shapes: usize| {
            format!(
                r#"<defs><marker id="m" markerWidth="2" markerHeight="2">{}</marker></defs>"#,
                r#"<path d="M0 0L1 1L0 1Z"/>"#.repeat(shapes)
            )
        };
        let line = " L1 1 L2 0".repeat(10_000);
        // 20 000 vertices with 50 shapes each: 3 s and 500 MB from 100 KB
        // (follow-up audit 1.0.4, M8), however the marker is named.
        for shape in [
            format!(r#"<path d="M0 0{line}" marker-mid="url(#m)"/>"#),
            format!(r#"<path d="M0 0{line}" style="fill:none; marker-mid : url( '#m' )"/>"#),
            format!(r#"<path d="M0 0{line}" style="marker:url(#m)"/>"#),
            format!(r#"<g marker-mid="url(#m)"><g><path d="M0 0{line}"/></g></g>"#),
            format!(
                r#"<polyline points="0 0{}" marker-mid="url(#m)"/>"#,
                " 1 1 2 0".repeat(10_000)
            ),
            format!(r#"<style>path {{ marker-mid: url(#m) }}</style><path d="M0 0{line}"/>"#),
        ] {
            let result = check_before_parsing(&doc(&format!("{}{shape}", marker(50))));
            assert!(
                matches!(result, Err(SvgError::TooMuchWork)),
                "{}",
                &shape[..40]
            );
        }
        // Not inherited where it is switched off, and unused markers cost
        // nothing.
        let off =
            format!(r#"<g marker-mid="url(#m)"><path d="M0 0{line}" marker-mid="none"/></g>"#);
        assert!(check_before_parsing(&doc(&format!("{}{off}", marker(50)))).is_ok());
        let unused = format!(r#"<path d="M0 0{line}"/>"#);
        assert!(check_before_parsing(&doc(&format!("{}{unused}", marker(50)))).is_ok());
        // Ordinary drawings: 10 000 dimension lines with an arrow at both
        // ends, and a long path with small dots.
        let arrow = r#"<defs><marker id="a" orient="auto" markerWidth="4" markerHeight="4"><path d="M0 0L4 2L0 4Z"/></marker></defs>"#;
        let lines =
            r#"<line x1="0" y1="0" x2="5" y2="5" marker-start="url(#a)" marker-end="url(#a)"/>"#
                .repeat(10_000);
        assert!(check_before_parsing(&doc(&format!("{arrow}{lines}"))).is_ok());
        let dotted = format!(
            r#"<path d="M0 0{}" marker-mid="url(#a)"/>"#,
            " L1 1".repeat(2000)
        );
        assert!(check_before_parsing(&doc(&format!("{arrow}{dotted}"))).is_ok());
        // The result still renders.
        assert!(super::render(&doc(&format!("{arrow}{dotted}"))).is_ok());
    }
}
