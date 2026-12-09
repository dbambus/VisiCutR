//! Embeds external images of an imported SVG as `data:` URIs.
//!
//! Projects store the SVG as text and must stay portable, so images that the
//! SVG references by file path are resolved once, when the SVG file is
//! imported, relative to the SVG file's directory (like VisiCut's Java
//! importer). Only the affected attribute values are replaced; the rest of the
//! document stays byte-identical. Network URLs and network paths (UNC) are
//! never opened, and images from outside the SVG's folder are reported, so
//! a downloaded SVG cannot quietly carry other local files into a project.
use crate::{i18n::tr, tr};
use base64::Engine;
use std::collections::HashMap;
use std::fmt;
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Largest single image file that is embedded.
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
/// Largest SVG after embedding; matches the limit of [`crate::svg::render`].
pub const MAX_SVG_BYTES: usize = 20 * 1024 * 1024;
/// Most image file references of one document that are looked up.
const MAX_IMAGE_REFERENCES: usize = 1000;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const SODIPODI_NS: &str = "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd";

#[derive(Debug)]
pub enum SvgImportError {
    Io(std::io::Error),
    FileTooLarge,
    Svg(crate::svg::SvgError),
    ImageTooLarge,
    TooManyPixels,
    UnsupportedImageFormat,
}

impl fmt::Display for SvgImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::FileTooLarge => f.write_str(tr("Datei ist größer als 25 MB")),
            Self::Svg(error) => write!(f, "{error}"),
            Self::ImageTooLarge => f.write_str(tr("Die Datei ist größer als 10 MB")),
            Self::TooManyPixels => f.write_str(tr(
                "Das Bild ist beschädigt oder hat mehr als 64 Megapixel (GIF: 12,5) und würde nicht gezeichnet",
            )),
            Self::UnsupportedImageFormat => f.write_str(tr(
                "Format wird nicht unterstützt (nur PNG, JPEG, GIF, WebP oder SVG)",
            )),
        }
    }
}

impl std::error::Error for SvgImportError {}

impl From<std::io::Error> for SvgImportError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<crate::svg::SvgError> for SvgImportError {
    fn from(error: crate::svg::SvgError) -> Self {
        Self::Svg(error)
    }
}

impl From<SvgImportError> for String {
    fn from(error: SvgImportError) -> Self {
        error.to_string()
    }
}

#[derive(Clone, Default)]
pub struct Imported {
    pub svg: String,
    /// German, user-facing notes about images that were not embedded.
    pub warnings: Vec<String>,
    /// Processing steps from the mappings of a VisiCut project (PLF); empty otherwise.
    pub steps: Vec<crate::project::JobStep>,
    /// Template and values of a parametric SVG, whose parameters stay editable.
    pub parametric: Option<crate::project::Parametric>,
    /// Further parts beside the main drawing: parametric parts of a VisiCut
    /// project, which stay editable as parts of their own.
    pub extra_parts: Vec<ExtraPart>,
    /// Where the main drawing's top left corner belongs relative to the
    /// usual import position (mm); zero except for cropped project parts.
    pub offset_mm: [f64; 2],
}

/// A part of an import that keeps its own drawing (see [`Imported::extra_parts`]).
#[derive(Clone)]
pub struct ExtraPart {
    pub name: String,
    pub svg: String,
    pub steps: Vec<crate::project::JobStep>,
    pub parametric: Option<crate::project::Parametric>,
    /// Top left corner relative to the origin of the main drawing (mm).
    pub offset_mm: [f64; 2],
}

/// Reads an SVG file (≤ 25 MB) and embeds its external images.
pub fn read_svg_file(path: &Path) -> Result<Imported, SvgImportError> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > 25 * 1024 * 1024 {
        return Err(SvgImportError::FileTooLarge);
    }
    let source = std::fs::read_to_string(path)?;
    crate::svg::check_nesting(&source)?;
    Ok(embed_external_images(
        &source,
        path.parent().unwrap_or(Path::new(".")),
    ))
}

/// If the drawing reaches beyond the canvas (viewBox / width and height), the
/// same SVG with the canvas grown to the whole drawing; `None` when
/// everything lies inside. Scale and position of the drawing are unchanged.
pub fn fit_to_content(source: &str) -> Option<String> {
    let (bbox, canvas) = overflow(source)?;
    let doc = parse_root(source)?;
    let root = doc.root_element();
    let (scale, origin, offset) = user_units(root, canvas);
    let x = origin[0] + (bbox.left() - offset[0]) / scale[0];
    let y = origin[1] + (bbox.top() - offset[1]) / scale[1];
    let (w, h) = (bbox.width() / scale[0], bbox.height() / scale[1]);
    // Cut the old size attributes out of the start tag, back to front.
    let range = root.range();
    let mut tag_end = range.start;
    let mut quote = None;
    for (i, c) in source[range.start..].char_indices() {
        match (quote, c) {
            (None, '"') | (None, '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => {
                tag_end = range.start + i;
                break;
            }
            _ => {}
        }
    }
    let mut cuts: Vec<std::ops::Range<usize>> = root
        .attributes()
        .filter(|a| a.namespace().is_none() && matches!(a.name(), "width" | "height" | "viewBox"))
        .map(|a| a.range())
        .collect();
    cuts.sort_by_key(|r| std::cmp::Reverse(r.start));
    let mut tag = source[range.start..tag_end].to_owned();
    for cut in cuts {
        tag.replace_range(cut.start - range.start..cut.end - range.start, "");
    }
    let name_end = tag
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(tag.len());
    tag.insert_str(
        name_end,
        &format!(
            " width=\"{}\" height=\"{}\" viewBox=\"{x} {y} {w} {h}\"",
            w * scale[0],
            h * scale[1]
        ),
    );
    Some(format!(
        "{}{}{}",
        &source[..range.start],
        tag,
        &source[tag_end..]
    ))
}

