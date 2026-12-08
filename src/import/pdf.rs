//! PDF, EPS and PostScript import.
//!
//! PDF pages are interpreted by the pure-Rust `hayro` stack and written as SVG
//! by `hayro-svg`: paths stay vector paths with their fill and stroke colours
//! and widths, text becomes glyph outlines and raster images are embedded as
//! PNG `data:` URIs. Java VisiCut has no PDF importer; this follows its EPS
//! importer instead and maps 1 pt to 25.4 / 72 mm.
//!
//! EPS and PS files are read by the built-in PostScript interpreter in `eps`,
//! which covers paths, colours and loops. Text, images, fonts and other
//! operators fall back to Ghostscript (if installed), which converts the file
//! to PDF that is then imported like a PDF. `-dEPSCrop` makes the page match
//! the EPS BoundingBox.
mod ghostscript;

use super::{ImportError, Imported, eps};
use crate::{i18n::tr, tr};
use hayro_svg::hayro_interpret::{InterpreterSettings, InterpreterWarning};
use hayro_svg::hayro_syntax::{LoadPdfError, Pdf, PdfData};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

/// Millimetres per PostScript point.
const MM_PER_PT: f32 = 25.4 / 72.0;
/// Width given to PDF zero-width strokes ("thinnest line the device can
/// render"), which SVG would not draw at all.
const HAIRLINE_MM: f32 = 0.1;

/// Largest edge of a page preview in pixels.
const PREVIEW_PIXELS: f32 = 180.0;

/// Page chosen per PDF file (0-based). Kept for the session, so reloading a
/// part reads the same page again.
static CHOSEN_PAGES: LazyLock<Mutex<HashMap<PathBuf, usize>>> = LazyLock::new(Default::default);

/// Imports page `page` (0-based) of the PDF at `path` from now on.
pub fn choose_pdf_page(path: &Path, page: usize) {
    if let Ok(mut chosen) = CHOSEN_PAGES.lock() {
        chosen.insert(path.to_owned(), page);
    }
}

fn chosen_page(path: &Path) -> Option<usize> {
    CHOSEN_PAGES
        .lock()
        .ok()
        .and_then(|chosen| chosen.get(path).copied())
}

/// Whether `path` is imported as a PDF (and may have several pages).
pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Pages with a preview; further pages are offered without one.
pub const MAX_PREVIEWS: usize = 100;
/// Pages whose previews are drawn in one worker process. A page that ends
/// the worker (memory, time) only costs the previews of its batch, which
/// are then drawn one by one.
pub const PREVIEW_BATCH: usize = 8;
/// Time for one batch of previews and for one single preview.
const PREVIEW_TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);
/// Largest PNG accepted from the worker (a 180 px preview is far smaller).
pub const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;

/// Size of one PDF page in millimetres; always finite and positive.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PdfPageSize {
    pub width_mm: f32,
    pub height_mm: f32,
}

impl PdfPageSize {
    /// Values a broken file may give (NaN, infinite, zero, negative,
    /// absurdly large) become A4.
    fn sanitized(self) -> Self {
        const LIMIT_MM: f32 = 100_000.0;
        let valid = |mm: f32| mm.is_finite() && mm > 0.0 && mm < LIMIT_MM;
        if valid(self.width_mm) && valid(self.height_mm) {
            self
        } else {
            Self {
                width_mm: 210.0,
                height_mm: 297.0,
            }
        }
    }
}

/// A PDF file read for choosing a page: its pages' sizes come at once,
/// previews in batches ([`PdfPages::previews`]). Everything that interprets
/// the file runs in the import worker.
pub struct PdfPages {
    data: Vec<u8>,
    pub sizes: Vec<PdfPageSize>,
}

impl PdfPages {
    pub fn open(path: &Path) -> Result<Self, ImportError> {
        use super::worker::{Job, Output};
        if std::fs::metadata(path)?.len() > super::MAX_FILE_BYTES {
            return Err(ImportError::FileTooLarge);
        }
        let data = std::fs::read(path).map_err(ImportError::PdfUnreadable)?;
        check_pdf_header(&data)?;
        match Job::pdf_page_sizes(&data).run(super::worker::PDF_TIME_LIMIT)? {
            Output::PageSizes(sizes) => Ok(Self {
                data,
                sizes: sizes.into_iter().map(PdfPageSize::sanitized).collect(),
            }),
            _ => Err(ImportError::WorkerAborted),
        }
    }

