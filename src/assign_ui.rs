//! Rückfrage nach dem Import: Was soll mit Objekten geschehen, die zu
//! keiner Regel passen? Je Farbe und Art eine Zeile mit einer Wahl.

use crate::{form, jobs_ui, preview_ui};
use eframe::egui;
use visicut_core::{
    i18n::tr,
    materials::Library,
    project::{Operation, Project},
    tr,
    unassigned::{self, Group, Kind},
};

pub struct AssignQuestion {
    /// Gruppe und gewählte Bearbeitung (`None`: ignorieren).
    rows: Vec<(Group, Option<Operation>)>,
}

/// Antwort in diesem Bild.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Open,
    Later,
    Apply,
}

/// Vorschlag: Linien schneiden, Flächen und Bilder gravieren; Weiß ist
/// meist ein Hintergrund.
fn suggestion(group: &Group) -> Option<Operation> {
    match group.kind {
        _ if group.color == "#ffffff" => None,
        Kind::Line => Some(Operation::Cut),
        Kind::Area | Kind::Image => Some(Operation::Engrave),
    }
}

/// Anzahl, Art und Farbe, z. B. „3 Linien · Schwarz“.
pub fn title(kind: Kind, color: &str, count: usize) -> String {
    let objects = match (kind, count) {
        (Kind::Line, 1) => tr("1 Linie").to_owned(),
        (Kind::Line, _) => tr!("{count} Linien", count = count),
        (Kind::Area, 1) => tr("1 Fläche").to_owned(),
        (Kind::Area, _) => tr!("{count} Flächen", count = count),
        (Kind::Image, 1) => tr("1 Bild").to_owned(),
        (Kind::Image, _) => tr!("{count} Bilder", count = count),
    };
    if kind == Kind::Image {
        objects
    } else {
        format!("{objects} · {}", unassigned::color_name(color))
    }
}

impl AssignQuestion {
    /// Frage zu den nicht zugeordneten Objekten der Teile `parts`; `None`,
    /// wenn alles zugeordnet ist.
    pub fn new(project: &Project, parts: &[usize]) -> Option<Self> {
        let groups = unassigned::groups(project, parts).ok()?;
        (!groups.is_empty()).then(|| Self {
            rows: groups
                .into_iter()
                .map(|group| {
                    let operation = suggestion(&group);
                    (group, operation)
                })
                .collect(),
        })
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Answer {
        let mut answer = Answer::Open;
        let modal = form::dialog(ctx, egui::Id::new("assign"), form::ACCENT, |ui| {
            form::dialog_title(ui, tr("Was soll der Laser damit tun?"), false, form::ACCENT);
            form::dialog_text(
                ui,
                tr("Diese Objekte passen zu keiner Farbregel und würden nicht gelasert."),
            );
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for (group, operation) in &mut self.rows {
                        ui.horizontal(|ui| {
                            jobs_ui::swatch(ui, jobs_ui::parse_color(&group.color));
                            ui.strong(title(group.kind, &group.color, group.count()));
                        });
                        let options = [
                            Some(Operation::Cut),
                            Some(Operation::Engrave),
                            Some(Operation::Mark),
                            None,
                        ]
                        .map(|o| {
                            let color = o
                                .map_or(egui::Color32::from_gray(110), preview_ui::operation_color);
                            (o, jobs_ui::assignment_title(o), color)
                        });
                        if let Some(chosen) = form::segmented_colored(ui, *operation, &options) {
                            *operation = chosen;
                        }
                        ui.add_space(8.0);
                    }
                });
            form::dialog_buttons(ui, |ui| {
                if ui
                    .add(form::secondary_button(tr("Später")))
                    .on_hover_text(tr("Die Objekte bleiben grau und werden nicht gelasert."))
                    .clicked()
                {
                    answer = Answer::Later;
                }
                if ui.add(form::primary_button(tr("Übernehmen"))).clicked() {
                    answer = Answer::Apply;
                }
            });
        });
        if answer == Answer::Open && modal.should_close() {
            answer = Answer::Later;
        }
        answer
    }

    /// Setzt die Antworten um; `false`, wenn ein Teil keinen weiteren
    /// Schritt aufnehmen kann.
    pub fn apply(&self, library: &Library, project: &mut Project) -> bool {
        unassigned::apply(project, &self.rows, |p, operation| {
            jobs_ui::default_step(library, p, operation)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_answers_assign_everything_with_profile_values() {
        let jobs = jobs_ui::JobUi::bundled();
        let mut project = Project {
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" width="90mm" height="90mm" viewBox="0 0 90 90">
                <rect width="90" height="90" fill="#ffffff"/>
                <path d="M5 5H20V20Z" fill="none" stroke="#000000"/>
                <rect x="40" y="40" width="9" height="9" fill="#000000"/></svg>"##
                .into(),
            material: "Acryl".into(),
            thickness_mm: 2.0,
            ..Default::default()
        };
        jobs.start_with_rules(&mut project);
        let rules = project.steps.len();
        let question = AssignQuestion::new(&project, &[0]).unwrap();
        assert!(question.apply(jobs.active(), &mut project));
        // Die leeren Schritte der Vorlage übernehmen die Objekte.
        assert_eq!(project.steps.len(), rules);
        let selected = visicut_core::mapping::resolve(&project).unwrap();
        let of = |operation| {
            project
                .steps
                .iter()
                .position(|s| s.operation == operation)
                .unwrap()
        };
        assert_eq!(selected[of(Operation::Engrave)], [2]);
        assert_eq!(selected[of(Operation::Cut)], [1]);
        let cut = &project.steps[of(Operation::Cut)];
        assert_eq!((cut.power_percent, cut.speed_percent), (100.0, 12.0));
        // Der weiße Hintergrund ist bewusst ausgenommen.
        assert!(AssignQuestion::new(&project, &[0]).is_none());
    }
}
