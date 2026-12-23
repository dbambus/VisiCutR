//! Dialog „Reststücke erkennen“: findet Materialreste im Kamerabild und zeigt
//! ihre Umrisse auf dem Arbeitsbett. Die Erkennung läuft im Hintergrund und
//! wiederholt sich, sobald sich Einstellungen oder das Kamerabild ändern.
use crate::devices_ui::DeviceUi;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use image::RgbaImage;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use visicut_core::compose::{NestRotation, RemnantSettings, Target};
use visicut_core::remnant::{self, Contrast, Detection, Options, Remnant};
use visicut_core::{device, project::Project};
use visicut_core::{i18n::tr, tr};

/// Umrissfarbe der Reststücke (keine Bearbeitungsfarbe).
const OUTLINE: Color32 = Color32::from_rgb(0, 190, 90);

/// Woran die Erkennung Material vom Bett unterscheidet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Method {
    Reference,
    Lighter,
    Darker,
}

/// Eingaben einer Erkennung; ändern sie sich, wird neu gerechnet.
#[derive(Clone)]
struct Input {
    options: Options,
    /// Referenzbild (falls verwendet) und Kamerabild; jedes neue Bild ist
    /// ein neues `Arc`, verglichen wird die Identität.
    reference: Option<Arc<RgbaImage>>,
    image: Arc<RgbaImage>,
    bed_mm: [f64; 2],
}

impl PartialEq for Input {
    fn eq(&self, other: &Self) -> bool {
        self.options == other.options
            && self.bed_mm == other.bed_mm
            && Arc::ptr_eq(&self.image, &other.image)
            && match (&self.reference, &other.reference) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

type Pending = Receiver<Result<Detection, String>>;

pub enum Action {
    /// Umrisse als neues Teil an ihrer Stelle einfügen.
    InsertPart(Vec<Remnant>),
    /// Geladene Motive auf die Reststücke legen.
    Place(Vec<Remnant>, Vec<Target>, RemnantSettings),
}

pub struct RemnantUi {
    open: bool,
    method: Method,
    auto_threshold: bool,
    threshold: u8,
    smoothing_mm: f64,
    margin_mm: f64,
    min_area_cm2: f64,
    /// Referenzbild des leeren Betts für den Lasercutter mit diesem Namen.
    reference: Option<(String, Arc<RgbaImage>)>,
    pending: Option<(Input, Pending)>,
    result: Option<(Input, Result<Detection, String>)>,
    /// Umrisse bleiben nach dem Schließen auf dem Arbeitsbett sichtbar.
    keep: bool,
    /// Abstand der Teile beim Platzieren.
    gap_mm: f64,
    rotation: NestRotation,
    /// Dateien zusammenlassen; ohne Wahl wie beim Verschachteln: mehrere
    /// Dateien ja, eine einzelne nein.
    whole_files: Option<bool>,
    /// Name und Ziel jeder Datei in Listenreihenfolge.
    choices: Vec<(String, Choice)>,
    /// Stellen der Beschriftungen zum Ergebnis.
    labels: Vec<[f64; 2]>,
    problem: Option<String>,
}

/// Wohin eine Datei soll.
#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Automatic,
    /// Rechteck des Reststücks: Eine neue Erkennung nummeriert vielleicht
    /// anders, das Rechteck bleibt.
    Remnant([f64; 4]),
    Stay,
    /// Eingefügte Umrisse der Reststücke; sie bleiben immer liegen.
    Outline,
}

impl Default for RemnantUi {
    fn default() -> Self {
        let options = Options::default();
        Self {
            open: false,
            method: Method::Lighter,
            auto_threshold: true,
            threshold: 128,
            smoothing_mm: options.smoothing_mm,
            margin_mm: options.margin_mm,
            min_area_cm2: options.min_area_mm2 / 100.0,
            reference: None,
            pending: None,
            result: None,
            keep: false,
            gap_mm: 1.0,
            rotation: NestRotation::Free,
            whole_files: None,
            choices: Vec::new(),
            labels: Vec::new(),
            problem: None,
        }
    }
}

/// Name der Datei, gekürzt für Liste und Bett.
fn short_title(name: &str, index: usize) -> String {
    const LONGEST: usize = 24;
    let title = crate::part_title(name, index);
    if title.chars().count() <= LONGEST {
        return title;
    }
    title.chars().take(LONGEST - 1).chain(['…']).collect()
}

impl RemnantUi {
    /// Öffnet den Dialog und blendet das Kamerabild ein.
    pub fn open(&mut self, devices: &mut DeviceUi, project: &Project) {
        self.open = true;
        self.problem = None;
        self.load_reference(devices);
        if self.reference.is_some() && self.method != Method::Reference {
            self.method = Method::Reference;
        }
        devices.show_camera(project);
    }