/// If the drawing reaches beyond the canvas, the same SVG with everything
/// clipped to the canvas („Nur Zeichenfläche“); `None` when everything lies
/// inside. The workspace only ever shows the canvas, so without this the
/// laser would also cut and engrave objects no one sees. The objects and
/// their numbers stay; a `clipPath` around them is honoured by cutting
/// (`geometry`), engraving (resvg) and the content bounds.
///
/// The clip reaches beyond the canvas by half the widest stroke: an object
/// flush with the edge keeps its outline whole (a cut line exactly on the
/// clip edge could otherwise lose that side), and only drawings that really
/// reach further out are clipped at all.
pub fn clip_to_canvas(source: &str) -> Option<String> {
    use resvg::usvg;
    crate::svg::check_nesting(source).ok()?;
    let tree = usvg::Tree::from_str(source, &crate::svg::options()).ok()?;
    let canvas = tree.size();
    let margin = widest_half_stroke(tree.root()) + 0.5;
    let bbox = crate::svg::visible_stroke_bounds(tree.root())?;
    let outside = (bbox.width() > 0.0 || bbox.height() > 0.0)
        && (bbox.left() < -margin
            || bbox.top() < -margin
            || bbox.right() > canvas.width() + margin
            || bbox.bottom() > canvas.height() + margin);
    if !outside {
        return None;
    }
    let doc = parse_root(source)?;
    let root = doc.root_element();
    // Inserted elements are unprefixed; elsewhere they would not be SVG.
    if root.tag_name().namespace() != Some(SVG_NS)
        || root.lookup_namespace_uri(None) != Some(SVG_NS)
    {
        return None;
    }
    let (scale, origin, offset) = user_units(root, canvas);
    let range = root.range();
    let content_start = crate::svg_edit::start_tag_end(source, range.start)?;
    if source[..content_start].ends_with("/>") {
        return None;
    }
    let content_end = range.start + source[range.start..range.end].rfind("</")?;
    let mut id = CANVAS_CLIP.to_owned();
    while source.contains(&id) {
        id.push('-');
    }
    let clip = format!(
        r#"<clipPath id="{id}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath><g clip-path="url(#{id})">"#,
        origin[0] - (offset[0] + margin) / scale[0],
        origin[1] - (offset[1] + margin) / scale[1],
        (canvas.width() + 2.0 * margin) / scale[0],
        (canvas.height() + 2.0 * margin) / scale[1]
    );
    Some(format!(
        "{}{clip}{}</g>{}",
        &source[..content_start],
        &source[content_start..content_end],
        &source[content_end..]
    ))
}

/// The drawing for a part: with `whole` the canvas grown around everything
/// ([`fit_to_content`]), otherwise everything beyond the canvas clipped
/// ([`clip_to_canvas`]). Unchanged when everything lies inside.
pub fn frame_drawing(svg: String, whole: bool) -> String {
    let framed = if whole {
        fit_to_content(&svg)
    } else {
        clip_to_canvas(&svg)
    };
    framed.unwrap_or(svg)
}

/// Half the widest stroke in canvas pixels.
fn widest_half_stroke(group: &resvg::usvg::Group) -> f32 {
    use resvg::usvg::Node;
    group.children().iter().fold(0.0, |widest, node| {
        let half = match node {
            Node::Group(g) => widest_half_stroke(g),
            Node::Text(text) => widest_half_stroke(text.flattened()),
            Node::Path(path) => path.stroke().map_or(0.0, |stroke| {
                let t = path.abs_transform();
                let scale = (t.sx * t.sy - t.kx * t.ky).abs().sqrt();
                stroke.width().get() * scale / 2.0
            }),
            Node::Image(_) => 0.0,
        };
        widest.max(half)
    })
}

/// Id (prefix) of the clip path [`clip_to_canvas`] adds.
const CANVAS_CLIP: &str = "visicutr-zeichenflaeche";

/// Whether the drawing was clipped to its canvas by [`clip_to_canvas`].
pub fn has_canvas_clip(svg: &str) -> bool {
    svg.contains(&format!("clip-path=\"url(#{CANVAS_CLIP}"))
}

/// The group [`clip_to_canvas`] puts around the drawing.
pub(crate) fn is_canvas_clip(node: roxmltree::Node<'_, '_>) -> bool {
    node.tag_name().name() == "g"
        && node
            .attribute("clip-path")
            .is_some_and(|c| c.starts_with(&format!("url(#{CANVAS_CLIP}")))
}

/// Stroke bounds of the drawing and the canvas size in pixels, when the
/// drawing reaches beyond the canvas by more than half a pixel.
fn overflow(source: &str) -> Option<(resvg::usvg::Rect, resvg::usvg::Size)> {
    use resvg::usvg;
    crate::svg::check_nesting(source).ok()?;
    let tree = usvg::Tree::from_str(source, &crate::svg::options()).ok()?;
    // Objects hidden by a clip path (a drawing already clipped to its
    // canvas) do not count.
    let bbox = crate::svg::visible_stroke_bounds(tree.root())?;
    let canvas = tree.size();
    let tolerance = 0.5;
    let outside = (bbox.width() > 0.0 || bbox.height() > 0.0)
        && (bbox.left() < -tolerance
            || bbox.top() < -tolerance
            || bbox.right() > canvas.width() + tolerance
            || bbox.bottom() > canvas.height() + tolerance);
    outside.then_some((bbox, canvas))
}

