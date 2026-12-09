//! Rückfrage beim Import mehrseitiger PDF-Dateien: Welche Seite soll
//! importiert werden? Zeigt jede Seite als kleine Vorschau.
//!
//! Alles, was die Datei auswertet, läuft im Import-Worker. Erst kommen die
//! Seitengrößen, dann die Vorschauen in Paketen; eine Seite, die den Worker
//! zum Absturz bringt, verliert nur ihre eigene Vorschau. Hier wird nur das
//! fertige, kleine PNG gelesen, nach Prüfung seiner Größe.
use crate::form;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use visicut_core::i18n::tr;
use visicut_core::import::{self, PdfPageSize, PdfPages};
use visicut_core::tr;

/// Größe einer Seitenkachel im Dialog.
const CARD: Vec2 = Vec2::new(140.0, 172.0);
/// Fläche für die Vorschau in der Kachel.
const THUMB: f32 = 120.0;
/// Größte Kantenlänge einer angenommenen Vorschau in Pixeln.
const MAX_PREVIEW_EDGE: usize = 512;
/// Erst nach dieser Wartezeit zeigt ein Dialog das Lesen der Seiten.
const DELAY: std::time::Duration = std::time::Duration::from_millis(300);

/// Nachricht des Lese-Threads einer Datei.
enum Event {
    /// Seitengrößen; bei einem Fehler meldet der Import selbst.
    Sizes(Option<Vec<PdfPageSize>>),
    Preview(usize, Option<Vec<u8>>),
}

enum Preview {
    Loading,
    Missing,
    Ready(egui::TextureHandle),
}

/// Die Datei, nach deren Seite gerade gefragt wird.
struct Current {
    path: PathBuf,
    events: Receiver<Event>,
    started: std::time::Instant,
    sizes: Option<Vec<PdfPageSize>>,
    previews: Vec<Preview>,
    selected: usize,
}

/// PDF-Dateien, deren Seite noch gewählt wird, und der Import, der danach
/// weiterläuft (`then`).
pub struct PageChoice<T> {
    pub then: T,
    queue: VecDeque<PathBuf>,
    current: Option<Current>,
}

pub enum Answer {
    /// Dialog bleibt offen.
    Open,
    Cancel,
    /// Für alle Dateien ist eine Seite gewählt ([`import::choose_pdf_page`]).
    Done,
}

impl<T> PageChoice<T> {
    pub fn new(pdfs: Vec<PathBuf>, then: T) -> Self {
        Self {
            then,
            queue: pdfs.into(),
            current: None,
        }
    }

    /// Werden die Seiten oder Vorschauen noch gelesen?
    #[cfg(feature = "screenshot")]
    pub fn probing(&self) -> bool {
        self.current.is_none() && !self.queue.is_empty()
            || self.current.as_ref().is_some_and(|current| {
                current.sizes.is_none()
                    || current
                        .previews
                        .iter()
                        .any(|preview| matches!(preview, Preview::Loading))
            })
    }

    /// Zeigt den Dialog: während des Lesens der Seitengrößen mit
    /// Wartesymbol, danach die Seiten der aktuellen Datei.
    pub fn show(&mut self, ctx: &egui::Context) -> Answer {
        loop {
            let current = match self.current.as_mut() {
                Some(current) => current,
                None => {
                    let Some(path) = self.queue.pop_front() else {
                        return Answer::Done;
                    };
                    // Ohne Thread wird die Datei eben ohne Rückfrage gelesen.
                    let Ok(current) = start(ctx, path) else {
                        continue;
                    };
                    self.current.insert(current)
                }
            };
            if !current.receive(ctx) {
                // Eine Seite oder nicht lesbar: nichts zu fragen.
                self.current = None;
                continue;
            }
            return match current.sizes {
                None => waiting(ctx, current.started),
                Some(_) => self.chooser(ctx),
            };
        }
    }