    /// Lädt das Referenzbild des gewählten Lasercutters, falls gespeichert.
    fn load_reference(&mut self, devices: &DeviceUi) {
        let name = &devices.device().name;
        if self.reference.as_ref().is_some_and(|(n, _)| n == name) {
            return;
        }
        let path = remnant::reference_path(&device::config_dir(), name);
        self.reference =
            remnant::load_reference(&path).map(|image| (name.clone(), Arc::new(image)));
        if self.reference.is_none() && self.method == Method::Reference {
            self.method = Method::Lighter;
        }
    }

    fn options(&self) -> Options {
        Options {
            contrast: match self.method {
                Method::Darker => Contrast::Darker,
                _ => Contrast::Lighter,
            },
            threshold: (!self.auto_threshold).then_some(self.threshold),
            smoothing_mm: self.smoothing_mm,
            margin_mm: self.margin_mm,
            min_area_mm2: self.min_area_cm2 * 100.0,
            ..Options::default()
        }
    }

    /// Reststücke, die auf dem Arbeitsbett gezeigt werden.
    fn shown(&self) -> &[Remnant] {
        match &self.result {
            Some((_, Ok(detection))) if self.open || self.keep => &detection.remnants,
            _ => &[],
        }
    }

    /// Gleicht die Ziele mit den Dateien des Projekts ab: Wer den Namen
    /// behält, behält das Ziel, auch wenn andere wegfallen.
    fn match_choices(&mut self, project: &Project) {
        let count = project.part_count();
        let name = |i: usize| crate::part_summary(project, i).0;
        if self.choices.len() == count && (0..count).all(|i| self.choices[i].0 == name(i)) {
            return;
        }
        let mut old = std::mem::take(&mut self.choices);
        self.choices = (0..count)
            .map(|i| {
                let svg = if i == project.active_part {
                    &project.svg
                } else {
                    &project.parts[i - usize::from(i > project.active_part)].svg
                };
                if remnant::is_outline_part(svg) {
                    return (name(i).to_owned(), Choice::Outline);
                }
                let known = old.iter().position(|(n, _)| n == name(i));
                known.map_or_else(
                    || (name(i).to_owned(), Choice::Automatic),
                    |k| old.remove(k),
                )
            })
            .collect();
    }

    /// Ob mehr als eine Datei zu platzieren ist.
    fn several(&self) -> bool {
        let files = self.choices.iter().filter(|c| c.1 != Choice::Outline);
        files.count() > 1
    }

    /// Ziel der Datei an `index`; ein Reststück, das nicht mehr da ist, zählt
    /// als „Automatisch“, und eine einzige Datei wird immer platziert.
    fn target(&self, index: usize) -> Target {
        /// So weit darf es sich zwischen zwei Bildern verschieben (mm).
        const MOVED: f64 = 15.0;
        let wanted = match self.choices.get(index) {
            Some((_, Choice::Remnant(wanted))) => wanted,
            Some((_, Choice::Stay)) if self.several() => return Target::Stay,
            Some((_, Choice::Outline)) => return Target::Stay,
            _ => return Target::Any,
        };
        let away = |r: &Remnant| {
            let b = r.bounds();
            (0..4).map(|i| (b[i] - wanted[i]).abs()).fold(0.0, f64::max)
        };
        self.shown()
            .iter()
            .enumerate()
            .map(|(i, r)| (i, away(r)))
            .filter(|(_, d)| *d <= MOVED)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(Target::Any, |(i, _)| Target::Remnant(i))
    }