fn parse_root(source: &str) -> Option<roxmltree::Document<'_>> {
    roxmltree::Document::parse_with_options(
        source,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .ok()
}

/// Canvas pixels → user units of the document: scale in x and y, viewBox
/// origin and the offset of the viewBox on the canvas, following the root's
/// `preserveAspectRatio` (default `xMidYMid meet`).
fn user_units(
    root: roxmltree::Node<'_, '_>,
    canvas: resvg::usvg::Size,
) -> ([f32; 2], [f32; 2], [f32; 2]) {
    let view_box: Option<Vec<f32>> = root.attribute("viewBox").map(|v| {
        v.split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .filter_map(|t| t.parse().ok())
            .collect()
    });
    let Some(&[x, y, w, h]) = view_box.as_deref() else {
        return ([1.0, 1.0], [0.0, 0.0], [0.0, 0.0]);
    };
    if !(w > 0.0 && h > 0.0) {
        return ([1.0, 1.0], [0.0, 0.0], [0.0, 0.0]);
    }
    let (fit_x, fit_y) = (canvas.width() / w, canvas.height() / h);
    let mut words = root
        .attribute("preserveAspectRatio")
        .unwrap_or("")
        .split_whitespace()
        .filter(|word| *word != "defer");
    let align = words.next().unwrap_or("xMidYMid");
    if align == "none" {
        return ([fit_x, fit_y], [x, y], [0.0, 0.0]);
    }
    let scale = if words.next() == Some("slice") {
        fit_x.max(fit_y)
    } else {
        fit_x.min(fit_y)
    };
    // Share of the free room before the viewBox: Min 0, Mid ½, Max 1.
    let share = |axis: &str| {
        if align.contains(&format!("{axis}Min")) {
            0.0
        } else if align.contains(&format!("{axis}Max")) {
            1.0
        } else {
            0.5
        }
    };
    (
        [scale, scale],
        [x, y],
        [
            (canvas.width() - w * scale) * share("x"),
            (canvas.height() - h * scale) * share("Y"),
        ],
    )
}

/// Replaces `href`/`xlink:href` of `<image>` elements that point to local files
/// with `data:` URIs. Paths are resolved relative to `base_dir`. A document
/// that cannot be parsed is returned unchanged; rendering reports the error.
pub fn embed_external_images(source: &str, base_dir: &Path) -> Imported {
    let mut warnings = Vec::new();
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let parsed = crate::svg::check_nesting(source)
        .ok()
        .and_then(|()| roxmltree::Document::parse_with_options(source, options).ok());
    let Some(document) = parsed else {
        return Imported {
            svg: source.to_owned(),
            warnings,
            ..Default::default()
        };
    };
    let mut cache: HashMap<PathBuf, Result<String, String>> = HashMap::new();
    // Never touch a network folder and never let a whole drive count as the
    // folder of the drawing. A folder from a project file is replaced by the
    // project's own folder on opening (`replace_unsafe_image_folders`), so
    // what is left is a folder the user opened a file from: on a mapped
    // network drive `canonicalize` returns `\\?\UNC\…` for it, which is
    // fine, Windows is connected there already.
    let folder = is_drawing_folder(base_dir)
        .then(|| std::fs::canonicalize(base_dir).ok())
        .flatten()
        .filter(|folder| folder.parent().is_some());
    let base_dir = folder.as_deref();
    let mut reported = std::collections::HashSet::new();
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut length = source.len();
    let images = document.descendants().filter(|node| {
        node.is_element()
            && node.tag_name().name() == "image"
            && node.tag_name().namespace() == Some(SVG_NS)
    });
    let mut files = 0;
    'images: for node in images {
        let absref = node.attribute((SODIPODI_NS, "absref"));
        for attribute in node.attributes() {
            if attribute.name() != "href" || !matches!(attribute.namespace(), None | Some(XLINK_NS))
            {
                continue;
            }
            let href = attribute.value().trim();
            let shown = shorten(href);
            let found = find_image(href, &shown, absref, base_dir);
            // Each file reference costs file system calls and may add a
            // warning: a small document must not cause millions of them.
            if !matches!(found, Err(None)) {
                files += 1;
                if files > MAX_IMAGE_REFERENCES {
                    warnings.push(tr!(
                        "Mehr als {count} Bildverweise: Die übrigen Bilder wurden nicht eingebettet",
                        count = MAX_IMAGE_REFERENCES
                    ));
                    break 'images;
                }
            }
            let path = match found {
                Ok(path) => path,
                Err(warning) => {
                    warnings.extend(warning);
                    continue;
                }
            };
            let Some(range) = value_range(source, attribute.range()) else {
                continue;
            };
            // Many spellings of one file (`a/../a.png`, case) are one entry,
            // and a file that cannot fit is not even read.
            let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            let too_large = || {
                tr!(
                    "Bild „{name}“ nicht eingebettet: Die SVG würde größer als 20 MB",
                    name = shown
                )
            };
            let room = MAX_SVG_BYTES.saturating_sub(length - range.len());
            let embedded = match cache.get(&canonical) {
                // Checked before the copy: a thousand references to one
                // large image would copy it a thousand times for nothing.
                Some(Ok(uri)) if uri.len() > room => {
                    warnings.push(too_large());
                    continue;
                }
                Some(embedded) => embedded.clone(),
                None => {
                    if std::fs::metadata(&canonical)
                        .is_ok_and(|m| data_uri_len(m.len()) > room as u64)
                    {
                        warnings.push(too_large());
                        continue;
                    }
                    let embedded = data_uri(&canonical).map_err(|e| e.to_string());
                    cache.insert(canonical.clone(), embedded.clone());
                    embedded
                }
            };
            let uri = match embedded {
                Ok(uri) => uri,
                Err(reason) => {
                    warnings.push(tr!(
                        "Bild „{name}“ nicht eingebettet: {reason}",
                        name = shown,
                        reason = reason
                    ));
                    continue;
                }
            };
            if uri.len() > room {
                warnings.push(too_large());
                continue;
            }
            length = length - range.len() + uri.len();
            edits.push((range, uri));
            let inside = folder.as_ref().is_some_and(|f| canonical.starts_with(f));
            if !inside && reported.insert(canonical.clone()) {
                warnings.push(tr!(
                    "Bild „{name}“ liegt nicht im Ordner der Zeichnung und wurde \
                     eingebettet: {path}. Vor dem Weitergeben des Projekts prüfen.",
                    name = shown,
                    path = canonical.display()
                ));
            }
        }
    }
    let svg = apply_edits(source, edits, length);
    Imported {
        svg,
        warnings,
        ..Default::default()
    }
}

