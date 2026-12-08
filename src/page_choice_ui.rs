//! Rückfrage beim Import mehrseitiger PDF-Dateien: Welche Seite soll
//! importiert werden? Zeigt jede Seite als kleine Vorschau.
use crate::form;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use visicut_core::i18n::tr;
use visicut_core::import::{self, PdfPage};
use visicut_core::tr;

/// Größe einer Seitenkachel im Dialog.
const CARD: Vec2 = Vec2::new(140.0, 172.0);
/// Fläche für die Vorschau in der Kachel.
const THUMB: f32 = 120.0;
/// Erst nach dieser Wartezeit zeigt ein Dialog das Lesen der Seiten.
const DELAY: std::time::Duration = std::time::Duration::from_millis(300);

type Probed = Vec<(PathBuf, Vec<PdfPage>)>;

/// PDF-Dateien, deren Seite noch gewählt wird, und der Import, der danach
/// weiterläuft (`then`).
pub struct PageChoice<T> {
    pub then: T,
    probe: Option<Receiver<Probed>>,
    started: std::time::Instant,
    /// Dateien mit mehr als einer Seite; gefragt wird nach der ersten.
    files: Probed,
    textures: Vec<Option<egui::TextureHandle>>,
    selected: usize,
}

pub enum Answer {
    /// Dialog bleibt offen.
    Open,
    Cancel,
    /// Für alle Dateien ist eine Seite gewählt ([`import::choose_pdf_page`]).
    Done,
}

impl<T> PageChoice<T> {
    /// Liest im Hintergrund die Seiten der PDF-Dateien `pdfs`.
    pub fn start(ctx: &egui::Context, pdfs: Vec<PathBuf>, then: T) -> std::io::Result<Self> {
        let (sender, probe) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        std::thread::Builder::new()
            .name("visicutr-pdf-pages".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let probed: Probed = pdfs
                    .into_iter()
                    .filter_map(|path| {
                        // Fehler meldet danach der Import selbst.
                        let pages = import::pdf_pages(&path).ok()?;
                        (pages.len() > 1).then_some((path, pages))
                    })
                    .collect();
                let _ = sender.send(probed);
                repaint.request_repaint();
            })?;
        Ok(Self {
            then,
            probe: Some(probe),
            started: std::time::Instant::now(),
            files: Vec::new(),
            textures: Vec::new(),
            selected: 0,
        })
    }

    /// Werden die Seiten noch gelesen?
    #[cfg(feature = "screenshot")]
    pub fn probing(&self) -> bool {
        self.probe.is_some()
    }

    /// Zeigt den Dialog: während des Lesens mit Wartesymbol, danach die
    /// Seiten der ersten offenen Datei.
    pub fn show(&mut self, ctx: &egui::Context) -> Answer {
        if let Some(probe) = &self.probe {
            match probe.try_recv() {
                Ok(files) => {
                    self.probe = None;
                    self.files = files;
                    self.next_file();
                }
                Err(TryRecvError::Disconnected) => {
                    self.probe = None;
                    self.files.clear();
                }
                Err(TryRecvError::Empty) => return self.waiting(ctx),
            }
        }
        if self.files.is_empty() {
            return Answer::Done;
        }
        self.chooser(ctx)
    }

    fn next_file(&mut self) {
        self.selected = 0;
        self.textures = vec![None; self.files.first().map_or(0, |(_, p)| p.len())];
    }

    fn waiting(&mut self, ctx: &egui::Context) -> Answer {
        let waited = self.started.elapsed();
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

    fn chooser(&mut self, ctx: &egui::Context) -> Answer {
        let Some((path, pages)) = self.files.first() else {
            return Answer::Done;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let count = pages.len();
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
                        for (index, page) in pages.iter().enumerate() {
                            let texture = texture(ctx, &mut self.textures, index, page);
                            let response = card(ui, index, page, texture, index == self.selected);
                            if response.clicked() {
                                self.selected = index;
                            }
                            if response.double_clicked() {
                                self.selected = index;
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
                        page = self.selected + 1
                    )))
                    .clicked();
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            confirm = true;
        }
        if confirm {
            let (path, _) = self.files.remove(0);
            import::choose_pdf_page(&path, self.selected);
            self.next_file();
            return if self.files.is_empty() {
                Answer::Done
            } else {
                Answer::Open
            };
        }
        if cancel || modal.should_close() {
            return Answer::Cancel;
        }
        Answer::Open
    }
}

/// Vorschau der Seite `index` als Textur, beim ersten Zeichnen erzeugt.
fn texture(
    ctx: &egui::Context,
    textures: &mut [Option<egui::TextureHandle>],
    index: usize,
    page: &PdfPage,
) -> Option<egui::TextureHandle> {
    let slot = textures.get_mut(index)?;
    if slot.is_none() {
        let png = page.png.as_ref()?;
        let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .ok()?
            .to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        *slot = Some(ctx.load_texture(
            format!("pdf-page-{index}"),
            pixels,
            egui::TextureOptions::LINEAR,
        ));
    }
    slot.clone()
}

/// Kachel einer Seite: Vorschau, Seitennummer und Größe.
fn card(
    ui: &mut egui::Ui,
    index: usize,
    page: &PdfPage,
    texture: Option<egui::TextureHandle>,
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

    // Seite im Seitenverhältnis in die Vorschaufläche einpassen.
    let area = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.top() + 10.0 + THUMB / 2.0),
        Vec2::splat(THUMB),
    );
    let aspect = (page.width_mm / page.height_mm.max(f32::EPSILON)).clamp(0.05, 20.0);
    let size = if aspect >= 1.0 {
        Vec2::new(THUMB, THUMB / aspect)
    } else {
        Vec2::new(THUMB * aspect, THUMB)
    };
    let sheet = Rect::from_center_size(area.center(), size);
    match &texture {
        Some(texture) => {
            painter.image(
                texture.id(),
                sheet,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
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
        format!("{:.0} × {:.0} mm", page.width_mm, page.height_mm),
        egui::FontId::proportional(11.0),
        visuals.weak_text_color(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