    /// Klick auf das Bett (mm) bei offenem Dialog: Das Reststück dort wird
    /// Ziel der gewählten Datei, noch ein Klick hebt das auf.
    pub fn click(&mut self, project: &Project, point: [f32; 2]) {
        if !self.open || !project.has_artwork() {
            return;
        }
        let point = point.map(f64::from);
        let Some(index) = self.shown().iter().position(|r| r.contains(point)) else {
            return;
        };
        self.match_choices(project);
        let choice = if self.target(project.active_part) == Target::Remnant(index) {
            Choice::Automatic
        } else {
            Choice::Remnant(self.shown()[index].bounds())
        };
        if let Some(entry) = self.choices.get_mut(project.active_part)
            && entry.1 != Choice::Outline
        {
            entry.1 = choice;
        }
    }

    /// Verwirft die Umrisse, wenn das Kamerabild verworfen wurde (andere
    /// Kamera-URL, Anmeldung oder Kalibrierung); sie passten nicht mehr. Ein
    /// neues Foto derselben Kamera ersetzt sie bei offenem Dialog von selbst.
    pub fn forget_stale(&mut self, image: Option<&Arc<RgbaImage>>) {
        if image.is_none() {
            self.result = None;
            self.pending = None;
        }
    }

    /// Zeichnet die Umrisse mit Nummer auf das Bett (`scale` Pixel je mm);
    /// das Ziel der gewählten Datei ist hervorgehoben. Bei mehreren Dateien
    /// stehen im offenen Dialog am Reststück die Namen derer, die darauf sollen.
    pub fn paint(&self, painter: &egui::Painter, bed: Rect, scale: f32, project: &Project) {
        let targets: Vec<Target> = (0..self.choices.len()).map(|i| self.target(i)).collect();
        let selected = match targets.get(project.active_part) {
            Some(Target::Remnant(index)) => Some(*index),
            _ => None,
        };
        for (index, remnant) in self.shown().iter().enumerate() {
            let (color, width) = match selected {
                Some(chosen) if chosen == index => (crate::form::ACCENT, 3.5),
                _ => (OUTLINE, 1.8),
            };
            for contour in remnant.contours() {
                let points: Vec<Pos2> = contour
                    .iter()
                    .map(|p| bed.min + Vec2::new(p[0] as f32, p[1] as f32) * scale)
                    .collect();
                painter.add(egui::Shape::closed_line(
                    points.clone(),
                    Stroke::new(width + 1.7, Color32::from_black_alpha(150)),
                ));
                painter.add(egui::Shape::closed_line(points, Stroke::new(width, color)));
            }
            let Some([x, y]) = self.labels.get(index) else {
                continue;
            };
            let center = bed.min + Vec2::new(*x as f32, *y as f32) * scale;
            let mut text = format!("{} · {:.0} cm²", index + 1, remnant.area_mm2 / 100.0);
            if self.open && self.several() {
                for (part, _) in targets
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| **t == Target::Remnant(index))
                {
                    text += "\n";
                    text += &short_title(&self.choices[part].0, part);
                }
            }
            let galley = painter.layout_no_wrap(text, crate::form::bold(12.0), Color32::WHITE);
            // Dunkles Schild: lesbar auf Holz wie auf dem Bett.
            let plate = Rect::from_center_size(center, galley.size() + Vec2::new(10.0, 4.0));
            let fill = if selected == Some(index) {
                color
            } else {
                Color32::from_black_alpha(170)
            };
            painter.rect_filled(plate, 4.0, fill);
            painter.galley(center - galley.size() / 2.0, galley, Color32::WHITE);
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some((_, receiver)) = &self.pending else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                return;
            }
            Err(TryRecvError::Disconnected) => Err(tr("Erkennung unerwartet abgebrochen").into()),
        };
        if let Some((input, _)) = self.pending.take() {
            if let Ok(detection) = &result
                && self.auto_threshold
            {
                self.threshold = detection.threshold;
            }
            self.labels = match &result {
                Ok(detection) => detection
                    .remnants
                    .iter()
                    .map(Remnant::label_point)
                    .collect(),
                Err(_) => Vec::new(),
            };
            self.result = Some((input, result));
        }
    }

    /// Startet die Erkennung, wenn sich die Eingaben geändert haben.
    fn start(&mut self, image: Arc<RgbaImage>, bed_mm: [f64; 2]) {
        let reference = match self.method {
            Method::Reference => self.reference.as_ref().map(|(_, r)| r.clone()),
            _ => None,
        };
        let input = Input {
            options: self.options(),
            reference: reference.clone(),
            image: image.clone(),
            bed_mm,
        };
        if self.pending.is_some() || self.result.as_ref().is_some_and(|(i, _)| *i == input) {
            return;
        }
        let (tx, rx) = channel();
        let options = input.options;
        std::thread::spawn(move || {
            let _ = tx.send(
                remnant::detect(&image, reference.as_deref(), bed_mm, &options)
                    .map_err(String::from),
            );
        });
        self.pending = Some((input, rx));
    }

    pub fn windows(
        &mut self,
        ctx: &egui::Context,
        devices: &mut DeviceUi,
        project: &Project,
        status: &mut String,
    ) -> Option<Action> {
        self.poll(ctx);
        if !self.open {
            return None;
        }
        self.load_reference(devices);
        let bed_mm = [
            f64::from(project.bed_width_mm),
            f64::from(project.bed_height_mm),
        ];
        let image = devices.camera_image();
        if let Some(image) = &image {
            self.start(image.clone(), bed_mm);
        }
        self.forget_stale(image.as_ref());
        let mut open = self.open;
        let mut action = None;
        let mut close = false;
        crate::form::tool_window(
            ctx,
            "remnants",
            tr("Reststücke erkennen"),
            420.0,
            &mut open,
            |ui| {
                Self::camera_row(ui, devices, project, image.as_ref());
                ui.separator();
                self.method_choice(ui, devices, image.as_ref(), status);
                ui.separator();
                self.detection_options(ui);
                ui.separator();
                self.result_summary(ui);
                ui.separator();
                self.placement(ui, project, &mut action, &mut close);
                ui.separator();
                self.closing_buttons(ui, &mut action, &mut close);
            },
        );
        self.open = open && !close;
        action
    }

    /// Zustand des Kamerabilds und Knopf zum Aktualisieren.
    fn camera_row(
        ui: &mut egui::Ui,
        devices: &mut DeviceUi,
        project: &Project,
        image: Option<&Arc<RgbaImage>>,
    ) {
        ui.horizontal(|ui| {
            if devices.camera_loading() {
                ui.spinner();
                ui.label(tr("Kamerabild wird geladen …"));
            } else if image.is_none() {
                ui.label(tr("Noch kein Kamerabild"));
            }
            // Läuft das Bild von selbst, ist es ohnehin aktuell.
            if !devices.camera_automatic()
                && ui
                    .add_enabled(
                        !devices.camera_loading(),
                        egui::Button::new(tr("Kamerabild aktualisieren")),
                    )
                    .clicked()
            {
                devices.show_camera(project);
                devices.refresh_camera(project);
            }
        });
    }

    /// Auswahl der Erkennungsart und Knöpfe für das Referenzbild.
    fn method_choice(
        &mut self,
        ui: &mut egui::Ui,
        devices: &DeviceUi,
        image: Option<&Arc<RgbaImage>>,
        status: &mut String,
    ) {
        ui.label(tr("Material erkennen"));
        ui.add_enabled_ui(self.reference.is_some(), |ui| {
            ui.radio_value(
                &mut self.method,
                Method::Reference,
                tr("Unterschied zum Foto des leeren Betts"),
            )
            .on_disabled_hover_text(tr("Zuerst das leere Bett als Referenz speichern"));
        });
        ui.radio_value(
            &mut self.method,
            Method::Lighter,
            tr("Material heller als das Bett"),
        );
        ui.radio_value(
            &mut self.method,
            Method::Darker,
            tr("Material dunkler als das Bett"),
        );
        ui.horizontal(|ui| self.reference_buttons(ui, devices, image, status));
    }

    /// Speichert oder löscht das Referenzbild des leeren Betts.
    fn reference_buttons(
        &mut self,
        ui: &mut egui::Ui,
        devices: &DeviceUi,
        image: Option<&Arc<RgbaImage>>,
        status: &mut String,
    ) {
        let save = ui
            .add_enabled(
                image.is_some(),
                egui::Button::new(tr("Leeres Bett als Referenz speichern")),
            )
            .on_hover_text(tr(
                "Bett vorher leer räumen. Die Erkennung vergleicht danach jedes Kamerabild mit diesem Foto und findet auch Material in der Farbe des Betts.",
            ));
        if save.clicked()
            && let Some(image) = image
        {
            let name = devices.device().name.clone();
            let path = remnant::reference_path(&device::config_dir(), &name);
            match remnant::save_reference(&path, image) {
                Ok(()) => {
                    self.reference = Some((name, Arc::new((**image).clone())));
                    self.method = Method::Reference;
                    *status = tr("Referenzbild des leeren Betts gespeichert").into();
                }
                Err(e) => {
                    self.problem = Some(tr!("Referenzbild nicht gespeichert: {error}", error = e));
                }
            }
        }
        if self.reference.is_some() && ui.button(tr("Referenz löschen")).clicked() {
            let path = remnant::reference_path(&device::config_dir(), &devices.device().name);
            let _ = std::fs::remove_file(path);
            self.reference = None;
            if self.method == Method::Reference {
                self.method = Method::Lighter;
            }
        }
    }

    /// Schwellwert, Glättung, Sicherheitsabstand und Mindestfläche.
    fn detection_options(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.auto_threshold, tr("Schwellwert automatisch"));
        ui.add_enabled(
            !self.auto_threshold,
            egui::Slider::new(&mut self.threshold, 0..=255).text(tr("Schwellwert")),
        );
        egui::Grid::new("remnant-options")
            .num_columns(2)
            .show(ui, |ui| {
                let row = |ui: &mut egui::Ui,
                           label: &str,
                           help: &str,
                           value: &mut f64,
                           range: std::ops::RangeInclusive<f64>,
                           suffix: &str| {
                    ui.label(label).on_hover_text(help);
                    ui.add(
                        crate::form::number(value)
                            .range(range)
                            .speed(0.1)
                            .suffix(suffix),
                    )
                    .on_hover_text(help);
                    ui.end_row();
                };
                row(
                    ui,
                    tr("Glättung"),
                    tr("Gleicht Wabe, Lamellen und Kratzer aus; größere Werte runden Ecken ab."),
                    &mut self.smoothing_mm,
                    0.0..=20.0,
                    " mm",
                );
                row(
                    ui,
                    tr("Sicherheitsabstand"),
                    tr("Die Umrisse liegen um diesen Abstand innerhalb der erkannten Kante."),
                    &mut self.margin_mm,
                    0.0..=50.0,
                    " mm",
                );
                row(
                    ui,
                    tr("Mindestfläche"),
                    tr("Kleinere Reststücke werden ignoriert."),
                    &mut self.min_area_cm2,
                    0.0..=10000.0,
                    " cm²",
                );
            });
    }

    /// Ergebnis der Erkennung, laufende Erkennung und Probleme.
    fn result_summary(&self, ui: &mut egui::Ui) {
        match &self.result {
            Some((_, Ok(detection))) if !detection.remnants.is_empty() => {
                let largest = detection.remnants[0].bounds();
                ui.label(tr!(
                    "{count} Reststück(e) · größtes etwa {width} × {height} mm",
                    count = detection.remnants.len(),
                    width = format!("{:.0}", largest[2]),
                    height = format!("{:.0}", largest[3])
                ));
            }
            Some((_, Ok(_))) => {
                ui.label(tr("Kein Reststück gefunden; Einstellungen anpassen"));
            }
            Some((_, Err(error))) => {
                ui.colored_label(crate::WARNING, error);
            }
            None => {}
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Erkennung läuft …"));
            });
        }
        if let Some(problem) = &self.problem {
            ui.colored_label(crate::WARNING, problem);
        }
        crate::form::caption(
            ui,
            tr(
                "Die Umrisse stammen aus dem Kamerabild und sind nur so genau wie dessen Kalibrierung.",
            ),
        );
    }

    /// Auswahl des Reststücks für jede Datei.
    fn target_choice(&mut self, ui: &mut egui::Ui, project: &Project, width: f32) {
        self.match_choices(project);
        if !self.several() {
            let file = self.choices.iter().position(|c| c.1 != Choice::Outline);
            self.target_row(ui, file.unwrap_or(0), tr("Reststück").into(), width);
            return;
        }
        crate::form::caption(
            ui,
            tr(
                "Ziel jeder Datei. Ein Klick auf ein Reststück auf dem Bett gilt für das gewählte Motiv (fett).",
            ),
        );
        // Höchstens drei Zeilen, damit der Dialog auf den Bildschirm passt.
        egui::ScrollArea::vertical()
            .id_salt("remnant_targets")
            .max_height(3.0 * (ui.spacing().interact_size.y + ui.spacing().item_spacing.y))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for index in 0..self.choices.len() {
                    if self.choices[index].1 == Choice::Outline {
                        continue;
                    }
                    let mut title = egui::RichText::new(short_title(&self.choices[index].0, index));
                    if index == project.active_part {
                        let size = egui::TextStyle::Body.resolve(ui.style()).size;
                        title = title.font(crate::form::bold(size));
                    }
                    self.target_row(ui, index, title, width);
                }
            });
    }

    /// Ziel einer Datei; `index` kann bei leerem Projekt ins Leere zeigen.
    fn target_row(&mut self, ui: &mut egui::Ui, index: usize, title: egui::RichText, width: f32) {
        let several = self.several();
        let mut entries = vec![(tr("Automatisch").to_owned(), Target::Any, Choice::Automatic)];
        entries.extend(self.shown().iter().enumerate().map(|(i, r)| {
            let title = tr!(
                "Nr. {number} · {area} cm²",
                number = i + 1,
                area = format!("{:.0}", r.area_mm2 / 100.0)
            );
            (title, Target::Remnant(i), Choice::Remnant(r.bounds()))
        }));
        if several {
            entries.push((
                tr("Nicht verschieben").to_owned(),
                Target::Stay,
                Choice::Stay,
            ));
        }
        let target = self.target(index);
        let current = entries.iter().position(|e| e.1 == target).unwrap_or(0);
        let mut picked = None;
        crate::form::row(ui, title, |ui| {
            crate::form::Dropdown::from_id_salt(("remnant_target", index))
                .width(width)
                .selected_text(entries[current].0.as_str())
                .show_ui(ui, |ui| {
                    for (i, (title, _, choice)) in entries.iter().enumerate() {
                        if ui.selectable_label(i == current, title).clicked() {
                            picked = Some(*choice);
                        }
                    }
                })
                .response
                .on_hover_text(if several {
                    tr("Automatisch: das kleinste Reststück, auf das alle Dateien mit dieser Wahl passen, sonst mehrere. Nicht verschieben: Die Datei bleibt liegen, die übrigen werden um sie herum platziert.")
                } else {
                    tr("Automatisch: das kleinste Reststück, auf das alles passt, sonst mehrere. Ein Klick auf ein Reststück auf dem Bett wählt es ebenfalls.")
                });
        });
        if let (Some(choice), Some(entry)) = (picked, self.choices.get_mut(index)) {
            entry.1 = choice;
        }
    }

    /// Der Auftrag zum Platzieren mit den gewählten Zielen.
    fn placing(&self, whole_files: bool) -> Option<Action> {
        let Some((_, Ok(detection))) = &self.result else {
            return None;
        };
        let settings = RemnantSettings {
            gap_mm: self.gap_mm,
            rotation: self.rotation,
            whole_files,
        };
        let targets = (0..self.choices.len()).map(|i| self.target(i)).collect();
        Some(Action::Place(detection.remnants.clone(), targets, settings))
    }

    /// Abstand und Drehung der Teile, Knopf zum Platzieren.
    fn placement(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        action: &mut Option<Action>,
        close: &mut bool,
    ) {
        const FIELD: f32 = 170.0;
        ui.strong(tr("Motive auf den Reststücken platzieren"));
        self.target_choice(ui, project, FIELD);
        crate::form::row(ui, tr("Abstand"), |ui| {
            crate::form::unit_value(ui, &mut self.gap_mm, 0.0..=50.0, "mm", FIELD);
        });
        let label = |r: NestRotation| match r {
            NestRotation::None => tr("Keine Drehung"),
            NestRotation::Quarter => tr("Nur um 90°"),
            NestRotation::Free => tr("An Kanten ausrichten"),
        };
        crate::form::row(ui, tr("Drehen"), |ui| {
            crate::form::Dropdown::from_id_salt("remnant_rotation")
                .width(FIELD)
                .selected_text(label(self.rotation))
                .show_ui(ui, |ui| {
                    for r in [
                        NestRotation::Free,
                        NestRotation::Quarter,
                        NestRotation::None,
                    ] {
                        ui.selectable_value(&mut self.rotation, r, label(r));
                    }
                })
                .response
                .on_hover_text(tr(
                    "An Kanten ausrichten: Teile liegen parallel zu den Kanten des Reststücks, auch wenn es schräg liegt.",
                ));
        });
        let mut whole = self.whole_files.unwrap_or(project.part_count() > 1);
        if ui
            .checkbox(&mut whole, tr("Jede Datei als Ganzes platzieren"))
            .on_hover_text(tr("Aus: Ausgeschnittene Teile einer Datei werden einzeln platziert. Gravuren und Löcher bleiben bei ihrem Teil."))
            .changed()
        {
            self.whole_files = Some(whole);
        }
        let found = matches!(&self.result, Some((_, Ok(d))) if !d.remnants.is_empty());
        let movable = (0..self.choices.len()).any(|i| self.target(i) != Target::Stay);
        let button = ui
            .add_enabled(
                found && project.has_artwork() && movable,
                crate::form::primary_button(tr("Motive platzieren")),
            )
            .on_hover_text(tr("Legt alle geladenen Motive nach ihren Umrissen dicht in eine Ecke, sodass ein möglichst großer Rest bleibt."))
            .on_disabled_hover_text(if found && project.has_artwork() {
                tr("Alle Dateien stehen auf „Nicht verschieben“.")
            } else {
                tr("Dafür müssen ein Motiv geladen und ein Reststück erkannt sein.")
            });
        if button.clicked() {
            *action = self.placing(whole);
            // Die Umrisse bleiben sichtbar, damit man das Ergebnis prüfen kann.
            self.keep = true;
            *close = true;
        }
    }

    /// Anzeigen, Einfügen oder Verwerfen; jeder Knopf schließt den Dialog.
    fn closing_buttons(
        &mut self,
        ui: &mut egui::Ui,
        action: &mut Option<Action>,
        close: &mut bool,
    ) {
        let found = matches!(&self.result, Some((_, Ok(d))) if !d.remnants.is_empty());
        ui.horizontal(|ui| {
            if ui
                .add_enabled(found, egui::Button::new(tr("Auf dem Bett anzeigen")))
                .on_hover_text(tr("Umrisse bleiben nach dem Schließen sichtbar, bis sie verworfen werden."))
                .clicked()
            {
                self.keep = true;
                *close = true;
            }
            if ui
                .add_enabled(found, egui::Button::new(tr("Als Teil einfügen")))
                .on_hover_text(tr("Fügt die Umrisse als Schneid-Teil an ihrer Stelle ein, z. B. zum Zuschneiden. Löschen, wenn es nicht gelasert werden soll."))
                .clicked()
                && let Some((_, Ok(detection))) = &self.result
            {
                *action = Some(Action::InsertPart(detection.remnants.clone()));
                *close = true;
            }
            if ui.button(tr("Verwerfen")).clicked() {
                self.keep = false;
                *close = true;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(names: &[&str], active: usize) -> Project {
        let mut project = Project::default();
        let parts = names
            .iter()
            .map(|name| visicut_core::project::Part {
                name: (*name).into(),
                svg: "<svg/>".into(),
                ..Project::default().active()
            })
            .collect();
        project.set_all_parts(parts, active);
        project
    }

    fn square(x: f64) -> Remnant {
        Remnant {
            outline: vec![[x, 0.0], [x + 90.0, 0.0], [x + 90.0, 90.0], [x, 90.0]],
            holes: Vec::new(),
            area_mm2: 8100.0,
        }
    }

    impl RemnantUi {
        fn test_remnants(&mut self, remnants: Vec<Remnant>) {
            let input = Input {
                options: Options::default(),
                reference: None,
                image: Arc::new(RgbaImage::new(1, 1)),
                bed_mm: [600.0, 300.0],
            };
            let detection = Detection {
                remnants,
                threshold: 128,
            };
            self.result = Some((input, Ok(detection)));
        }
    }

    #[test]
    fn a_click_sets_the_target_of_the_selected_file_only() {
        let mut ui = RemnantUi {
            open: true,
            ..RemnantUi::default()
        };
        ui.test_remnants(vec![square(0.0), square(100.0), square(200.0)]);
        ui.click(&project(&["A", "B"], 0), [250.0, 50.0]);
        ui.click(&project(&["A", "B"], 1), [150.0, 50.0]);
        let targets = |ui: &RemnantUi| match ui.placing(true) {
            Some(Action::Place(_, targets, _)) => targets,
            _ => panic!("kein Auftrag"),
        };
        assert_eq!(targets(&ui), [Target::Remnant(2), Target::Remnant(1)]);
        // Noch ein Klick hebt die Wahl auf, neben den Reststücken nichts.
        ui.click(&project(&["A", "B"], 1), [150.0, 50.0]);
        ui.click(&project(&["A", "B"], 0), [95.0, 50.0]);
        assert_eq!(targets(&ui), [Target::Remnant(2), Target::Any]);
        // Neue Erkennung mit anderer Reihenfolge, eine Datei davor dazu.
        ui.test_remnants(vec![square(203.0), square(0.0)]);
        ui.match_choices(&project(&["C", "A", "B"], 0));
        assert_eq!(targets(&ui), [Target::Any, Target::Remnant(0), Target::Any]);
        // Das Reststück ist weg.
        ui.test_remnants(vec![square(0.0)]);
        assert_eq!(targets(&ui), [Target::Any; 3]);
        // Eine einzige Datei bleibt nie liegen.
        ui.choices[1].1 = Choice::Stay;
        assert_eq!(targets(&ui)[1], Target::Stay);
        ui.match_choices(&project(&["A"], 0));
        assert_eq!(targets(&ui), [Target::Any]);
    }
}