/// The local file an image `href` (or Inkscape's `absref`) points to,
/// relative to `base_dir`. `Err` carries the warning for the image `shown`,
/// or `None` for references that are not files (`#id`, `data:`).
fn find_image(
    href: &str,
    shown: &str,
    absref: Option<&str>,
    base_dir: Option<&Path>,
) -> Result<PathBuf, Option<String>> {
    let candidates = match classify(href) {
        Href::Skip => return Err(None),
        Href::Remote => {
            return Err(Some(tr!(
                "Bild „{name}“ wird nicht aus dem Netz geladen; \
                 bitte als Datei speichern und neu verknüpfen",
                name = shown
            )));
        }
        Href::Unsupported => {
            return Err(Some(tr!(
                "Bild „{name}“: Adresse wird nicht unterstützt",
                name = shown
            )));
        }
        Href::Paths(paths) => paths,
    };
    let mut candidates = candidates
        .into_iter()
        .chain(absref.map(PathBuf::from))
        .filter(|path| !is_network_path(path))
        .filter_map(|path| match base_dir {
            Some(folder) => Some(folder.join(path)),
            None => path.is_absolute().then_some(path),
        })
        .filter(|path| !is_network_path(path));
    candidates.find(|path| path.is_file()).ok_or_else(|| {
        Some(tr!(
            "Bild „{name}“ nicht gefunden und nicht eingebettet",
            name = shown
        ))
    })
}

/// `source` with the attribute values in `edits` replaced; `length` is the
/// length of the result.
fn apply_edits(
    source: &str,
    mut edits: Vec<(std::ops::Range<usize>, String)>,
    length: usize,
) -> String {
    edits.sort_by_key(|(range, _)| range.start);
    let mut svg = String::with_capacity(length);
    let mut position = 0;
    for (range, uri) in edits {
        svg.push_str(&source[position..range.start]);
        svg.push_str(&uri);
        position = range.end;
    }
    svg.push_str(&source[position..]);
    svg
}

enum Href {
    Skip,
    Remote,
    Unsupported,
    /// Candidate paths, in order of preference.
    Paths(Vec<PathBuf>),
}

fn classify(href: &str) -> Href {
    if href.is_empty() || href.starts_with('#') {
        return Href::Skip;
    }
    // A single letter before ':' is a Windows drive, not a URL scheme.
    let scheme = href
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|scheme| {
            scheme.len() > 1
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        });
    match scheme.map(str::to_ascii_lowercase).as_deref() {
        Some("data") => Href::Skip,
        Some("file") if file_url_host(href).is_some() => Href::Remote,
        Some("file") => file_url_path(href).map_or(Href::Unsupported, |p| Href::Paths(vec![p])),
        Some("http" | "https" | "ftp") => Href::Remote,
        Some(_) => Href::Unsupported,
        None if is_network_path(Path::new(href)) => Href::Remote,
        None => {
            // A relative reference is a URI, but tools often write plain paths.
            let mut paths = vec![PathBuf::from(href)];
            if href.contains('%')
                && let Some(decoded) = percent_decode(href)
            {
                paths.push(decoded);
            }
            Href::Paths(paths)
        }
    }
}

/// The host of `file://host/…` unless it is empty or `localhost`.
fn file_url_host(url: &str) -> Option<&str> {
    let rest = url[5..].split(['?', '#']).next().unwrap_or_default();
    let authority_and_path = rest.strip_prefix("//")?;
    let host = &authority_and_path[..authority_and_path
        .find('/')
        .unwrap_or(authority_and_path.len())];
    (!host.is_empty() && !host.eq_ignore_ascii_case("localhost")).then_some(host)
}

/// A path on another computer (`\\server\share`, `//server/share`, `\\?\UNC\…`).
/// Windows connects to it over SMB and sends the user's credentials, so such
/// paths are never opened; the check holds on every platform.
/// A local folder below a drive or file system root.
pub fn is_drawing_folder(path: &Path) -> bool {
    !path.as_os_str().is_empty() && !is_network_path(path) && path.parent().is_some()
}

