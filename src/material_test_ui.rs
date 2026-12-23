//! Fenster „Materialtest“: Testraster öffnen, lasern und das beste Feld als
//! Profil des Materials sichern.

use crate::{form, jobs_ui};
use eframe::egui;
use visicut_core::{
    i18n::tr,
    material_test::{self, MAX_FIELDS, MIN_FIELDS, TestSettings},
    materials::{self, Library, MaterialProfile},
    project::{Operation, ParameterSet, Project},
    tr,
};

#[derive(Default)]
pub struct MaterialTestUi {
    open: bool,
    /// Material und Stärke, für die `settings` vorbelegt sind.
    material: (String, f32),
    settings: Option<TestSettings>,
    /// Gewähltes Feld (Spalte, Zeile).
    best: Option<(usize, usize)>,
    /// Ergebnis des letzten Sicherns.
    pub status: Option<Result<String, String>>,
}

pub enum Action {
    /// Testraster als neues Projekt öffnen.
    Pattern(TestSettings),
    /// Das gewählte Feld als Profil sichern.
    Store(MaterialProfile),
}

/// Werte für die Beschriftung: Gravur- oder Markierprofil des Materials,
/// ohne Profil eine schwache Gravur.
pub fn labels(library: &Library, project: &Project) -> (Operation, ParameterSet) {
    [Operation::Engrave, Operation::Mark]
        .into_iter()
        .find_map(|operation| {
            jobs_ui::preset(library, project, operation).map(|p| {
                (
                    operation,
                    ParameterSet {
                        power_percent: p.power_percent,
                        speed_percent: p.speed_percent,
                        passes: p.passes,
                    },
                )
            })
        })
        .unwrap_or((
            Operation::Engrave,
            ParameterSet {
                power_percent: 20.0,
                speed_percent: 100.0,
                passes: 1,
            },
        ))
}

impl MaterialTestUi {
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn window(
        &mut self,
        ctx: &egui::Context,
        library: &Library,
        project: &Project,
    ) -> Option<Action> {
        if !self.open {
            return None;
        }
        // Anderes Material: Bereich neu aus dessen Profil vorbelegen.
        let material = (project.material.clone(), project.thickness_mm);
        if self.material != material || self.settings.is_none() {
            let operation = self
                .settings
                .as_ref()
                .map_or(Operation::Cut, |s| s.operation);
            self.choose(library, project, operation);
            self.material = material;
        }
        let mut open = true;
        let mut action = None;
        form::tool_window(
            ctx,
            "material_test",
            tr("Materialtest"),
            470.0,
            &mut open,
            |ui| {
                action = self.content(ui, library, project);
            },
        );
        self.open = open;
        action
    }

    fn choose(&mut self, library: &Library, project: &Project, operation: Operation) {
        let profile = jobs_ui::preset(library, project, operation);
        self.settings = Some(TestSettings::around(operation, profile));
        self.best = None;
        self.status = None;
    }