    /// Previews (PNG, white background, longest edge [`PREVIEW_PIXELS`]) of
    /// the pages `first..first + count`; `None` for a page that could not
    /// be drawn within the worker's memory and time. Never fails as a
    /// whole: a batch that ends the worker is drawn again page by page.
    pub fn previews(&self, first: usize, count: usize) -> Vec<Option<Vec<u8>>> {
        let count = count.min(self.sizes.len().saturating_sub(first));
        match self.run_previews(first, count) {
            Some(batch) => batch,
            None if count > 1 => (first..first + count)
                .map(|page| {
                    self.run_previews(page, 1)
                        .and_then(|mut one| one.pop().flatten())
                })
                .collect(),
            None => vec![None; count],
        }
    }

    fn run_previews(&self, first: usize, count: usize) -> Option<Vec<Option<Vec<u8>>>> {
        use super::worker::{Job, Output};
        match Job::pdf_previews(&self.data, first, count).run(PREVIEW_TIME_LIMIT) {
            Ok(Output::Previews(previews)) if previews.len() == count => Some(
                previews
                    .into_iter()
                    .map(|png| png.filter(|png| png.len() <= MAX_PREVIEW_BYTES))
                    .collect(),
            ),
            _ => None,
        }
    }
}

/// Page sizes (as [`PdfPageSize`], possibly invalid) in this process.
pub(super) fn page_sizes_here(data: Vec<u8>) -> Result<Vec<PdfPageSize>, ImportError> {
    std::panic::catch_unwind(move || {
        let pdf = open(data)?;
        Ok(pdf
            .pages()
            .iter()
            .map(|page| {
                let (width_pt, height_pt) = page.render_dimensions();
                PdfPageSize {
                    width_mm: width_pt * MM_PER_PT,
                    height_mm: height_pt * MM_PER_PT,
                }
            })
            .collect())
    })
    .unwrap_or_else(|_| Err(ImportError::PdfDamaged))
}

/// Previews of pages `first..first + count` in this process.
pub(super) fn previews_here(
    data: Vec<u8>,
    first: usize,
    count: usize,
) -> Result<Vec<Option<Vec<u8>>>, ImportError> {
    let pdf = open(data)?;
    let pages = pdf.pages();
    let cache = hayro_svg::RenderCache::new();
    let settings = InterpreterSettings::default();
    Ok((first..first.saturating_add(count))
        .map(|index| {
            let page = pages.get(index)?;
            // A panic costs only this page's preview.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (width_pt, height_pt) = page.render_dimensions();
                let svg = hayro_svg::convert(page, &cache, &settings, &Default::default());
                if svg.len() > crate::svg_import::MAX_SVG_BYTES {
                    return None;
                }
                let svg = postprocess(&svg, width_pt, height_pt).ok()?;
                preview_png(&svg)
            }))
            .ok()
            .flatten()
        })
        .collect())
}

/// Draws a converted page small on white.
fn preview_png(svg: &str) -> Option<Vec<u8>> {
    use resvg::tiny_skia;
    if crate::svg::check_before_parsing(svg).is_err() {
        return None;
    }
    let tree = resvg::usvg::Tree::from_str(svg, &crate::svg::options()).ok()?;
    let size = tree.size();
    let scale = PREVIEW_PIXELS / size.width().max(size.height());
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().ok()
}

pub fn read_pdf(path: &Path) -> Result<Imported, ImportError> {
    let data = std::fs::read(path).map_err(ImportError::PdfUnreadable)?;
    convert_page(data, chosen_page(path))
}

/// Reads an EPS or PS file. If the built-in interpreter cannot handle it, the
/// file goes to Ghostscript; without Ghostscript the message names the
/// operator that stopped the interpreter.
pub fn read_postscript(path: &Path) -> Result<Imported, ImportError> {
    read_postscript_with(path)
}

/// Whether PostScript the own interpreter cannot read may go to
/// Ghostscript. The application asks for it in its settings; the library
/// (tests, tools) allows it.
static GHOSTSCRIPT_FOR_POSTSCRIPT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

pub fn allow_ghostscript_for_postscript(allowed: bool) {
    GHOSTSCRIPT_FOR_POSTSCRIPT.store(allowed, std::sync::atomic::Ordering::Relaxed);
}

fn read_postscript_with(path: &Path) -> Result<Imported, ImportError> {
    let data = std::fs::read(path).map_err(ImportError::PostScriptUnreadable)?;
    match eps::interpret(&data) {
        Ok(imported) => Ok(Imported {
            svg: group_drawing(imported.svg),
            ..imported
        }),
        Err(reason) => {
            // Ghostscript had ways around -dSAFER (CVE-2023-36664,
            // CVE-2024-29510): only with the user's consent.
            if !GHOSTSCRIPT_FOR_POSTSCRIPT.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(ImportError::GhostscriptNotAllowed(reason));
            }
            if ghostscript::find().is_none() {
                return Err(ImportError::NeedsGhostscript(reason));
            }
            convert(ghostscript::to_pdf(path)?)
        }
    }
}