/// UNC and device paths, which Windows opens over the network. A verbatim
/// path on a local drive (`\\?\C:\…`, what `canonicalize` returns on
/// Windows) is local.
pub fn is_network_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    if is_verbatim_disk(&text) {
        return false;
    }
    // Positive list: besides a verbatim drive, nothing that starts with a
    // backslash is local. `\\server\s`, `\\.\…` and the NT form
    // `\??\UNC\server\s` all reach SMB on Windows; the last has no prefix
    // for Rust and slipped through a check for two leading separators.
    if text.starts_with('\\') {
        return true;
    }
    let mut start = text.chars();
    if matches!((start.next(), start.next()), (Some('/'), Some('\\' | '/'))) {
        return true;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        // Local: relative, a drive letter (`C:\…`, `\\?\C:\…`) or rooted
        // with `/` on the current drive (`/home/…`; anything rooted with a
        // backslash was refused above).
        return match path.components().next() {
            Some(Component::Prefix(prefix)) => {
                !matches!(prefix.kind(), Prefix::Disk(..) | Prefix::VerbatimDisk(..))
            }
            _ => false,
        };
    }
    #[allow(unreachable_code)]
    false
}

/// `\\?\C:` followed by nothing or a separator. Only backslashes make a
/// verbatim path; Windows reads `//?/C:` as a share named `C:` on host `?`.
fn is_verbatim_disk(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 6
        && bytes.starts_with(br"\\?\")
        && bytes[4].is_ascii_alphabetic()
        && bytes[5] == b':'
        && bytes.get(6).is_none_or(|c| matches!(c, b'\\' | b'/'))
}

fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url[5..].split(['?', '#']).next().unwrap_or_default();
    let path = match rest.strip_prefix("//") {
        // Hosts other than localhost are rejected by `classify`.
        Some(authority_and_path) => {
            &authority_and_path[authority_and_path
                .find('/')
                .unwrap_or(authority_and_path.len())..]
        }
        None => rest,
    };
    let decoded = percent_decode(path)?;
    if cfg!(windows) {
        // file:///C:/dir/x.png decodes to /C:/dir/x.png.
        let text = decoded.to_string_lossy();
        let bytes = text.as_bytes();
        if bytes.len() >= 3
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
        {
            return Some(PathBuf::from(&text[1..]));
        }
    }
    Some(decoded)
}

fn percent_decode(text: &str) -> Option<PathBuf> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(decoded)))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(decoded).ok().map(PathBuf::from)
    }
}

/// The largest length of the `data:` URI for a file of `size` bytes.
fn data_uri_len(size: u64) -> u64 {
    "data:image/svg+xml;base64,".len() as u64 + size.div_ceil(3) * 4
}

fn data_uri(path: &Path) -> Result<String, SvgImportError> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_IMAGE_BYTES {
        return Err(SvgImportError::ImageTooLarge);
    }
    // The file may have grown since: read no more than allowed.
    let mut data = Vec::with_capacity(size as usize);
    std::fs::File::open(path)?
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_IMAGE_BYTES {
        return Err(SvgImportError::ImageTooLarge);
    }
    let svgz = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svgz"));
    let mime = mime_type(&data, svgz).ok_or(SvgImportError::UnsupportedImageFormat)?;
    if mime != "image/svg+xml" && crate::svg::drawable_raster(&data).is_none() {
        return Err(SvgImportError::TooManyPixels);
    }
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&data)
    ))
}

/// Formats resvg can draw, detected from content rather than the file name.
/// gzip data counts as compressed SVG only in a `.svgz` file, so that other
/// archives are not embedded.
fn mime_type(data: &[u8], svgz: bool) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if svgz && data.starts_with(&[0x1F, 0x8B]) {
        // Compressed SVG (svgz); usvg decompresses nested SVG data.
        Some("image/svg+xml")
    } else {
        let head = String::from_utf8_lossy(&data[..data.len().min(4096)]);
        let head = head.trim_start_matches('\u{feff}').trim_start();
        (head.starts_with('<') && head.contains("<svg")).then_some("image/svg+xml")
    }
}

/// The value range of an attribute, without quotes. Derived from the full
/// attribute range because roxmltree's value range is unreliable for very
/// long names or spacing.
pub(crate) fn value_range(
    source: &str,
    attribute: std::ops::Range<usize>,
) -> Option<std::ops::Range<usize>> {
    let text = source.get(attribute.clone())?;
    let equals = text.find('=')?;
    let quote = equals + 1 + text[equals + 1..].find(['"', '\''])?;
    let closing = text.as_bytes()[text.len() - 1];
    (closing == text.as_bytes()[quote] && quote < text.len() - 1)
        .then(|| attribute.start + quote + 1..attribute.end - 1)
}

