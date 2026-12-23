//! Offene Objekte unter „Objektzuordnung“: Was soll mit Objekten geschehen,
//! die zu keiner Regel passen? Je Farbe und Art eine Zeile mit einer Wahl.

use crate::{form, jobs_ui, preview_ui};
use eframe::egui;
use visicut_core::{
    i18n::tr,
    project::Operation,
    tr,
    unassigned::{self, Group, Kind},
};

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

/// Was in diesem Bild mit den offenen Gruppen geschah.
#[derive(Default)]
pub struct Choice {
    /// Gruppe unter der Maus; die Arbeitsfläche hebt ihre Objekte hervor.
    pub hovered: Option<usize>,
    /// Gruppe und ihre neue Bearbeitung (`None`: ignorieren).
    pub chosen: Option<(usize, Option<Operation>)>,
}

/// Eine Zeile je offener Gruppe; die Wahl gilt sofort.
pub fn open_groups(ui: &mut egui::Ui, groups: &[Group]) -> Choice {
    let mut choice = Choice::default();
    egui::ScrollArea::vertical()
        .id_salt("open-groups")
        .max_height(260.0)
        .show(ui, |ui| {
            for (index, group) in groups.iter().enumerate() {
                let row = ui.scope(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if group.kind != Kind::Image {
                            jobs_ui::swatch(ui, jobs_ui::parse_color(&group.color));
                        }
                        ui.strong(title(group.kind, &group.color, group.objects.len()));
                    });
                    let options = [
                        Some(Operation::Engrave),
                        Some(Operation::Mark),
                        Some(Operation::Cut),
                        None,
                    ]
                    .map(|o| {
                        let color =
                            o.map_or(egui::Color32::from_gray(110), preview_ui::operation_color);
                        (Some(o), jobs_ui::assignment_title(o), color)
                    });
                    // Noch nichts gewählt.
                    if let Some(Some(answer)) = form::segmented_colored(ui, None, &options) {
                        choice.chosen = Some((index, answer));
                    }
                });
                if row.response.contains_pointer() {
                    choice.hovered = Some(index);
                }
            }
        });
    choice
}