fn check_pdf_header(data: &[u8]) -> Result<(), ImportError> {
    if !data.starts_with(b"%PDF") && !data.windows(5).take(1024).any(|w| w == b"%PDF-") {
        return Err(ImportError::NotPdf);
    }
    Ok(())
}

fn open(data: Vec<u8>) -> Result<Pdf, ImportError> {
    Pdf::new(PdfData::from(data)).map_err(|e| match e {
        LoadPdfError::Decryption(_) => ImportError::PdfEncrypted,
        LoadPdfError::Invalid => ImportError::PdfDamaged,
    })
}

/// Converts the first page of a PDF document (see [`convert_page`]).
fn convert(data: Vec<u8>) -> Result<Imported, ImportError> {
    convert_page(data, None)
}

/// Converts the chosen page (0-based; the first page if none was chosen or
/// there is no such page) of a PDF document into an SVG sized in millimetres, in the import
/// worker: hayro inflates streams without a size limit.
fn convert_page(data: Vec<u8>, page: Option<usize>) -> Result<Imported, ImportError> {
    use super::worker::{Job, Output};
    check_pdf_header(&data)?;
    match Job::pdf(&data, page).run(super::worker::PDF_TIME_LIMIT)? {
        // The helper process's drawing is checked like any other.
        Output::Drawn { svg, .. } if crate::svg::check_before_parsing(&svg).is_err() => {
            Err(ImportError::PdfDamaged)
        }
        Output::Drawn { svg, warnings } => Ok(Imported {
            svg,
            warnings,
            ..Default::default()
        }),
        _ => Err(ImportError::WorkerAborted),
    }
}

/// [`convert`] in this process.
pub(super) fn convert_here(data: Vec<u8>, page: Option<usize>) -> Result<Imported, ImportError> {
    // hayro does not use unsafe code but may still panic on malformed input;
    // a broken file must not take the whole application down.
    std::panic::catch_unwind(move || convert_unchecked(data, page))
        .unwrap_or_else(|_| Err(ImportError::PdfDamaged))
}

fn convert_unchecked(data: Vec<u8>, chosen: Option<usize>) -> Result<Imported, ImportError> {
    let pdf = open(data)?;
    let pages = pdf.pages();
    let index = chosen.filter(|&i| i < pages.len()).unwrap_or(0);
    let page = pages.get(index).ok_or(ImportError::PdfWithoutPages)?;

    let problems = Arc::new(Mutex::new(Vec::new()));
    let sink = problems.clone();
    let settings = InterpreterSettings {
        warning_sink: Arc::new(move |warning| {
            if let Ok(mut list) = sink.lock() {
                list.push(warning);
            }
        }),
        ..Default::default()
    };
    let cache = hayro_svg::RenderCache::new();
    let svg = hayro_svg::convert(page, &cache, &settings, &Default::default());

    let (width_pt, height_pt) = page.render_dimensions();
    let svg = postprocess(&svg, width_pt, height_pt)?;
    let svg = group_drawing(crop_to_content(svg, width_pt, height_pt));
    if svg.len() > crate::svg_import::MAX_SVG_BYTES {
        return Err(ImportError::PdfTooComplex);
    }

    let mut warnings = Vec::new();
    // No note when the user chose this page themselves.
    if pages.len() > 1 && chosen != Some(index) {
        warnings.push(tr!(
            "PDF enthält {count} Seiten; Seite {page} wurde importiert",
            count = pages.len(),
            page = index + 1
        ));
    }
    let problems = problems.lock().map(|list| list.clone()).unwrap_or_default();
    if problems
        .iter()
        .any(|p| matches!(p, InterpreterWarning::UnsupportedFont))
    {
        warnings
            .push(tr("PDF enthält eine nicht unterstützte Schrift; Text fehlt eventuell").into());
    }
    if problems
        .iter()
        .any(|p| matches!(p, InterpreterWarning::ImageDecodeFailure))
    {
        warnings.push(tr("Ein Bild im PDF konnte nicht dekodiert werden und fehlt").into());
    }
    // Clip paths are cut as the intersection of the outlines (see
    // `geometry::contours`); masks cannot be cut.
    if svg.contains("mask=\"url(") {
        warnings.push(
            tr(
                "PDF enthält Masken; Masken lassen sich nicht schneiden, zum Schneiden \
                vorher in echte Pfade umwandeln",
            )
            .into(),
        );
    }
    Ok(Imported {
        svg,
        warnings,
        ..Default::default()
    })
}