    fn content(
        &mut self,
        ui: &mut egui::Ui,
        library: &Library,
        project: &Project,
    ) -> Option<Action> {
        if project.material.trim().is_empty() {
            ui.label(tr(
                "Zuerst unter „Material“ ein Material und seine Stärke wählen.",
            ));
            return None;
        }
        ui.strong(format!(
            "{} · {} mm",
            project.material, project.thickness_mm
        ));
        if let Some(hazard) = materials::hazard(&project.material) {
            ui.colored_label(form::ALERT_RED, format!("⚠ {hazard}"));
            return None;
        }
        let mut action = None;
        let mut operation = None;
        let settings = self.settings.as_mut()?;
        ui.label(tr(
            "1. Testraster auf ein Reststück lasern. Jedes Feld hat eine andere Leistung und ein anderes Tempo.",
        ));
        let options = Operation::ALL.map(|o| {
            (
                o,
                jobs_ui::operation_title(o),
                crate::preview_ui::operation_color(o),
            )
        });
        if let Some(chosen) = form::segmented_colored(ui, settings.operation, &options) {
            operation = Some(chosen);
        }
        let before = settings.clone();
        for (title, range, count, unit) in [
            (
                tr("Leistung"),
                &mut settings.power,
                &mut settings.columns,
                tr("Spalten"),
            ),
            (
                tr("Tempo"),
                &mut settings.speed,
                &mut settings.rows,
                tr("Zeilen"),
            ),
        ] {
            ui.horizontal(|ui| {
                ui.add_sized([70.0, 20.0], egui::Label::new(title));
                for (index, value) in range.iter_mut().enumerate() {
                    if index == 1 {
                        ui.label("–");
                    }
                    ui.add(form::number(value).range(0.1..=100.0).suffix(" %"));
                }
                ui.label(tr("in"));
                ui.add(egui::DragValue::new(count).range(MIN_FIELDS..=MAX_FIELDS));
                ui.label(unit);
            });
        }
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 20.0], egui::Label::new(tr("Durchgänge")));
            ui.add(egui::DragValue::new(&mut settings.passes).range(1..=20));
        });
        if *settings != before {
            self.best = None;
            self.status = None;
        }
        form::caption(
            ui,
            tr(
                "Beim Test dabeibleiben: Bei hoher Leistung und niedrigem Tempo kann das Material Feuer fangen.",
            ),
        );
        if form::prominent(ui, true, tr("Testraster öffnen")) {
            action = Some(Action::Pattern(settings.clone()));
        }
        ui.separator();
        ui.label(tr(
            "2. Das beste Feld anklicken: beim Schneiden das schnellste, das sauber durchgeschnitten ist.",
        ));
        let (powers, speeds) = (settings.powers(), settings.speeds());
        let settings = settings.clone();
        egui::Grid::new("material_test_fields")
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                ui.weak(tr("Tempo % / Leistung %"));
                for power in &powers {
                    ui.vertical_centered(|ui| ui.label(material_test::label(*power)));
                }
                ui.end_row();
                for (row, speed) in speeds.iter().enumerate() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(material_test::label(*speed));
                    });
                    for (column, power) in powers.iter().enumerate() {
                        let chosen = self.best == Some((column, row));
                        let button = egui::Button::new(if chosen { "✔" } else { "" })
                            .min_size(egui::vec2(38.0, 26.0))
                            .selected(chosen);
                        let hover = tr!(
                            "Leistung {power} %, Tempo {speed} %",
                            power = material_test::label(*power),
                            speed = material_test::label(*speed)
                        );
                        if ui.add(button).on_hover_text(hover).clicked() {
                            self.best = Some((column, row));
                            self.status = None;
                        }
                    }
                    ui.end_row();
                }
            });
        let chosen = self
            .best
            .and_then(|(column, row)| settings.profile(column, row, project.thickness_mm));
        ui.horizontal(|ui| {
            if form::prominent(ui, chosen.is_some(), tr("Als Profil sichern"))
                && let Some(profile) = chosen.clone()
            {
                action = Some(Action::Store(profile));
            }
            if let Some(p) = &chosen {
                ui.label(tr!(
                    "Leistung {power} %, Tempo {speed} %",
                    power = material_test::label(p.power_percent),
                    speed = material_test::label(p.speed_percent)
                ));
            }
        });
        if let Some(p) = jobs_ui::preset(library, project, settings.operation)
            && self.status.is_none()
        {
            form::caption(
                ui,
                tr!(
                    "Ersetzt das bisherige Profil (Leistung {power} %, Tempo {speed} %).",
                    power = material_test::label(p.power_percent),
                    speed = material_test::label(p.speed_percent)
                ),
            );
        }
        match &self.status {
            Some(Ok(message)) => form::caption(ui, message.clone()),
            Some(Err(error)) => {
                ui.colored_label(crate::WARNING, error);
            }
            None => {}
        }
        if let Some(operation) = operation {
            self.choose(library, project, operation);
        }
        action
    }
}