fn shorten(href: &str) -> String {
    const LIMIT: usize = 80;
    if href.chars().count() <= LIMIT {
        href.to_owned()
    } else {
        format!("{}…", href.chars().take(LIMIT).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fit_to_content_grows_the_canvas_around_the_drawing() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"><rect x="-20" y="10" width="40" height="20"/></svg>"#;
        let fitted = fit_to_content(svg).expect("drawing leaves the canvas");
        let tree = resvg::usvg::Tree::from_str(&fitted, &crate::svg::options()).expect("valid svg");
        assert!((tree.size().width() - 40.0).abs() < 0.01, "{fitted}");
        assert!((tree.size().height() - 20.0).abs() < 0.01, "{fitted}");
        assert!(fit_to_content(&fitted).is_none());
        let inside = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#;
        assert!(fit_to_content(inside).is_none());
    }

    #[test]
    fn clip_to_canvas_hides_what_lies_beyond_the_canvas() {
        // Page 100×50 mm; one rectangle inside, one at x = 150 outside.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="10" y="10" width="20" height="20" fill="none" stroke="red"/><rect id="draussen" x="150" y="10" width="20" height="20" fill="none" stroke="red"/></svg>"#;
        let clipped = clip_to_canvas(svg).expect("drawing leaves the canvas");
        // Same objects, same numbers: the clip is no object of its own.
        assert_eq!(
            crate::selection::objects(&clipped).unwrap().len(),
            crate::selection::objects(svg).unwrap().len()
        );
        // Nothing beyond the canvas any more, so asking again changes nothing.
        assert!(clip_to_canvas(&clipped).is_none(), "{clipped}");
        assert!(fit_to_content(&clipped).is_none(), "{clipped}");
        let tree = resvg::usvg::Tree::from_str(&clipped, &crate::svg::options()).unwrap();
        let visible = crate::svg::visible_stroke_bounds(tree.root()).unwrap();
        let canvas = tree.size();
        assert!(visible.right() <= canvas.width() + 0.01, "{visible:?}");
        let inside = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#;
        assert!(clip_to_canvas(inside).is_none());
        assert!(has_canvas_clip(&clipped) && !has_canvas_clip(svg));
    }

    #[test]
    fn clipping_and_fitting_follow_preserve_aspect_ratio() {
        // Page 200×100 px showing a 100×100 viewBox; the square at x = 150
        // (user units) lies beyond the page in every case, the one at the
        // origin on it. Follow-up audit 1.0.4, N16.
        for ratio in [
            "none",
            "xMinYMin meet",
            "xMaxYMax meet",
            "xMidYMid slice",
            "xMinYMax slice",
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 100 100" preserveAspectRatio="{ratio}"><rect x="40" y="40" width="20" height="20" fill="none" stroke="red"/><rect x="450" y="40" width="20" height="20" fill="none" stroke="red"/></svg>"#
            );
            let page = |source: &str| {
                let tree = resvg::usvg::Tree::from_str(source, &crate::svg::options()).unwrap();
                let bounds = crate::svg::visible_stroke_bounds(tree.root()).unwrap();
                (bounds, tree.size())
            };
            // Where the inner square is drawn on the page.
            let only = svg.replace(r#"<rect x="450""#, r#"<rect display="none" x="450""#);
            let (shown, _) = page(&only);
            let clipped = clip_to_canvas(&svg).unwrap_or_else(|| panic!("{ratio}"));
            let (visible, canvas) = page(&clipped);
            assert!(
                visible.right() <= canvas.width() + 1.5,
                "{ratio}: {visible:?}"
            );
            // With `slice` the inner square itself reaches past the page
            // and ends at the clip (half the stroke plus half a pixel).
            for (a, b) in [
                (visible.left(), shown.left().max(-1.5)),
                (visible.top(), shown.top().max(-1.5)),
                (visible.bottom(), shown.bottom().min(canvas.height() + 1.5)),
            ] {
                assert!((a - b).abs() < 0.01, "{ratio}: {visible:?} {shown:?}");
            }
            // Fitting keeps the scale: the inner square stays as large.
            let fitted = fit_to_content(&svg).unwrap_or_else(|| panic!("{ratio}"));
            assert!(fit_to_content(&fitted).is_none(), "{ratio}");
            let hidden = fitted.replace(r#"<rect x="450""#, r#"<rect display="none" x="450""#);
            let tree = resvg::usvg::Tree::from_str(&hidden, &crate::svg::options()).unwrap();
            let inner = tree.root().abs_bounding_box();
            let before = {
                let tree = resvg::usvg::Tree::from_str(&only, &crate::svg::options()).unwrap();
                tree.root().abs_bounding_box()
            };
            assert!((inner.width() - before.width()).abs() < 0.01, "{ratio}");
            assert!((inner.height() - before.height()).abs() < 0.01, "{ratio}");
        }
    }

    use super::*;
    use resvg::tiny_skia;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("visicut-svg-import-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn red_png() -> Vec<u8> {
        let mut pixmap = tiny_skia::Pixmap::new(4, 4).unwrap();
        pixmap.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        pixmap.encode_png().unwrap()
    }

    fn png_uri() -> String {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(red_png())
        )
    }

    fn svg(image_attributes: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10mm" height="10mm" viewBox="0 0 10 10">
  <rect width="1" height="1" fill="blue"/>
  <image x="0" y="0" width="10" height="10" {image_attributes}/>
</svg>"#
        )
    }

    fn file_url(path: &Path) -> String {
        // Inkscape writes file:///C:/…, not the verbatim form of `canonicalize`.
        let text = path.to_string_lossy();
        let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
        let text = text.replace('\\', "/");
        let text = if text.starts_with('/') {
            text
        } else {
            format!("/{text}")
        };
        format!("file://{}", text.replace(' ', "%20"))
    }

    #[test]
    fn embeds_relative_path_and_keeps_rest_identical() {
        let dir = TempDir::new("relative");
        std::fs::create_dir_all(dir.0.join("img")).unwrap();
        std::fs::write(dir.0.join("img/red.png"), red_png()).unwrap();
        let source = svg(r#"href="img/red.png""#);
        let result = embed_external_images(&source, &dir.0);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(
            result.svg,
            source.replace("img/red.png", &png_uri()),
            "only the attribute value may change"
        );
    }

    #[test]
    fn embeds_parent_directory_path() {
        let dir = TempDir::new("parent");
        std::fs::create_dir_all(dir.0.join("svg")).unwrap();
        std::fs::write(dir.0.join("red.png"), red_png()).unwrap();
        let source = svg(r#"href="../red.png""#);
        let result = embed_external_images(&source, &dir.0.join("svg"));
        assert!(result.svg.contains(&png_uri()));
        // Outside the drawing's folder: embedded, but not silently.
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(result.warnings[0].contains("nicht im Ordner der Zeichnung"));
        assert!(result.warnings[0].contains("red.png"));
        // The same file twice is reported once.
        let twice = source.replace(
            "<rect",
            r#"<image width="1" height="1" href="../red.png"/><rect"#,
        );
        assert_eq!(
            embed_external_images(&twice, &dir.0.join("svg"))
                .warnings
                .len(),
            1
        );
    }

    #[test]
    fn network_paths_are_never_opened() {
        let dir = TempDir::new("network");
        for href in [
            r"\\attacker.example\share\red.png",
            "//attacker.example/share/red.png",
            r"\\?\UNC\attacker.example\share\red.png",
            "%5C%5Cattacker.example%5Cshare%5Cred.png",
            "file://attacker.example/share/red.png",
            "file:////attacker.example/share/red.png",
        ] {
            let source = svg(&format!(r#"href="{href}""#));
            let result = embed_external_images(&source, &dir.0);
            assert_eq!(result.svg, source, "{href}");
            assert_eq!(result.warnings.len(), 1, "{href}: {:?}", result.warnings);
        }
        assert!(is_network_path(Path::new(r"\\server\share")));
        assert!(is_network_path(Path::new("//server/share")));
        assert!(!is_network_path(Path::new("/home/user/red.png")));
        assert!(!is_network_path(Path::new("img/red.png")));
        // What `canonicalize` returns on Windows is a local path.
        assert!(!is_network_path(Path::new(r"\\?\C:\Users\a\red.png")));
        assert!(!is_network_path(Path::new(r"\\?\C:")));
        assert!(is_drawing_folder(Path::new(r"\\?\C:\Users\a")));
        assert!(is_network_path(Path::new(r"\\?\UNC\server\share")));
        assert!(is_network_path(Path::new(r"\\?\C:evil")));
        assert!(is_network_path(Path::new(r"\\.\C:\x")));
        assert!(is_network_path(Path::new("//?/C:/x")));
        assert!(is_network_path(Path::new(r"\\?\Volume{1}\x")));
        // NT object paths (audit 1.0.3, H1) and anything else rooted in a
        // backslash.
        assert!(is_network_path(Path::new(r"\??\UNC\server\share\a.svg")));
        assert!(!is_drawing_folder(Path::new(r"\??\UNC\server\share")));
        assert!(is_network_path(Path::new(r"\??\C:\x")));
        assert!(is_network_path(Path::new(r"\Device\Mup\server\s")));
        assert!(is_network_path(Path::new(r"/\server\s")));
        // A sodipodi:absref on another computer is not tried either.
        let source = svg(r#"href="missing.png" sodipodi:absref="//attacker.example/s/red.png""#)
            .replace(
                "<svg ",
                r#"<svg xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" "#,
            );
        let result = embed_external_images(&source, &dir.0);
        assert!(result.warnings[0].contains("nicht gefunden"));
    }

    #[test]
    fn folder_from_a_project_file_is_neither_network_nor_root() {
        // `Parametric.base_dir` comes from the `.vcr` file.
        let dir = TempDir::new("base-dir");
        std::fs::write(dir.0.join("red.png"), red_png()).unwrap();
        let file = std::fs::canonicalize(dir.0.join("red.png")).unwrap();
        let source = svg(r#"href="red.png""#);
        for network in [r"\\attacker.example\s", "//attacker.example/s"] {
            let result = embed_external_images(&source, Path::new(network));
            assert_eq!(result.svg, source, "{network}");
            assert!(result.warnings[0].contains("nicht gefunden"), "{network}");
        }
        // A drive or file system root is not the folder of the drawing:
        // relative links are not resolved from it ...
        let root = file.ancestors().last().unwrap();
        let relative = file.strip_prefix(root).unwrap();
        let source = svg(&format!(r#"href="{}""#, relative.display()));
        let result = embed_external_images(&source, root);
        assert_eq!(result.svg, source);
        // ... and absolute links below it are embedded with the warning.
        let source = svg(&format!(r#"href="{}""#, file_url(&file)));
        let result = embed_external_images(&source, root);
        assert!(result.svg.contains(&png_uri()));
        assert!(result.warnings[0].contains("nicht im Ordner der Zeichnung"));
    }

    #[test]
    fn deeply_nested_files_are_refused_before_parsing() {
        let dir = TempDir::new("deep");
        let path = dir.0.join("deep.svg");
        let depth = 100_000;
        let deep = format!("<svg>{}{}</svg>", "<g>".repeat(depth), "</g>".repeat(depth));
        std::fs::write(&path, &deep).unwrap();
        let error = read_svg_file(&path).err().expect("refused");
        assert!(
            matches!(error, SvgImportError::Svg(crate::svg::SvgError::TooDeep)),
            "{error}"
        );
        assert_eq!(embed_external_images(&deep, &dir.0).svg, deep);
        assert!(fit_to_content(&deep).is_none());
    }

    #[test]
    fn other_archives_are_not_embedded_as_compressed_svg() {
        let dir = TempDir::new("gzip");
        std::fs::write(dir.0.join("backup.tar.gz"), [0x1F, 0x8B, 8, 0, 0, 0]).unwrap();
        let source = svg(r#"href="backup.tar.gz""#);
        let result = embed_external_images(&source, &dir.0);
        assert_eq!(result.svg, source);
        assert!(result.warnings[0].contains("Format"));
    }

    #[test]
    fn embeds_percent_encoded_file_url() {
        let dir = TempDir::new("file url");
        let image = dir.0.join("my red.png");
        std::fs::write(&image, red_png()).unwrap();
        let url = file_url(&image);
        assert!(url.contains("%20"));
        let source = svg(&format!(r#"xlink:href="{url}""#));
        let result = embed_external_images(&source, &dir.0);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(result.svg, source.replace(&url, &png_uri()));
    }

    #[test]
    fn embeds_xlink_href_with_single_quotes() {
        let dir = TempDir::new("xlink");
        std::fs::write(dir.0.join("red.png"), red_png()).unwrap();
        let source = svg("xlink:href = 'red.png'");
        let result = embed_external_images(&source, &dir.0);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert!(
            result
                .svg
                .contains(&format!("xlink:href = '{}'", png_uri()))
        );
    }

    #[test]
    fn decodes_entity_escaped_attribute_values() {
        let dir = TempDir::new("entity");
        std::fs::write(dir.0.join("a&b.png"), red_png()).unwrap();
        let source = svg(r#"href="a&amp;b&#46;png""#);
        let result = embed_external_images(&source, &dir.0);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(result.svg, source.replace("a&amp;b&#46;png", &png_uri()));
    }

    #[test]
    fn missing_file_is_reported_without_failing() {
        let dir = TempDir::new("missing");
        let source = svg(r#"href="missing.png""#);
        let result = embed_external_images(&source, &dir.0);
        assert_eq!(result.svg, source);
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0].contains("missing.png"));
        assert!(result.warnings[0].contains("nicht gefunden"));
    }

    #[test]
    fn network_and_embedded_images_stay_untouched() {
        let dir = TempDir::new("untouched");
        let remote = svg(r#"href="https://example.com/red.png""#);
        let result = embed_external_images(&remote, &dir.0);
        assert_eq!(result.svg, remote);
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0].contains("Netz"));

        let embedded = svg(&format!(r#"href="{}""#, png_uri()));
        let result = embed_external_images(&embedded, &dir.0);
        assert_eq!(result.svg, embedded);
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn rejects_unsupported_formats_and_oversized_images() {
        let dir = TempDir::new("formats");
        std::fs::write(dir.0.join("notes.txt"), "plain text").unwrap();
        let source = svg(r#"href="notes.txt""#);
        let result = embed_external_images(&source, &dir.0);
        assert_eq!(result.svg, source);
        assert!(result.warnings[0].contains("Format"));

        let big = std::fs::File::create(dir.0.join("big.png")).unwrap();
        big.set_len(MAX_IMAGE_BYTES + 1).unwrap();
        let source = svg(r#"href="big.png""#);
        let result = embed_external_images(&source, &dir.0);
        assert_eq!(result.svg, source);
        assert!(result.warnings[0].contains("10 MB"));
    }

    #[test]
    fn many_spellings_of_one_large_image_stay_within_the_limit() {
        let dir = TempDir::new("spellings");
        std::fs::create_dir(dir.0.join("sub")).unwrap();
        // 6 MB: two copies fit into 20 MB, a third does not.
        let mut big = red_png();
        big.resize(6 * 1024 * 1024, 0);
        std::fs::write(dir.0.join("big.png"), &big).unwrap();
        let images: String = (0..200)
            .map(|i| {
                let href = match i % 3 {
                    0 => "big.png".to_string(),
                    1 => format!("sub/{}../big.png", "../sub/".repeat(i % 7)),
                    _ => "./big.png".to_string(),
                };
                format!(r#"<image width="1" height="1" href="{href}"/>"#)
            })
            .collect();
        let source = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{images}</svg>"#);
        let result = embed_external_images(&source, &dir.0);
        assert!(result.svg.len() <= MAX_SVG_BYTES);
        assert_eq!(result.svg.matches("data:image/png").count(), 2);
        let too_large = result.warnings.iter().filter(|w| w.contains("20 MB"));
        assert_eq!(too_large.count(), 198);

        // A small document cannot make the import look up files endlessly.
        let images = r#"<image width="1" height="1" href="missing.png"/>"#.repeat(5000);
        let source = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{images}</svg>"#);
        let result = embed_external_images(&source, &dir.0);
        assert_eq!(result.warnings.len(), MAX_IMAGE_REFERENCES + 1);
        assert!(result.warnings.last().unwrap().contains("1000"));
    }

    #[test]
    fn recognises_resvg_formats() {
        assert_eq!(mime_type(&red_png(), false), Some("image/png"));
        assert_eq!(
            mime_type(&[0xFF, 0xD8, 0xFF, 0xE0], false),
            Some("image/jpeg")
        );
        assert_eq!(mime_type(b"GIF89a....", false), Some("image/gif"));
        assert_eq!(
            mime_type(b"RIFF\0\0\0\0WEBPVP8 ", false),
            Some("image/webp")
        );
        assert_eq!(
            mime_type(b"\xEF\xBB\xBF<?xml version=\"1.0\"?>\n<svg/>", false),
            Some("image/svg+xml")
        );
        assert_eq!(mime_type(b"hello", false), None);
        assert_eq!(mime_type(&[0x1F, 0x8B, 8, 0], false), None);
        assert_eq!(mime_type(&[0x1F, 0x8B, 8, 0], true), Some("image/svg+xml"));
    }

    #[test]
    fn inlined_external_png_renders() {
        let dir = TempDir::new("render");
        std::fs::write(dir.0.join("red.png"), red_png()).unwrap();
        let path = dir.0.join("art.svg");
        // Only the image is drawn, so visible pixels must come from it.
        std::fs::write(
            &path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10"><image width="10" height="10" href="red.png"/></svg>"#,
        )
        .unwrap();
        let before = crate::svg::render(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(before.pixmap.pixels().iter().all(|p| p.alpha() == 0));
        let imported = read_svg_file(&path).unwrap();
        assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
        let after = crate::svg::render(&imported.svg).unwrap();
        assert!(
            after
                .pixmap
                .pixels()
                .iter()
                .any(|p| p.alpha() > 0 && p.red() > 200 && p.green() < 50)
        );
    }
}