/// Puts the whole drawing into one group: a PDF page or EPS file is one
/// drawing, so nesting places it as one part instead of scattering its
/// paths. Objects for assignments and rules stay the individual paths.
fn group_drawing(svg: String) -> String {
    let Ok(document) = roxmltree::Document::parse(&svg) else {
        return svg;
    };
    let root = document.root_element();
    let range = root.range();
    let (Some(start), Some(end)) = (
        svg[range.clone()].find('>').map(|i| range.start + i + 1),
        svg[range.clone()].rfind("</svg>").map(|i| range.start + i),
    ) else {
        return svg;
    };
    if start > end {
        return svg;
    }
    format!(
        "{}<g>{}</g>{}",
        &svg[..start],
        &svg[start..end],
        &svg[end..]
    )
}

/// Start tag of the root element as written by `postprocess`.
fn root_tag(x_pt: f32, y_pt: f32, width_pt: f32, height_pt: f32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{}mm\" height=\"{}mm\" viewBox=\"{x_pt} {y_pt} {width_pt} {height_pt}\">",
        width_pt * MM_PER_PT,
        height_pt * MM_PER_PT,
    )
}

/// Trims the page to the visible content (with stroke width) at unchanged
/// scale. A PDF page is the whole artboard, e.g. A4 from Illustrator; as
/// motif frame it would put the drawing somewhere on a large empty sheet.
/// Content outside the page is invisible in the PDF and stays cut off.
fn crop_to_content(svg: String, width_pt: f32, height_pt: f32) -> String {
    let Ok(tree) = resvg::usvg::Tree::from_str(&svg, &crate::svg::options()) else {
        return svg;
    };
    if !tree.root().has_children() {
        return svg;
    }
    let bounds = tree.root().abs_stroke_bounding_box();
    let size = tree.size();
    // Canvas pixels to points; the viewBox maps the page uniformly.
    let (sx, sy) = (width_pt / size.width(), height_pt / size.height());
    let left = (bounds.left() * sx).clamp(0.0, width_pt);
    let top = (bounds.top() * sy).clamp(0.0, height_pt);
    let right = (bounds.right() * sx).clamp(0.0, width_pt);
    let bottom = (bounds.bottom() * sy).clamp(0.0, height_pt);
    if right - left <= 0.0 || bottom - top <= 0.0 {
        return svg;
    }
    let page = root_tag(0.0, 0.0, width_pt, height_pt);
    let content = root_tag(left, top, right - left, bottom - top);
    svg.replacen(&page, &content, 1)
}

/// Gives the SVG its physical size and makes zero-width strokes visible.
///
/// hayro-svg writes the page size in points as unitless width/height, which
/// SVG reads as CSS pixels; the root start tag is therefore rewritten with
/// millimetres while the viewBox stays in points.
fn postprocess(svg: &str, width_pt: f32, height_pt: f32) -> Result<String, ImportError> {
    let document = roxmltree::Document::parse(svg).map_err(ImportError::PdfConversion)?;
    let root = document.root_element();
    let body_start = svg[root.range()]
        .find('>')
        .map(|i| root.range().start + i + 1)
        .ok_or(ImportError::PdfConversionFailed)?;
    let mut out = String::with_capacity(svg.len() + 128);
    out.push_str(&root_tag(0.0, 0.0, width_pt, height_pt));

    let mut copied = body_start;
    for node in document.descendants().filter(|n| n.is_element()) {
        let zero = node
            .attribute("stroke-width")
            .and_then(|w| w.parse::<f32>().ok())
            .is_some_and(|w| w <= 0.0);
        if !zero {
            continue;
        }
        let range = node.range();
        let Some(offset) = svg[range.clone()].find("stroke-width=\"") else {
            continue;
        };
        let value_start = range.start + offset + "stroke-width=\"".len();
        let Some(value_len) = svg[value_start..].find('"') else {
            continue;
        };
        let scale = node.attribute("transform").map_or(1.0, transform_scale);
        let width = HAIRLINE_MM / MM_PER_PT / scale.max(f32::EPSILON);
        out.push_str(&svg[copied..value_start]);
        out.push_str(&width.to_string());
        copied = value_start + value_len;
    }
    out.push_str(&svg[copied..]);
    Ok(out)
}

/// Mean scale factor of a transform written by hayro-svg (`scale`,
/// `translate` or `matrix`).
fn transform_scale(transform: &str) -> f32 {
    let numbers: Vec<f32> = transform
        .split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | 'E')))
        .filter_map(|n| n.parse().ok())
        .collect();
    let scale = if transform.starts_with("matrix") && numbers.len() == 6 {
        (numbers[0] * numbers[3] - numbers[1] * numbers[2])
            .abs()
            .sqrt()
    } else if transform.starts_with("scale") && !numbers.is_empty() {
        let sy = numbers.get(1).copied().unwrap_or(numbers[0]);
        (numbers[0] * sy).abs().sqrt()
    } else {
        1.0
    };
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests;