    fn chooser(&mut self, ctx: &egui::Context) -> Answer {
        let Some(current) = self.current.as_mut() else {
            return Answer::Done;
        };
        let Some(sizes) = &current.sizes else {
            return Answer::Open;
        };
        let name = current
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let count = sizes.len();
        let mut cancel = false;
        let mut confirm = false;
        let modal = form::dialog(ctx, egui::Id::new("pdf_pages"), form::ACCENT, |ui| {
            form::dialog_title(ui, tr("Welche Seite importieren?"), false, form::ACCENT);
            form::dialog_text(
                ui,
                tr!(
                    "„{name}“ hat {count} Seiten; importiert wird eine davon.",
                    name = name,
                    count = count
                ),
            );
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(400.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for (index, size) in sizes.iter().enumerate() {
                            let preview = current.previews.get(index).unwrap_or(&Preview::Missing);
                            let response =
                                card(ui, index, *size, preview, index == current.selected);
                            if response.clicked() {
                                current.selected = index;
                            }
                            if response.double_clicked() {
                                current.selected = index;
                                confirm = true;
                            }
                        }
                    });
                });
            if count > import::MAX_PDF_PREVIEWS {
                ui.add_space(4.0);
                form::dialog_text(
                    ui,
                    egui::RichText::new(tr!(
                        "Vorschau nur für die ersten {count} Seiten",
                        count = import::MAX_PDF_PREVIEWS
                    ))
                    .weak(),
                );
            }
            form::dialog_buttons(ui, |ui| {
                cancel = ui.add(form::secondary_button(tr("Abbrechen"))).clicked();
                confirm |= ui
                    .add(form::primary_button(&tr!(
                        "Seite {page} importieren",
                        page = current.selected + 1
                    )))
                    .clicked();
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            confirm = true;
        }
        if confirm {
            import::choose_pdf_page(&current.path, current.selected);
            // Der Lese-Thread endet mit dem Empfänger.
            self.current = None;
            return if self.queue.is_empty() {
                Answer::Done
            } else {
                ctx.request_repaint();
                Answer::Open
            };
        }
        if cancel || modal.should_close() {
            return Answer::Cancel;
        }
        Answer::Open
    }
}

/// Liest im Hintergrund die Seitengrößen und danach die Vorschauen von
/// `path`. Der Thread endet, sobald niemand mehr empfängt.
fn start(ctx: &egui::Context, path: PathBuf) -> std::io::Result<Current> {
    let (sender, events) = std::sync::mpsc::channel();
    let repaint = ctx.clone();
    let file = path.clone();
    std::thread::Builder::new()
        .name("visicutr-pdf-pages".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let pages = PdfPages::open(&file).ok();
            let sizes = pages.as_ref().map(|pages| pages.sizes.clone());
            let several = sizes.as_ref().is_some_and(|sizes| sizes.len() > 1);
            let sent = sender.send(Event::Sizes(sizes)).is_ok();
            repaint.request_repaint();
            let Some(pages) = pages.filter(|_| sent && several) else {
                return;
            };
            let previewed = pages.sizes.len().min(import::MAX_PDF_PREVIEWS);
            for first in (0..previewed).step_by(import::PDF_PREVIEW_BATCH) {
                let count = import::PDF_PREVIEW_BATCH.min(previewed - first);
                for (offset, png) in pages.previews(first, count).into_iter().enumerate() {
                    if sender.send(Event::Preview(first + offset, png)).is_err() {
                        return;
                    }
                }
                repaint.request_repaint();
            }
        })?;
    Ok(Current {
        path,
        events,
        started: std::time::Instant::now(),
        sizes: None,
        previews: Vec::new(),
        selected: 0,
    })
}

impl Current {
    /// Übernimmt, was der Lese-Thread geschickt hat. `false`: Für diese
    /// Datei gibt es nichts zu wählen.
    fn receive(&mut self, ctx: &egui::Context) -> bool {
        loop {
            match self.events.try_recv() {
                Ok(Event::Sizes(None)) => return false,
                Ok(Event::Sizes(Some(sizes))) => {
                    if sizes.len() <= 1 {
                        return false;
                    }
                    self.previews = (0..sizes.len())
                        .map(|index| {
                            if index < import::MAX_PDF_PREVIEWS {
                                Preview::Loading
                            } else {
                                Preview::Missing
                            }
                        })
                        .collect();
                    self.sizes = Some(sizes);
                }
                Ok(Event::Preview(index, png)) => {
                    if let Some(slot) = self.previews.get_mut(index) {
                        *slot = png
                            .and_then(|png| texture(ctx, index, &png))
                            .map_or(Preview::Missing, Preview::Ready);
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    // Thread beendet: Was noch fehlt, bleibt ohne Vorschau.
                    for preview in &mut self.previews {
                        if matches!(preview, Preview::Loading) {
                            *preview = Preview::Missing;
                        }
                    }
                    return self.sizes.is_some();
                }
            }
        }
    }
}

fn waiting(ctx: &egui::Context, started: std::time::Instant) -> Answer {
    let waited = started.elapsed();
    if waited < DELAY {
        ctx.request_repaint_after(DELAY - waited);
        return Answer::Open;
    }
    let mut cancel = false;
    form::dialog(ctx, egui::Id::new("pdf_pages"), form::ACCENT, |ui| {
        form::dialog_title(ui, tr("PDF-Seiten werden gelesen …"), false, form::ACCENT);
        ui.vertical_centered(|ui| ui.spinner());
        form::dialog_buttons(ui, |ui| {
            cancel = ui.add(form::secondary_button(tr("Abbrechen"))).clicked();
        });
    });
    if cancel { Answer::Cancel } else { Answer::Open }
}

/// Textur aus dem PNG des Workers; Größe und Bildmaße werden vor dem
/// Dekodieren geprüft.
fn texture(ctx: &egui::Context, index: usize, png: &[u8]) -> Option<egui::TextureHandle> {
    if png.len() > import::MAX_PDF_PREVIEW_BYTES {
        return None;
    }
    let size = imagesize::blob_size(png).ok()?;
    if size.width == 0
        || size.height == 0
        || size.width > MAX_PREVIEW_EDGE
        || size.height > MAX_PREVIEW_EDGE
    {
        return None;
    }
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture(
        format!("pdf-page-{index}"),
        pixels,
        egui::TextureOptions::LINEAR,
    ))
}

/// Kachel einer Seite: Vorschau, Seitennummer und Größe.
fn card(
    ui: &mut egui::Ui,
    index: usize,
    size: PdfPageSize,
    preview: &Preview,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::click());
    let visuals = ui.visuals();
    let painter = ui.painter();
    let (fill, stroke) = if selected {
        (
            form::ACCENT.gamma_multiply(0.18),
            Stroke::new(2.0, form::ACCENT),
        )
    } else if response.hovered() {
        (visuals.faint_bg_color, visuals.widgets.hovered.bg_stroke)
    } else {
        (
            Color32::TRANSPARENT,
            visuals.widgets.noninteractive.bg_stroke,
        )
    };
    painter.rect(rect, 6.0, fill, stroke, egui::StrokeKind::Inside);

    // Seite im Seitenverhältnis in die Vorschaufläche einpassen; die
    // Größen sind geprüft (endlich, positiv).
    let area = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.top() + 10.0 + THUMB / 2.0),
        Vec2::splat(THUMB),
    );
    let aspect = (size.width_mm / size.height_mm).clamp(0.05, 20.0);
    let sheet_size = if aspect >= 1.0 {
        Vec2::new(THUMB, THUMB / aspect)
    } else {
        Vec2::new(THUMB * aspect, THUMB)
    };
    let sheet = Rect::from_center_size(area.center(), sheet_size);
    match preview {
        Preview::Ready(texture) => {
            painter.image(
                texture.id(),
                sheet,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        Preview::Loading => {
            painter.rect_filled(sheet, 0.0, Color32::WHITE);
            painter.text(
                sheet.center(),
                egui::Align2::CENTER_CENTER,
                "…",
                egui::FontId::proportional(18.0),
                Color32::GRAY,
            );
        }
        Preview::Missing => {
            painter.rect_filled(sheet, 0.0, Color32::WHITE);
            painter.text(
                sheet.center(),
                egui::Align2::CENTER_CENTER,
                tr("keine Vorschau"),
                egui::FontId::proportional(11.0),
                Color32::GRAY,
            );
        }
    }
    painter.rect_stroke(
        sheet,
        0.0,
        Stroke::new(1.0, Color32::from_gray(150)),
        egui::StrokeKind::Outside,
    );

    let text = visuals.text_color();
    painter.text(
        Pos2::new(rect.center().x, area.bottom() + 12.0),
        egui::Align2::CENTER_CENTER,
        tr!("Seite {page}", page = index + 1),
        egui::FontId::proportional(13.0),
        if selected {
            visuals.strong_text_color()
        } else {
            text
        },
    );
    painter.text(
        Pos2::new(rect.center().x, area.bottom() + 29.0),
        egui::Align2::CENTER_CENTER,
        format!("{:.0} × {:.0} mm", size.width_mm, size.height_mm),
        egui::FontId::proportional(11.0),
        visuals.weak_text_color(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
