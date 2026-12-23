//! Materials, processing steps, object assignment, rules and engraving
//! options for the egui interface.
use crate::object_bar::{Icon, list_button};
use eframe::egui;
use visicut_core::{
    device,
    mapping::{self, Attribute, Filter, Predefined, Templates, ValueCounts},
    materials::{Library, Material, MaterialProfile},
    project::{CutOrder, JobStep, Operation, ParameterSet, Project},
    raster::{Dithering, MAX_SHOULDER_MM, RASTER_DPIS, RasterSettings},
    selection,
    unassigned::{self, Group, Kind},
};
use visicut_core::{i18n::tr, tr};

const WARNING: egui::Color32 = egui::Color32::from_rgb(180, 75, 40);

pub fn operation_title(operation: Operation) -> &'static str {
    match operation {
        Operation::Cut => tr("Schneiden"),
        Operation::Engrave => tr("Gravieren"),
        Operation::Engrave3d => tr("3D-Gravur"),
        Operation::Mark => tr("Markieren"),
    }
}

/// Assignment of an object in the individual mode; `None` ignores it.
pub fn assignment_title(operation: Option<Operation>) -> &'static str {
    operation.map_or_else(|| tr("Ignorieren"), operation_title)
}

pub fn cut_order_title(order: CutOrder) -> &'static str {
    match order {
        CutOrder::VisiCut => tr("Klassisch"),
        CutOrder::ShortestTravel => tr("Kürzeste Leerfahrten"),
        CutOrder::File => tr("Wie in der Datei"),
        CutOrder::Nearest => tr("Nächster Pfad"),
        CutOrder::SmallestFirst => tr("Kleinste zuerst"),
    }
}

/// Erklärung einer Schnittreihenfolge (Einstellungen → Job).
pub fn cut_order_help(order: CutOrder) -> &'static str {
    match order {
        CutOrder::VisiCut => tr("Innere Konturen zuerst, Reihenfolge wie in VisiCut (Java)."),
        CutOrder::ShortestTravel => tr(
            "Innere Konturen zuerst, dann jeweils der nächstgelegene Pfad ab dem Referenzpunkt oben rechts.",
        ),
        CutOrder::File => {
            tr("Pfade in der Reihenfolge der Zeichnung, ohne Sortierung (VisiCut „Datei“).")
        }
        CutOrder::Nearest => tr(
            "Ab dem ersten Pfad jeweils der nächstgelegene, ohne Rücksicht auf innere Konturen (VisiCut „Nächster“); Teile können vor ihren Löchern herausfallen.",
        ),
        CutOrder::SmallestFirst => tr(
            "Kleinste Pfade zuerst, gemessen an der Fläche des Umrissrechtecks (VisiCut „Kleinste zuerst“).",
        ),
    }
}

/// How objects are assigned to processing steps (macOS `AssignmentMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignmentMode {
    /// One operation for the whole motif (no steps).
    Whole,
    /// Every object is assigned to a step explicitly.
    Objects,
    /// Steps select objects by filters.
    Rules,
}

impl AssignmentMode {
    pub const ALL: [AssignmentMode; 3] = [Self::Rules, Self::Whole, Self::Objects];
    pub fn title(self) -> &'static str {
        match self {
            Self::Whole => tr("Gesamt"),
            Self::Objects => tr("Einzeln"),
            Self::Rules => tr("Regeln"),
        }
    }
}

fn is_rule(step: &JobStep) -> bool {
    step.filters.is_some() || step.rest
}

pub fn assignment_mode(project: &Project) -> AssignmentMode {
    if project.steps.is_empty() {
        AssignmentMode::Whole
    } else if project.steps.iter().any(is_rule) {
        AssignmentMode::Rules
    } else {
        AssignmentMode::Objects
    }
}

fn same_thickness(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

/// Distinct thicknesses of the material's profiles, ascending.
pub fn thicknesses(material: &Material) -> Vec<f32> {
    let mut list: Vec<f32> = material.profiles.iter().map(|p| p.thickness_mm).collect();
    list.sort_by(f32::total_cmp);
    list.dedup_by(|a, b| same_thickness(*a, *b));
    list
}

fn find_material<'a>(library: &'a Library, name: &str) -> Option<&'a Material> {
    library.materials.iter().find(|m| m.name == name)
}

/// A usable profile of the project's material and thickness; profiles with
/// 0 % power or speed count as "not applicable".
pub fn preset<'a>(
    library: &'a Library,
    project: &Project,
    operation: Operation,
) -> Option<&'a MaterialProfile> {
    find_material(library, &project.material)?
        .profiles
        .iter()
        .find(|p| {
            same_thickness(p.thickness_mm, project.thickness_mm)
                && p.operation == operation
                && p.power_percent > 0.0
                && p.speed_percent > 0.0
        })
}

/// A new step with the material profile, else the motif's parameters.
/// Marking and engraving without a profile start at 0 % power unless the
/// motif uses the same operation, so a cutting power is never taken over by
/// accident (macOS `defaultStep`, there only for marking). Passes come from
/// the profile too; the motif's passes only count for its own operation, so
/// three cutting passes never turn into three engravings.
pub fn default_step(library: &Library, project: &Project, operation: Operation) -> JobStep {
    let mut step = JobStep::new(operation);
    let safe = operation != Operation::Cut && project.operation != operation;
    let profile = preset(library, project, operation);
    (step.power_percent, step.speed_percent) = match profile {
        Some(p) => (p.power_percent, p.speed_percent),
        None if safe => (0.0, 100.0),
        None => (project.power_percent, project.speed_percent),
    };
    step.passes = match profile {
        Some(p) => p.passes,
        None if project.operation == operation => project.passes,
        None => 1,
    };
    // Ein Profil mit mehreren Sätzen bringt sie mit.
    if let Some(p) = profile {
        step.additional = p.additional.clone();
    }
    if operation.is_raster() && project.operation.is_raster() {
        step.raster = project.raster;
    }
    step
}

/// Whole-motif operation; marking and engraving reset to 0 % power until a
/// material profile sets them (macOS `selectOperation`, there only for
/// marking).
pub fn select_operation(project: &mut Project, operation: Operation) {
    if operation == project.operation {
        return;
    }
    project.operation = operation;
    if operation != Operation::Cut {
        (project.power_percent, project.speed_percent, project.passes) = (0.0, 100.0, 1);
    }
}

pub fn apply_predefined(library: &Library, project: &mut Project, predefined: &Predefined) {
    project.steps = predefined
        .rules
        .iter()
        .map(|rule| JobStep {
            filters: rule.filters.clone(),
            alternatives: rule.alternatives.clone(),
            rest: rule.rest,
            outline: rule.outline,
            ..default_step(library, project, rule.operation)
        })
        .collect();
    project.ignore_filters = predefined.ignore.clone();
}

/// Switches the assignment mode like macOS `setAssignmentMode`: individual
/// assignment starts with all objects on the current operation, rules with
/// the default template.
pub fn set_mode(
    library: &Library,
    project: &mut Project,
    mode: AssignmentMode,
    objects: usize,
    template: &Predefined,
) {
    if mode == assignment_mode(project) {
        return;
    }
    project.ignore_filters.clear();
    match mode {
        AssignmentMode::Whole => project.steps.clear(),
        AssignmentMode::Objects => {
            project.steps = Operation::ALL
                .into_iter()
                .filter(|o| *o != Operation::Engrave3d || project.operation == *o)
                .map(|operation| JobStep {
                    objects: if operation == project.operation {
                        (0..objects).collect()
                    } else {
                        Vec::new()
                    },
                    ..default_step(library, project, operation)
                })
                .collect();
        }
        AssignmentMode::Rules => apply_predefined(library, project, template),
    }
}

/// Ergänzt einen Schritt, der alles schneidet, was zu keiner Regel passt;
/// `false`, wenn kein Schritt mehr hinzukommen darf.
fn cut_rest(library: &Library, project: &mut Project) -> bool {
    if project.steps.len() >= visicut_core::project::MAX_STEPS {
        return false;
    }
    let step = JobStep {
        rest: true,
        ..default_step(library, project, Operation::Cut)
    };
    project.steps.push(step);
    true
}

/// The operation an object is assigned to in the individual mode.
pub fn assignment(project: &Project, object: usize) -> Option<Operation> {
    project
        .steps
        .iter()
        .find(|s| s.objects.contains(&object))
        .map(|s| s.operation)
}

/// Moves an object to the step of `operation`, creating it if needed;
/// `None` ignores the object.
pub fn assign(
    library: &Library,
    project: &mut Project,
    object: usize,
    operation: Option<Operation>,
) {
    if let Some(target) = operation
        && !project.steps.iter().any(|s| s.operation == target)
    {
        let step = default_step(library, project, target);
        project.steps.push(step);
    }
    for step in &mut project.steps {
        step.objects.retain(|o| *o != object);
        if Some(step.operation) == operation {
            step.objects.push(object);
        }
    }
}

/// Moves several objects to the step of `operation` (see [`assign`]).
pub fn assign_all(
    library: &Library,
    project: &mut Project,
    objects: &[usize],
    operation: Option<Operation>,
) {
    for &object in objects {
        assign(library, project, object, operation);
    }
}

/// Klick auf eine Zeile der Objektliste: allein wählen, mit `toggle`
/// (⌘/Strg) hinzufügen oder entfernen, mit `range` (Shift) alle Zeilen ab
/// dem Anker wählen. Die Auswahl bleibt aufsteigend sortiert.
fn click_selection(
    selection: &mut Vec<usize>,
    anchor: &mut Option<usize>,
    index: usize,
    toggle: bool,
    range: bool,
) {
    match (*anchor, range, toggle) {
        (Some(start), true, _) => {
            let (a, b) = (start.min(index), start.max(index));
            if !toggle {
                selection.clear();
            }
            selection.extend(a..=b);
        }
        (_, _, true) => {
            if let Some(position) = selection.iter().position(|o| *o == index) {
                selection.remove(position);
            } else {
                selection.push(index);
            }
            *anchor = Some(index);
        }
        _ => {
            if selection.len() == 1 && selection[0] == index {
                selection.clear();
            } else {
                *selection = vec![index];
            }
            *anchor = Some(index);
        }
    }
    selection.sort_unstable();
    selection.dedup();
}

/// Takes over the material profile for one step; `false` if there is none.
pub fn apply_step_preset(library: &Library, project: &mut Project, index: usize) -> bool {
    let Some(p) = preset(library, project, project.steps[index].operation) else {
        return false;
    };
    let step = &mut project.steps[index];
    (step.power_percent, step.speed_percent, step.passes) =
        (p.power_percent, p.speed_percent, p.passes);
    step.additional = p.additional.clone();
    true
}

/// Parameters of the whole motif as a profile of its material and thickness.
pub fn whole_profile(project: &Project) -> MaterialProfile {
    MaterialProfile {
        thickness_mm: project.thickness_mm,
        operation: project.operation,
        power_percent: project.power_percent,
        speed_percent: project.speed_percent,
        passes: project.passes,
        additional: Vec::new(),
        source: None,
    }
}

/// Parameters of one step as a profile of the project's material and thickness.
pub fn step_profile(project: &Project, step: &JobStep) -> MaterialProfile {
    MaterialProfile {
        thickness_mm: project.thickness_mm,
        operation: step.operation,
        power_percent: step.power_percent,
        speed_percent: step.speed_percent,
        passes: step.passes,
        additional: step.additional.clone(),
        source: None,
    }
}

/// Whether `candidate` can be stored and differs from the current profile.
/// Profiles with 0 % power or speed count as "not applicable" (see
/// [`preset`]), so they are not offered. `keep_additional` ignores the
/// further parameter sets, which the whole motif does not edit.
pub fn offers_profile(
    project: &Project,
    current: Option<&MaterialProfile>,
    candidate: &MaterialProfile,
    keep_additional: bool,
) -> bool {
    if project.material.trim().is_empty()
        || candidate.power_percent <= 0.0
        || candidate.speed_percent <= 0.0
    {
        return false;
    }
    let Some(p) = current else {
        return true;
    };
    (p.power_percent - candidate.power_percent).abs() > 1e-4
        || (p.speed_percent - candidate.speed_percent).abs() > 1e-4
        || p.passes != candidate.passes
        || (!keep_additional && p.additional != candidate.additional)
}

/// Stores `profile` for the material `name`: replaces the profile of the same
/// operation and thickness or adds it; an own material is added to the
/// library. `keep_additional` keeps the further sets of a replaced profile.
pub fn store_profile(
    materials: &mut Vec<Material>,
    name: &str,
    mut profile: MaterialProfile,
    keep_additional: bool,
) {
    let index = match materials.iter().position(|m| m.name == name) {
        Some(i) => i,
        None => {
            materials.push(Material {
                id: unique_id(materials),
                name: name.into(),
                profiles: Vec::new(),
            });
            materials.len() - 1
        }
    };
    let profiles = &mut materials[index].profiles;
    let existing = profiles.iter_mut().find(|p| {
        p.operation == profile.operation && same_thickness(p.thickness_mm, profile.thickness_mm)
    });
    match existing {
        Some(p) => {
            if keep_additional {
                profile.additional = std::mem::take(&mut p.additional);
            }
            *p = profile;
        }
        None => profiles.push(profile),
    }
}

/// Takes over the material profiles for the motif or every step; returns
/// how many parameter sets changed.
pub fn apply_presets(library: &Library, project: &mut Project) -> usize {
    if project.steps.is_empty() {
        let Some(p) = preset(library, project, project.operation) else {
            return 0;
        };
        // Das ganze Motiv hat nur einen Parametersatz (siehe `parameters`).
        (project.power_percent, project.speed_percent, project.passes) =
            (p.power_percent, p.speed_percent, p.passes);
        return 1;
    }
    (0..project.steps.len())
        .filter(|i| apply_step_preset(library, project, *i))
        .count()
}

/// `None` chooses an own material that is not part of the library.
pub fn select_material(library: &Library, project: &mut Project, name: Option<&str>) {
    let Some(name) = name else {
        // Name given to a material that is not part of the library; it is
        // stored in the project, so it is created in the chosen language.
        project.material = tr("Eigenes Material").into();
        return;
    };
    project.material = name.into();
    if let Some(material) = find_material(library, name) {
        let list = thicknesses(material);
        if let Some(first) = list.first()
            && !list
                .iter()
                .any(|t| same_thickness(*t, project.thickness_mm))
        {
            project.thickness_mm = *first;
        }
    }
}

/// Material und Dicke aus der Befehlszeile (`--material`, `--thickness`):
/// Groß- und Kleinschreibung zählen beim Namen nicht; die Dicke muss eines
/// der Profile des Materials sein. Danach gelten dessen Laserwerte.
pub fn choose_material(
    library: &Library,
    project: &mut Project,
    name: Option<&str>,
    thickness_mm: Option<f32>,
) -> Result<(), String> {
    if let Some(name) = name {
        let material = library
            .materials
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| {
                tr!(
                    "Material „{name}“ gibt es nicht in der Bibliothek",
                    name = name
                )
            })?;
        let found = material.name.clone();
        select_material(library, project, Some(&found));
    }
    if let Some(mm) = thickness_mm {
        let list = find_material(library, &project.material)
            .map(thicknesses)
            .unwrap_or_default();
        if !list.iter().any(|t| same_thickness(*t, mm)) {
            return Err(tr!(
                "Dicke {mm} mm gibt es für „{material}“ nicht (vorhanden: {list})",
                mm = mm,
                material = project.material,
                list = list
                    .iter()
                    .map(|t| format!("{t} mm"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        project.thickness_mm = mm;
    }
    apply_presets(library, project);
    Ok(())
}

fn unique_name(materials: &[Material], base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while materials.iter().any(|m| m.name == name) {
        name = format!("{base} ({n})");
        n += 1;
    }
    name
}

fn unique_id(materials: &[Material]) -> String {
    (materials.len()..)
        .map(|n| format!("eigen-{n}"))
        .find(|id| !materials.iter().any(|m| &m.id == id))
        .expect("unbegrenzter Bereich enthält immer eine freie Kennung")
}

pub fn new_material(materials: &mut Vec<Material>) -> usize {
    materials.push(Material {
        id: unique_id(materials),
        name: unique_name(materials, tr("Neues Material")),
        profiles: Vec::new(),
    });
    materials.len() - 1
}

/// Copies a material under a free name; returns the copy's index.
pub fn duplicate_material(materials: &mut Vec<Material>, index: usize) -> usize {
    let mut copy = materials[index].clone();
    copy.id = unique_id(materials);
    copy.name = unique_name(materials, &copy.name);
    materials.push(copy);
    materials.len() - 1
}

/// Profiltabelle eines Materials: je Stärke eine fette Zeile mit „＋“ für ein
/// weiteres Verfahren, darunter die Verfahren in ihrer Farbe (wie in der
/// Seitenleiste) mit Leistung und Geschwindigkeit.
fn profile_table(ui: &mut egui::Ui, material: &mut Material, drop: &mut Option<usize>) {
    let groups = profile_groups(&material.profiles);
    let mut add_to = None;
    // Einheitliche Feldbreiten, egal wie viele Stellen der Wert hat.
    let height = ui.spacing().interact_size.y;
    let percent = [64.0, height];
    egui::Grid::new("profiles")
        .num_columns(5)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for title in [
                tr("Stärke"),
                tr("Verfahren"),
                tr("Leistung"),
                tr("Geschwindigkeit"),
            ] {
                ui.label(egui::RichText::new(title).color(egui::Color32::from_gray(110)));
            }
            ui.end_row();
            for (g, (thickness, members)) in groups.iter().enumerate() {
                if g > 0 {
                    // Im Grid ist `add_space` nicht erlaubt (Debug-Assert in egui).
                    ui.allocate_space(egui::vec2(0.0, 6.0));
                    ui.end_row();
                }
                if thickness_row(ui, &mut material.profiles, *thickness, members, height) {
                    add_to = Some(*thickness);
                }
                ui.end_row();
                for &i in members {
                    if profile_row(ui, &mut material.profiles[i], i, percent) {
                        *drop = Some(i);
                    }
                    ui.end_row();
                }
            }
        });
    if let Some(thickness) = add_to {
        add_operation(material, thickness);
    }
}

/// Kopfzeile einer Stärke: das Feld ändert die Stärke aller ihrer Profile;
/// `true`, wenn „＋“ ein weiteres Verfahren verlangt.
fn thickness_row(
    ui: &mut egui::Ui,
    profiles: &mut [MaterialProfile],
    thickness: f32,
    members: &[usize],
    height: f32,
) -> bool {
    let mut value = thickness;
    let changed = ui
        .add_sized(
            [72.0, height],
            crate::form::number(&mut value)
                .range(0.0..=1000.0)
                .suffix(" mm"),
        )
        .on_hover_text(tr("Stärke aller Profile dieser Zeile"))
        .changed();
    if changed {
        for i in members {
            profiles[*i].thickness_mm = value;
        }
    }
    let complete = members.len() >= Operation::ALL.len();
    crate::object_bar::list_button(
        ui,
        crate::object_bar::Icon::Plus,
        !complete,
        tr("Verfahren für diese Stärke hinzufügen"),
    )
}

/// Zeile des Profils an Position `index`; `true`, wenn es entfernt werden soll.
fn profile_row(
    ui: &mut egui::Ui,
    profile: &mut MaterialProfile,
    index: usize,
    percent: [f32; 2],
) -> bool {
    ui.label("");
    ui.horizontal(|ui| {
        profile_operation(ui, profile, index);
        if profile.is_multi() {
            parameter_sets_hint(ui, profile);
        }
    });
    ui.add_sized(
        percent,
        crate::form::number(&mut profile.power_percent)
            .range(0.0..=100.0)
            .suffix(" %"),
    );
    ui.add_sized(
        percent,
        crate::form::number(&mut profile.speed_percent)
            .range(0.0..=100.0)
            .suffix(" %"),
    );
    ui.add(egui::Button::new("🗑").frame(false))
        .on_hover_text(tr("Profil entfernen"))
        .clicked()
}

/// Farbbalken und Auswahl des Verfahrens eines Profils.
fn profile_operation(ui: &mut egui::Ui, profile: &mut MaterialProfile, index: usize) {
    let color = crate::preview_ui::operation_color(profile.operation);
    let (bar, _) = ui.allocate_exact_size(egui::vec2(4.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(bar, 2.0, color);
    crate::form::Dropdown::from_id_salt(("profile", index))
        .selected_text(egui::RichText::new(operation_title(profile.operation)).color(color))
        .show_ui(ui, |ui| {
            // Neutral hinterlegt: auf dem Orange der Auswahl
            // wären die Verfahrensfarben nicht lesbar.
            ui.visuals_mut().selection.bg_fill = egui::Color32::from_gray(222);
            for o in Operation::ALL {
                let text = egui::RichText::new(operation_title(o))
                    .color(crate::preview_ui::operation_color(o));
                ui.selectable_value(&mut profile.operation, o, text);
            }
        });
}

/// „×n“ für ein Profil mit mehreren Parametersätzen, die Sätze im Hinweis.
fn parameter_sets_hint(ui: &mut egui::Ui, profile: &MaterialProfile) {
    // Die Felder zeigen den ersten Satz; die übrigen stehen im Hinweis.
    let sets: Vec<String> = std::iter::once(ParameterSet {
        power_percent: profile.power_percent,
        speed_percent: profile.speed_percent,
        passes: profile.passes,
    })
    .chain(profile.additional.iter().cloned())
    .map(|s| {
        format!(
            "{} % · {} % · {}×",
            s.power_percent, s.speed_percent, s.passes
        )
    })
    .collect();
    ui.weak(format!("×{}", sets.len()))
        .on_hover_text(sets.join("\n"));
}

/// Linke Spalte der Materialbibliothek: Liste der Materialien (`height`
/// hoch), darunter Neu, Duplizieren und Entfernen.
fn material_list(ui: &mut egui::Ui, draft: &mut Vec<Material>, selected: &mut usize, height: f32) {
    ui.vertical(|ui| {
        ui.set_width(190.0);
        egui::ScrollArea::vertical()
            .id_salt("materials")
            .auto_shrink([false, false])
            .max_height(height)
            .show(ui, |ui| {
                for (i, m) in draft.iter().enumerate() {
                    ui.selectable_value(selected, i, &m.name);
                }
            });
        use crate::object_bar::{Icon, list_button, list_footer};
        let chosen = *selected < draft.len();
        list_footer(ui, 190.0, |ui| {
            if list_button(ui, Icon::Plus, true, tr("Neues Material")) {
                *selected = new_material(draft);
            }
            if list_button(ui, Icon::Duplicate, chosen, tr("Material duplizieren")) {
                *selected = duplicate_material(draft, *selected);
            }
            if list_button(ui, Icon::Minus, chosen, tr("Material entfernen")) {
                *selected = remove_material(draft, *selected);
            }
        });
    });
}

/// Senkrechter Strich zwischen den Spalten, `height` hoch.
fn column_rule(ui: &mut egui::Ui, height: f32) {
    // Trennstrich so hoch wie die Spalten; `separator()` nähme die
    // ganze verfügbare Höhe und schöbe die Knopfzeile hinaus.
    let (line, _) = ui.allocate_exact_size(egui::vec2(12.0, height), egui::Sense::hover());
    ui.painter().vline(
        line.center().x,
        line.y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

/// Rechte Spalte der Materialbibliothek: Name und Profile des gewählten
/// Materials; die Symbolleiste endet nach `height` wie die der Liste.
fn material_details(ui: &mut egui::Ui, material: Option<&mut Material>, height: f32) {
    ui.vertical(|ui| {
        let Some(material) = material else {
            ui.label(tr("Material auswählen"));
            return;
        };
        let top = ui.cursor().top();
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut material.name);
        });
        crate::form::caption(
            ui,
            tr("\
            Leistung und Geschwindigkeit in Prozent wie am LTT. Je Stärke ist \
             ein Profil pro Verfahren möglich; 0 % Leistung gilt als \
             „nicht übernehmbar“."),
        );
        let mut drop = None;
        // Die Symbolleiste schließt unten mit der der Materialliste ab.
        let used = ui.cursor().top() - top;
        egui::ScrollArea::vertical()
            .id_salt("profiles")
            .auto_shrink([false, false])
            .max_height((height - used).max(80.0))
            .show(ui, |ui| {
                profile_table(ui, material, &mut drop);
            });
        if let Some(j) = drop {
            material.profiles.remove(j);
        }
        let add = crate::object_bar::list_footer(ui, 72.0, |ui| {
            crate::object_bar::list_button(
                ui,
                crate::object_bar::Icon::Plus,
                true,
                tr("Stärke hinzufügen"),
            )
        });
        if add {
            add_profile(material);
        }
    });
}

/// Entfernt das Material `index`; liefert die danach gewählte Position
/// (dieselbe, am Ende die davor).
pub fn remove_material(materials: &mut Vec<Material>, index: usize) -> usize {
    if index < materials.len() {
        materials.remove(index);
    }
    index.min(materials.len().saturating_sub(1))
}

/// Profile nach Stärke gruppiert (aufsteigend), je Gruppe die Positionen in
/// der Reihenfolge der Verfahren (Schneiden, Gravieren, 3D-Gravur, Markieren).
pub fn profile_groups(profiles: &[MaterialProfile]) -> Vec<(f32, Vec<usize>)> {
    let mut groups: Vec<(f32, Vec<usize>)> = Vec::new();
    for (i, p) in profiles.iter().enumerate() {
        match groups
            .iter_mut()
            .find(|(t, _)| (t - p.thickness_mm).abs() < 1e-4)
        {
            Some((_, list)) => list.push(i),
            None => groups.push((p.thickness_mm, vec![i])),
        }
    }
    groups.sort_by(|a, b| a.0.total_cmp(&b.0));
    let rank = |o: Operation| Operation::ALL.iter().position(|x| *x == o);
    for (_, list) in &mut groups {
        list.sort_by_key(|i| (rank(profiles[*i].operation), *i));
    }
    groups
}

/// Neues Profil zum Anpassen mit üblichen Startwerten des Verfahrens.
fn new_profile(thickness_mm: f32, operation: Operation) -> MaterialProfile {
    let (power_percent, speed_percent) = match operation {
        Operation::Cut => (100.0, 10.0),
        Operation::Engrave => (30.0, 100.0),
        Operation::Engrave3d => (60.0, 100.0),
        Operation::Mark => (15.0, 100.0),
    };
    MaterialProfile {
        thickness_mm,
        operation,
        power_percent,
        speed_percent,
        passes: 1,
        additional: Vec::new(),
        source: None,
    }
}

/// Neue Stärke (1 mm über der größten, sonst 3 mm) mit einem
/// Schneid-Profil; liefert dessen Position.
pub fn add_profile(material: &mut Material) -> usize {
    let thickness = material
        .profiles
        .iter()
        .map(|p| p.thickness_mm)
        .reduce(f32::max)
        .map_or(3.0, |t| t + 1.0);
    material
        .profiles
        .push(new_profile(thickness, Operation::Cut));
    material.profiles.len() - 1
}

/// Fügt der Stärke das erste noch fehlende Verfahren hinzu; `None`, wenn
/// es schon alle gibt.
pub fn add_operation(material: &mut Material, thickness_mm: f32) -> Option<usize> {
    let present = |o: Operation| {
        material
            .profiles
            .iter()
            .any(|p| p.operation == o && (p.thickness_mm - thickness_mm).abs() < 1e-4)
    };
    let operation = Operation::ALL.into_iter().find(|o| !present(*o))?;
    material.profiles.push(new_profile(thickness_mm, operation));
    Some(material.profiles.len() - 1)
}

/// `#rrggbb` as a colour for swatches.
pub fn parse_color(value: &str) -> Option<egui::Color32> {
    let hex = value.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(egui::Color32::from_rgb(
        channel(0)?,
        channel(2)?,
        channel(4)?,
    ))
}

/// Farbtabelle der Vorlage „Farben“: Strichfarbe und Verfahren.
fn color_legend(ui: &mut egui::Ui) {
    egui::Grid::new("color_legend")
        .num_columns(3)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for (name, hex, operation) in [
                (tr("Schwarz"), "#000000", Some(Operation::Engrave)),
                (tr("Rot"), "#ff0000", Some(Operation::Cut)),
                (tr("Grün"), "#00ff00", Some(Operation::Mark)),
                (tr("Blau"), "#0000ff", None),
            ] {
                ui.horizontal(|ui| {
                    swatch(ui, parse_color(hex));
                    ui.label(name);
                });
                ui.label(
                    egui::RichText::new(hex)
                        .monospace()
                        .color(egui::Color32::from_gray(90)),
                );
                ui.label(
                    egui::RichText::new(assignment_title(operation))
                        .strong()
                        .color(operation.map_or(
                            egui::Color32::from_gray(90),
                            crate::preview_ui::operation_color,
                        )),
                );
                ui.end_row();
            }
        });
}

/// Erklärung der Zuordnung „Regeln“ hinter dem „?“.
fn rules_help(ui: &mut egui::Ui) {
    crate::form::caption(
        ui,
        tr("\
            Regeln ordnen Objekte nach Merkmalen zu, z. B. nach Strichfarbe \
         (Vorlage „Farben“):"),
    );
    color_legend(ui);
    crate::form::caption(ui, tr("Bilder werden immer graviert."));
    crate::form::caption(
        ui,
        tr("\
            Bedingungen (Farbe, Linienstärke, Ebene, Typ, ID) in den Schritten \
         anpassen; „Rest“ erfasst alle übrigen Objekte. Vorlage, Ignorierregeln \
         und Farbtoleranz: Einstellungen → Job."),
    );
}

pub fn swatch(ui: &mut egui::Ui, color: Option<egui::Color32>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    if let Some(color) = color {
        ui.painter().rect_filled(rect, 3.0, color);
        ui.painter().rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(150)),
            egui::StrokeKind::Inside,
        );
    }
}

fn is_color(attribute: Attribute) -> bool {
    matches!(
        attribute,
        Attribute::Color | Attribute::StrokeColor | Attribute::FillColor
    )
}

/// One row of the individual assignment list.
struct ObjectRow {
    label: String,
    color: Option<egui::Color32>,
}

type Selections = Result<Vec<Vec<usize>>, String>;
/// Wovon die Treffer abhängen: Schritte, Ignorierregeln, ähnliche Farben.
type RuleKey = (Vec<JobStep>, Vec<Vec<Filter>>, bool);

/// Per-document data that is expensive to compute every frame.
#[derive(Default)]
struct Document {
    svg: String,
    objects: Vec<ObjectRow>,
    values: Vec<(Attribute, ValueCounts)>,
    error: Option<String>,
    resolved: Option<(RuleKey, Selections)>,
    /// Objekte ohne Regel, passend zu `resolved`.
    unmatched: usize,
    /// Dieselben nach Art und Farbe.
    open: Vec<Group>,
    /// Art und Farbe je Objekt, für die Angabe in den Schrittkarten.
    looks: Vec<Option<(Kind, String)>>,
}

impl Document {
    /// Liest die SVG neu, wenn sie sich geändert hat; `true` dann.
    fn refresh(&mut self, svg: &str) -> bool {
        if self.svg.len() == svg.len() && self.svg == svg {
            return false;
        }
        self.svg = svg.to_string();
        self.resolved = None;
        self.error = None;
        let attributes = mapping::attributes(svg).unwrap_or_default();
        self.looks = attributes.iter().map(unassigned::look).collect();
        self.objects = match selection::objects(svg) {
            Ok(list) => list
                .into_iter()
                .map(|o| ObjectRow {
                    color: attributes.get(o.id).and_then(|a| {
                        a.stroke_color
                            .iter()
                            .chain(&a.fill_color)
                            .find_map(|c| parse_color(c))
                    }),
                    label: o.label,
                })
                .collect(),
            Err(e) => {
                self.error = Some(e.to_string());
                Vec::new()
            }
        };
        self.values = mapping::values(svg).unwrap_or_default();
        true
    }

    fn suggestions(&self, attribute: Attribute) -> &[(String, usize)] {
        self.values
            .iter()
            .find(|(a, _)| *a == attribute)
            .map_or(&[], |(_, v)| v.as_slice())
    }

    /// Die Objekte nach Art und Farbe, die größte Gruppe zuerst.
    fn summary(&self, objects: &[usize]) -> Vec<(Kind, &str, usize)> {
        let mut groups: Vec<(Kind, &str, usize)> = Vec::new();
        for (kind, color) in objects.iter().filter_map(|o| self.looks.get(*o)?.as_ref()) {
            match groups.iter_mut().find(|g| g.0 == *kind && g.1 == color) {
                Some(group) => group.2 += 1,
                None => groups.push((*kind, color, 1)),
            }
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.2));
        groups
    }

    fn first_color(&self, fallback: &str) -> String {
        self.suggestions(Attribute::Color)
            .iter()
            .map(|(v, _)| v)
            .find(|v| parse_color(v).is_some())
            .map_or(fallback.into(), Clone::clone)
    }

    /// Objects per step, recomputed when the steps or ignore rules change.
    fn selections(&mut self, project: &Project) -> Selections {
        let fresh = matches!(&self.resolved, Some(((steps, ignore, similar), _))
            if *steps == project.steps
                && *ignore == project.ignore_filters
                && *similar == project.similar_colors);
        if !fresh {
            self.resolved = Some((
                (
                    project.steps.clone(),
                    project.ignore_filters.clone(),
                    project.similar_colors,
                ),
                mapping::resolve(project).map_err(String::from),
            ));
            self.unmatched = mapping::unmatched(project).len();
            self.open = unassigned::groups(project).unwrap_or_default();
        }
        self.resolved.as_ref().expect("eben berechnet").1.clone()
    }
}

fn operation_selector(ui: &mut egui::Ui, project: &mut Project) -> bool {
    // Wie „Gesamt · Einzeln · Regeln“; der gewählte Teil nimmt die Farbe
    // des Verfahrens an.
    let options =
        Operation::ALL.map(|o| (o, operation_title(o), crate::preview_ui::operation_color(o)));
    match crate::form::segmented_colored(ui, project.operation, &options) {
        Some(candidate) => {
            select_operation(project, candidate);
            true
        }
        None => false,
    }
}

fn invert_option(ui: &mut egui::Ui, settings: &mut RasterSettings) -> bool {
    ui
        .checkbox(&mut settings.invert, tr("Farben invertieren"))
        .on_hover_text(tr("Tauscht Hell und Dunkel: Helle Flächen werden graviert, dunkle bleiben frei – etwa für Negativbilder oder dunkle Materialien."))
        .changed()
}

/// Verborgene Einstellungen weichen vom Üblichen ab und gelten weiter.
fn expert_hint(ui: &mut egui::Ui) {
    crate::form::caption(
        ui,
        tr("Geänderte Profi-Einstellungen sind aktiv; der Schalter „Profi“ oben zeigt sie."),
    );
}

fn raster_options(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    settings: &mut RasterSettings,
    operation: Operation,
    expert: bool,
) -> bool {
    let id = egui::Id::new(id);
    let mut changed = false;
    if !expert {
        changed |= invert_option(ui, settings);
        let usual = RasterSettings {
            invert: settings.invert,
            ..RasterSettings::default()
        };
        if *settings != usual {
            expert_hint(ui);
        }
        return changed;
    }
    if operation == Operation::Engrave {
        crate::form::row(ui, tr("Rasterung"), |ui| {
            crate::form::Dropdown::from_id_salt(("dithering", id))
                .selected_text(settings.dithering.title())
                .show_ui(ui, |ui| {
                    for d in Dithering::ALL {
                        changed |= ui
                            .selectable_value(&mut settings.dithering, d, d.title())
                            .changed();
                    }
                });
        });
    } else {
        crate::form::caption(ui, tr("Graustufen: Leistung folgt der Helligkeit."));
    }
    crate::form::row(ui, tr("Auflösung"), |ui| {
        crate::form::Dropdown::from_id_salt(("dpi", id))
            .selected_text(format!("{} DPI", settings.dpi))
            .show_ui(ui, |ui| {
                for dpi in RASTER_DPIS {
                    changed |= ui
                        .selectable_value(&mut settings.dpi, dpi, format!("{dpi} DPI"))
                        .changed();
                }
            })
            .response
            .on_hover_text(tr("Punkte und Zeilen je Zoll beim Gravieren: höher ist feiner, braucht aber mehr Zeilen und Zeit (1000 DPI doppelt so viele wie 500). Alle Gravuren eines Auftrags brauchen dieselbe Auflösung."));
    });
    if settings.dpi != 500 {
        crate::form::caption(
            ui,
            tr("Nur 500 DPI ist am Gerät erprobt; den ersten Auftrag beaufsichtigen."),
        );
    }
    crate::form::row(ui, tr("Helligkeit"), |ui| {
        changed |= ui
            .add(egui::DragValue::new(&mut settings.color_shift).range(-255..=255))
            .on_hover_text(tr("Verschiebt die Graustufen vor dem Rastern: Plus hellt auf (weniger Gravur), Minus dunkelt ab (mehr Gravur)."))
            .changed();
    });
    changed |= invert_option(ui, settings);
    crate::form::row(ui, tr("Stempel-Schulter"), |ui| {
        changed |= crate::form::unit_value(
            ui,
            &mut settings.shoulder_mm,
            0.0..=MAX_SHOULDER_MM,
            "mm",
            110.0,
        )
        .on_hover_text(tr("Für Stempel: Neben stehenbleibenden Flächen steigt die Leistung über diese Breite langsam an, so bekommen Buchstaben schräge, stabile Flanken statt senkrechter Kanten (wie „Stempel/Offset“ im LTT-Treiber). Wirkt mit 3D-Gravur oder Halbton-Rasterung, nicht mit „Schwellwert 50 %“. 0 = aus."))
        .changed();
    });
    changed |= ui
        .checkbox(&mut settings.bidirectional, tr("Bidirektional"))
        .on_hover_text(tr("Graviert jede Zeile abwechselnd hin und zurück statt immer in dieselbe Richtung – fast doppelt so schnell; Kanten können leicht versetzt sein (Versatz am Gerät kalibrieren)."))
        .changed();
    changed |= ui
        .checkbox(&mut settings.bottom_up, tr("Von unten nach oben"))
        .on_hover_text(tr("Beginnt mit der untersten Zeile statt der obersten. Je nach Lage der Absaugung zieht der Rauch dann nicht über bereits gravierte Flächen."))
        .changed();
    changed
}

/// Orange markiert, wenn der Wert vom Materialprofil abweicht; ⟳ links vom
/// Feld setzt ihn zurück.
/// Wertfeld mit Beschriftung darüber, so breit wie die Spalte. Weicht der
/// Wert vom Materialprofil ab, sind Beschriftung und Kreispfeil orange.
fn value_field<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    (label, hover): (&str, &str),
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    unit: &str,
    profile: Option<N>,
) -> bool {
    let deviating = profile.filter(|p| (p.to_f64() - value.to_f64()).abs() > 1e-4);
    let mut changed = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let width = ui.available_width();
        // Feste Höhe: der Kreispfeil darf das Feld nicht verschieben.
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                if let Some(p) = deviating
                    && ui
                        .add(
                            egui::Button::new(egui::RichText::new("⟳").color(PROFILE)).frame(false),
                        )
                        .on_hover_text(tr!(
                            "Auf den Profilwert {value} % zurücksetzen",
                            value = p.to_f64() as f32
                        ))
                        .clicked()
                {
                    *value = p;
                    changed = true;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let text =
                        egui::RichText::new(label)
                            .size(12.5)
                            .color(if deviating.is_some() {
                                PROFILE
                            } else {
                                egui::Color32::from_gray(75)
                            });
                    ui.add(egui::Label::new(text).truncate())
                        .on_hover_text(hover);
                });
            },
        );
        ui.scope(|ui| {
            // Die Werte sind das Wichtigste der Karte: größer und fett.
            let style = ui.style_mut();
            let text = style.drag_value_text_style.clone();
            style.text_styles.insert(text, crate::form::bold(15.0));
            // Sonst ist die Schrift höher als das Feld und rutscht nach unten.
            style.spacing.button_padding.y = 0.0;
            changed |= crate::form::unit_value(ui, value, range, unit, width).changed();
        });
    });
    changed
}

/// Farbe für Werte, die vom Materialprofil abweichen.
const PROFILE: egui::Color32 = egui::Color32::from_rgb(214, 110, 40);

fn parameters(
    ui: &mut egui::Ui,
    power: &mut f32,
    speed: &mut f32,
    passes: &mut u32,
    profile: Option<&MaterialProfile>,
) -> bool {
    let mut changed = false;
    ui.columns(3, |columns| {
        changed |= value_field(
            &mut columns[0],
            (tr("Leistung"), tr("Wie stark der Laser brennt: mehr Leistung schneidet und graviert tiefer, verkohlt aber leichter.")),
            power,
            0.0..=100.0,
            "%",
            profile.map(|p| p.power_percent),
        );
        changed |= value_field(
            &mut columns[1],
            (tr("Tempo"), tr("Wie schnell der Laserkopf fährt: langsamer wirkt tiefer und heißer, schneller schont das Material.")),
            speed,
            0.1..=100.0,
            "%",
            profile.map(|p| p.speed_percent),
        );
        changed |= value_field(
            &mut columns[2],
            (tr("Durchgänge"), tr("Wie oft dieselbe Bahn nacheinander gefahren wird, etwa bei dickem Material.")),
            passes,
            1..=100,
            "",
            None,
        );
    });
    if let Some(p) = profile.filter(|p| !p.additional.is_empty()) {
        crate::form::caption(
            ui,
            tr!(
                "Das Materialprofil hat {count} Parametersätze; alle gelten nur bei der Zuordnung „Einzeln“ oder „Regeln“, hier nur der erste.",
                count = p.set_count()
            ),
        );
    }
    changed
}

/// „Als Profil sichern“; `true` when clicked.
fn store_button_for(
    ui: &mut egui::Ui,
    material: &str,
    thickness: f32,
    operation: Operation,
) -> bool {
    ui.button(tr("Als Profil sichern"))
        .on_hover_text(tr!(
            "Leistung, Geschwindigkeit und Durchgänge als Profil für {material}, {thickness} mm, {operation} in der Materialbibliothek sichern",
            material = material,
            thickness = thickness,
            operation = operation_title(operation)
        ))
        .clicked()
}

/// Message of the last „Als Profil sichern“ of this step (`None`: whole motif).
fn show_profile_status(
    ui: &mut egui::Ui,
    status: Option<&(Option<usize>, Result<String, String>)>,
    step: Option<usize>,
) {
    match status {
        Some((s, Ok(message))) if *s == step => crate::form::caption(ui, message.clone()),
        Some((s, Err(error))) if *s == step => {
            ui.colored_label(WARNING, error);
        }
        _ => {}
    }
}

fn comparison_title(compare: bool, inverted: bool) -> &'static str {
    match (compare, inverted) {
        (false, false) => "=",
        (false, true) => "≠",
        (true, false) => "≤",
        (true, true) => ">",
    }
}

/// Conditions of one rule; all must match (VisiCut FilterSet).
fn filters(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + Copy,
    filters: &mut Vec<Filter>,
    document: &Document,
) -> bool {
    let mut changed = false;
    let mut remove = None;
    if filters.is_empty() {
        crate::form::caption(ui, tr("Ohne Bedingung: alle Objekte"));
    }
    for (i, filter) in filters.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            changed |= filter_attribute(ui, id, i, filter);
            changed |= filter_comparison(ui, id, i, filter);
            if ui
                .button("🗑")
                .on_hover_text(tr("Bedingung entfernen"))
                .clicked()
            {
                remove = Some(i);
            }
        });
        ui.horizontal(|ui| {
            changed |= filter_value(ui, filter, document.suggestions(filter.attribute));
        });
    }
    if let Some(i) = remove {
        filters.remove(i);
        changed = true;
    }
    if ui.button(tr("Bedingung hinzufügen")).clicked() {
        filters.push(Filter {
            attribute: Attribute::Color,
            value: document.first_color("#000000"),
            compare: false,
            inverted: false,
        });
        changed = true;
    }
    changed
}

/// Merkmal der Bedingung `index`; ein anderes setzt Wert und Vergleich zurück.
fn filter_attribute(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    index: usize,
    filter: &mut Filter,
) -> bool {
    let mut changed = false;
    crate::form::Dropdown::from_id_salt(("attribute", id, index))
        .width(120.0)
        .selected_text(filter.attribute.title())
        .show_ui(ui, |ui| {
            for a in Attribute::ALL {
                if ui
                    .selectable_label(filter.attribute == a, a.title())
                    .clicked()
                    && filter.attribute != a
                {
                    *filter = Filter {
                        attribute: a,
                        value: if a == Attribute::StrokeWidth {
                            "0.1".into()
                        } else {
                            String::new()
                        },
                        compare: false,
                        inverted: false,
                    };
                    changed = true;
                }
            }
        });
    changed
}

/// Vergleich der Bedingung `index`; „≤“ und „>“ nur bei der Linienstärke.
fn filter_comparison(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    index: usize,
    filter: &mut Filter,
) -> bool {
    let mut changed = false;
    let mut options = vec![(false, false), (false, true)];
    if filter.attribute == Attribute::StrokeWidth {
        options.extend([(true, false), (true, true)]);
    }
    crate::form::Dropdown::from_id_salt(("comparison", id, index))
        .width(36.0)
        .selected_text(comparison_title(filter.compare, filter.inverted))
        .show_ui(ui, |ui| {
            for (compare, inverted) in options {
                if ui
                    .selectable_label(
                        (filter.compare, filter.inverted) == (compare, inverted),
                        comparison_title(compare, inverted),
                    )
                    .clicked()
                {
                    (filter.compare, filter.inverted) = (compare, inverted);
                    changed = true;
                }
            }
        });
    changed
}

/// Wertfeld einer Bedingung, daneben die Werte aus der SVG zur Auswahl.
fn filter_value(ui: &mut egui::Ui, filter: &mut Filter, suggestions: &[(String, usize)]) -> bool {
    if is_color(filter.attribute) {
        swatch(ui, parse_color(&filter.value));
    }
    let mut changed = ui
        .add(
            egui::TextEdit::singleline(&mut filter.value)
                .hint_text(tr("Wert"))
                .desired_width(110.0),
        )
        .changed();
    // Dezimalkomma annehmen; gespeichert wird wie in VisiCut mit Punkt.
    if changed && filter.attribute == Attribute::StrokeWidth {
        filter.value = filter.value.replace(',', ".");
    }
    if !suggestions.is_empty() {
        ui.menu_button(tr("Werte"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (value, count) in suggestions {
                        ui.horizontal(|ui| {
                            if is_color(filter.attribute) {
                                swatch(ui, parse_color(value));
                            }
                            if ui.button(format!("{value} ({count})")).clicked() {
                                filter.value = value.clone();
                                changed = true;
                                ui.close();
                            }
                        });
                    }
                });
        })
        .response
        .on_hover_text(tr("Werte aus der SVG"));
    }
    changed
}

/// Auswahl des Materials: keines, eines der Bibliothek oder ein eigenes
/// (`own`); `own_material` merkt sich die Wahl „Eigenes Material …“.
fn material_menu(
    ui: &mut egui::Ui,
    library: &Library,
    project: &mut Project,
    own: bool,
    own_material: &mut bool,
) -> bool {
    let mut changed = false;
    // Bei offener Liste filtert getippter Text die Materialien (Enter wählt
    // den ersten Treffer); der Filter gilt nur, solange die Liste offen ist.
    let filter_id = egui::Id::new("material-filter");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let shown = crate::form::Dropdown::from_id_salt("material")
        .width(190.0)
        .selected_text(if own {
            tr("Eigenes Material …")
        } else if project.material.is_empty() {
            tr("Material wählen")
        } else {
            &project.material
        })
        .show_ui(ui, |ui| {
            let enter = ui.input_mut(|i| {
                i.events.retain(|event| match event {
                    egui::Event::Text(text) => {
                        filter.push_str(text);
                        false
                    }
                    egui::Event::Key {
                        key: egui::Key::Backspace,
                        pressed: true,
                        ..
                    } => {
                        filter.pop();
                        false
                    }
                    _ => true,
                });
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
            let needle = filter.to_lowercase();
            let matches: Vec<&str> = library
                .materials
                .iter()
                .map(|m| m.name.as_str())
                .filter(|name| name.to_lowercase().contains(&needle))
                .collect();
            if filter.is_empty() {
                if ui
                    .selectable_label(!own && project.material.is_empty(), tr("Material wählen"))
                    .clicked()
                {
                    project.material.clear();
                    *own_material = false;
                    changed = true;
                }
            } else {
                ui.label(
                    egui::RichText::new(format!("🔍 {filter}")).color(egui::Color32::from_gray(90)),
                );
                if matches.is_empty() {
                    ui.label(
                        egui::RichText::new(tr("Kein Material gefunden"))
                            .color(egui::Color32::from_gray(130)),
                    );
                }
            }
            ui.separator();
            for (index, &name) in matches.iter().enumerate() {
                let label = ui.selectable_label(project.material == name, name);
                if index == 0 && !filter.is_empty() {
                    label.scroll_to_me(None);
                }
                if label.clicked() || (enter && index == 0 && !filter.is_empty()) {
                    select_material(library, project, Some(name));
                    changed = true;
                    if enter {
                        ui.close();
                    }
                }
            }
            ui.separator();
            if ui.selectable_label(own, tr("Eigenes Material …")).clicked() && !own {
                select_material(library, project, None);
                *own_material = true;
                changed = true;
            }
        });
    if shown.inner.is_none() {
        filter.clear();
    }
    ui.data_mut(|d| d.insert_temp(filter_id, filter));
    changed
}

/// Stärke aus den Profilen des Materials (`list`), ohne Profile frei.
fn thickness_choice(ui: &mut egui::Ui, list: Vec<f32>, thickness: &mut f32) -> bool {
    let mut changed = false;
    // Nur Materialien mit echten Stärken zeigen die Auswahl; gibt es nur
    // „Nicht festgelegt“ (z. B. Folien, Beschichtungen), entfällt sie.
    if list.is_empty() {
        changed |= crate::number(ui, tr("Stärke"), thickness, 0.0..=1000.0, " mm");
    } else if list.iter().any(|&t| t > 0.0) {
        let title = |t: f32| {
            if t == 0.0 {
                tr("Nicht festgelegt").to_string()
            } else {
                format!("{t} mm")
            }
        };
        // Bis zu drei Stärken als eigene Knöpfe, mehr (Acryl …) im Menü.
        if list.len() <= 3 {
            crate::form::row(ui, tr("Stärke"), |ui| {
                for &t in &list {
                    if ui
                        .selectable_label(same_thickness(t, *thickness), title(t))
                        .clicked()
                    {
                        *thickness = t;
                        changed = true;
                    }
                }
            });
        } else {
            crate::form::row(ui, tr("Stärke"), |ui| {
                crate::form::Dropdown::from_id_salt("thickness")
                    .width(130.0)
                    .selected_text(title(*thickness))
                    .show_ui(ui, |ui| {
                        for t in list {
                            if ui
                                .selectable_label(same_thickness(t, *thickness), title(t))
                                .clicked()
                            {
                                *thickness = t;
                                changed = true;
                            }
                        }
                    });
            });
        }
    }
    changed
}

/// Material library editor state: draft and selected material.
enum TemplateAction {
    StartRename(String),
    CancelRename,
    Rename(String, String),
    Remove(String),
}

/// Was in der Vorlagenliste angeklickt wurde.
#[derive(Default)]
struct TemplateClicks {
    action: Option<TemplateAction>,
    /// „Übernehmen“: Regeln der Vorlage ins Projekt.
    apply: Option<Predefined>,
    /// Neue Standardvorlage.
    default: Option<mapping::TemplateRef>,
}

/// Name einer Vorlage mit „Übernehmen“, beim Umbenennen einer eigenen
/// (`own`) stattdessen das Namensfeld mit ✔ und ✖.
fn template_name_cell(
    ui: &mut egui::Ui,
    template: &Predefined,
    own: bool,
    renaming: &mut Option<(String, String)>,
    clicks: &mut TemplateClicks,
) {
    match renaming {
        Some((old, new)) if own && *old == template.name => {
            let edit = ui.add(egui::TextEdit::singleline(new).desired_width(260.0));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                if enter || ui.button("✔").on_hover_text(tr("Umbenennen")).clicked() {
                    clicks.action = Some(TemplateAction::Rename(old.clone(), new.clone()));
                }
                if ui.button("✖").on_hover_text(tr("Abbrechen")).clicked() {
                    clicks.action = Some(TemplateAction::CancelRename);
                }
            });
        }
        _ => {
            ui.label(&template.name);
            if ui
                .button(tr("Übernehmen"))
                .on_hover_text(tr("Regeln dieser Vorlage in das Projekt übernehmen"))
                .clicked()
            {
                clicks.apply = Some(template.clone());
            }
        }
    }
}

/// ✏ und 🗑 einer eigenen Vorlage.
fn template_edit_buttons(ui: &mut egui::Ui, name: &str) -> Option<TemplateAction> {
    let mut action = None;
    if ui
        .add(egui::Button::new("✏").frame(false))
        .on_hover_text(tr("Vorlage umbenennen"))
        .clicked()
    {
        action = Some(TemplateAction::StartRename(name.to_string()));
    }
    if ui
        .add(egui::Button::new("🗑").frame(false))
        .on_hover_text(tr("Vorlage löschen"))
        .clicked()
    {
        action = Some(TemplateAction::Remove(name.to_string()));
    }
    action
}

/// „Ähnliche Farben zuordnen“ mit eingerückter Erklärung.
fn similar_colors(ui: &mut egui::Ui, similar: &mut bool) -> bool {
    let changed = ui
        .checkbox(similar, tr("Ähnliche Farben zuordnen"))
        .changed();
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 24,
            ..Default::default()
        })
        .show(ui, |ui| {
            crate::form::caption(
                ui,
                tr("\
                    Farbregeln erfassen auch Farben mit fast gleichem Farbton, z. B. \
                 #ed1c24 als Rot, #00a651 als Grün und #2e3192 als Blau nach einer \
                 Umwandlung von CMYK nach RGB; Grautöne nach Helligkeit."),
            );
        });
    changed
}

/// In den Schritten angeklickte Änderungen, ausgeführt nach der Liste.
#[derive(Default)]
struct StepEdits {
    remove: Option<usize>,
    insert_after: Option<usize>,
    /// Schritt und seine neue Bearbeitung.
    change: Option<(usize, Operation)>,
}

fn object_count(count: usize) -> String {
    if count == 1 {
        tr("1 Objekt").to_owned()
    } else {
        tr!("{count} Objekte", count = count)
    }
}

/// Welche Objekte eine Karte betrifft: je Art und Farbe eine Angabe.
fn step_objects(ui: &mut egui::Ui, groups: &[(Kind, &str, usize)]) {
    const SHOWN: usize = 4;
    ui.horizontal_wrapped(|ui| {
        for (kind, color, count) in groups.iter().take(SHOWN) {
            // Farbfeld und Text gehören zusammen und brechen gemeinsam um.
            let title = crate::assign_ui::title(*kind, color, *count);
            ui.allocate_ui_with_layout(
                egui::vec2(0.0, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if *kind != Kind::Image {
                        swatch(ui, parse_color(color));
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(title)
                                .size(crate::form::CAPTION_SIZE)
                                .color(egui::Color32::from_gray(75)),
                        )
                        .extend(),
                    );
                },
            );
        }
        if groups.len() > SHOWN {
            crate::form::caption(
                ui,
                tr!("und {count} weitere Farben", count = groups.len() - SHOWN),
            );
        }
    });
}

/// Die Schritte in der Reihenfolge, in der der Laser sie ausführt: Gravuren
/// zuerst, Schneiden zuletzt.
fn laser_order(steps: &[JobStep]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..steps.len()).collect();
    order.sort_by_key(|i| {
        Operation::ALL
            .iter()
            .position(|o| *o == steps[*i].operation)
    });
    order
}

/// Symbol des Verfahrens im Kopf seiner Karte.
fn operation_icon(operation: Operation) -> Icon {
    match operation {
        Operation::Cut => Icon::Cut,
        Operation::Engrave => Icon::Engrave,
        Operation::Engrave3d => Icon::Engrave3d,
        Operation::Mark => Icon::Mark,
    }
}

/// Bearbeitung eines Regel-Schritts umschalten; die Bedingungen bleiben.
fn step_operation(ui: &mut egui::Ui, index: usize, step: &JobStep, edits: &mut StepEdits) {
    crate::form::row(ui, tr("Bearbeitung"), |ui| {
        crate::form::Dropdown::from_id_salt(("step-operation", index))
            .selected_text(operation_title(step.operation))
            .show_ui(ui, |ui| {
                for operation in Operation::ALL {
                    if ui
                        .selectable_label(step.operation == operation, operation_title(operation))
                        .clicked()
                    {
                        edits.change = Some((index, operation));
                    }
                }
            })
            .response
            .on_hover_text(tr("Bearbeitung ändern"));
    });
}

/// „Einfügen“ und „Entfernen“ eines Regel-Schritts, rechtsbündig.
fn step_buttons(ui: &mut egui::Ui, index: usize, edits: &mut StepEdits) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        if list_button(ui, Icon::Delete, true, tr("Schritt entfernen")) {
            edits.remove = Some(index);
        }
        let hover = tr("Schritt mit gleicher Bearbeitung darunter einfügen");
        if list_button(ui, Icon::Plus, true, hover) {
            edits.insert_after = Some(index);
        }
    });
}

/// „Rest“ und die Bedingungen eines Regel-Schritts.
fn step_conditions(
    ui: &mut egui::Ui,
    index: usize,
    step: &mut JobStep,
    document: &Document,
) -> bool {
    let mut changed = false;
    if ui
        .checkbox(&mut step.rest, tr("Rest: alle übrigen Objekte"))
        .changed()
    {
        step.filters = if step.rest { None } else { Some(Vec::new()) };
        step.alternatives.clear();
        step.objects.clear();
        changed = true;
    }
    if let Some(list) = &mut step.filters {
        changed |= filters(ui, ("step", index), list, document);
        for (j, list) in step.alternatives.iter_mut().enumerate() {
            crate::form::caption(ui, tr("oder"));
            changed |= filters(ui, ("step-or", index, j), list, document);
        }
        // Ohne Bedingung träfe die Alternative auf alles zu.
        step.alternatives.retain(|list| !list.is_empty());
        if ui
            .button(tr("Oder-Bedingung hinzufügen"))
            .on_hover_text(tr(
                "Objekte, auf die diese Bedingung zutrifft, gehören ebenfalls zum Schritt",
            ))
            .clicked()
        {
            step.alternatives.push(vec![Filter {
                attribute: Attribute::Color,
                value: document.first_color("#000000"),
                compare: false,
                inverted: false,
            }]);
            changed = true;
        }
    }
    changed
}

/// Weitere Parametersätze eines Schritts (bis 16 insgesamt), neue als Kopie
/// des ersten.
fn additional_parameter_sets(ui: &mut egui::Ui, step: &mut JobStep) -> bool {
    let mut changed = false;
    let first = ParameterSet {
        power_percent: step.power_percent,
        speed_percent: step.speed_percent,
        passes: step.passes,
    };
    let mut drop = None;
    for (j, set) in step.additional.iter_mut().enumerate() {
        ui.label(tr!("Parametersatz {number}", number = j + 2));
        changed |= parameters(
            ui,
            &mut set.power_percent,
            &mut set.speed_percent,
            &mut set.passes,
            None,
        );
        if ui.button(tr("Parametersatz entfernen")).clicked() {
            drop = Some(j);
        }
    }
    if let Some(j) = drop {
        step.additional.remove(j);
        changed = true;
    }
    if step.additional.len() < 15 && ui.button(tr("Weiteren Parametersatz")).clicked() {
        step.additional.push(first);
        changed = true;
    }
    changed
}

/// Rasteroptionen eines Gravur-Schritts, sonst „Nur Umriss“.
fn step_options(ui: &mut egui::Ui, index: usize, step: &mut JobStep, expert: bool) -> bool {
    if step.operation.is_raster() {
        raster_options(
            ui,
            ("step", index),
            &mut step.raster,
            step.operation,
            expert,
        )
    } else if !expert {
        if step.outline {
            expert_hint(ui);
        }
        false
    } else {
        ui.checkbox(&mut step.outline, tr("Nur Umriss"))
            .on_hover_text(tr("Schneidet nur den Rand der Fläche, die alle Objekte dieses Schritts zusammen bedecken (VisiCut „Kontur“): Überlappungen und innere Linien entfallen, Bilder zählen als Rechteck."))
            .changed()
    }
}

struct Editor {
    draft: Vec<Material>,
    selected: usize,
}

pub struct JobUi {
    /// Editable library of the LTT (FAU catalogue or the user's own).
    pub library: Library,
    custom: bool,
    /// Auch die Einstellungen für Profis zeigen (Schalter „Profi“).
    pub expert: bool,
    /// „Materialtest …“ wurde geklickt.
    pub ask_material_test: bool,
    /// "Eigenes Material …" was chosen; keeps the name field while it is empty.
    own_material: bool,
    editor: Option<Editor>,
    document: Document,
    /// Objekt, das über das Kontextmenü gelöscht werden soll.
    delete_object: Option<usize>,
    /// Objekt unter der Maus, in der Liste oder auf der Arbeitsfläche (in
    /// diesem Bild); die Arbeitsfläche hebt es hervor.
    pub hovered_object: Option<usize>,
    /// Objekt unter der Maus auf der Arbeitsfläche (setzt die Arbeitsfläche);
    /// seine Zeile gilt als ausgewählt und wird ins Bild geholt.
    pub canvas_hover: Option<usize>,
    /// Objekte des Schritts, dessen Karte unter der Maus liegt (in diesem
    /// Bild); die Arbeitsfläche hebt sie hervor.
    pub step_hover: Vec<usize>,
    /// Zeile unter der Maus im vorigen Bild.
    list_hover: Option<usize>,
    scrolled_to: Option<usize>,
    /// In der Objektliste gewählte Objekte (aufsteigend); eine Zuordnung
    /// gilt für alle.
    selected_objects: Vec<usize>,
    /// Zuletzt angeklickte Zeile, Anfang eines Shift-Bereichs.
    selection_anchor: Option<usize>,
    /// Own mapping templates and the default for new projects.
    templates: Templates,
    /// Schritt, dessen Karte aufgeklappt ist.
    open_step: Option<usize>,
    /// Name field of „Als Vorlage sichern“.
    template_name: String,
    /// Own template being renamed: old name and the edited one.
    renaming: Option<(String, String)>,
    /// Result of the last template action.
    template_status: Option<Result<String, String>>,
    /// Result of „Als Profil sichern“: the step (`None` for the whole motif)
    /// and the message.
    profile_status: Option<(Option<usize>, Result<String, String>)>,
}

impl JobUi {
    pub fn load() -> (Self, Option<String>) {
        let (library, custom, mut error) = match Library::load(&device::config_dir()) {
            Ok((library, custom)) => (library, custom, None),
            Err(e) => (Library::bundled(), false, Some(e.to_string())),
        };
        let templates = Templates::load(&device::config_dir()).unwrap_or_else(|e| {
            error = Some(
                error
                    .take()
                    .map_or(e.to_string(), |first| format!("{first}; {e}")),
            );
            Templates::default()
        });
        (Self::new(library, custom, templates), error)
    }

    /// Ohne Konfigurationsverzeichnis: FAU-Katalog, keine eigenen Vorlagen.
    #[cfg(test)]
    pub fn bundled() -> Self {
        Self::new(Library::bundled(), false, Templates::default())
    }

    fn new(library: Library, custom: bool, templates: Templates) -> Self {
        Self {
            library,
            custom,
            expert: true,
            ask_material_test: false,
            own_material: false,
            editor: None,
            document: Document::default(),
            delete_object: None,
            hovered_object: None,
            canvas_hover: None,
            step_hover: Vec::new(),
            list_hover: None,
            scrolled_to: None,
            selected_objects: Vec::new(),
            selection_anchor: None,
            templates,
            open_step: None,
            template_name: String::new(),
            renaming: None,
            template_status: None,
            profile_status: None,
        }
    }

    /// Profiles of the lasercutter used for presets and the material choice.
    pub fn active(&self) -> &Library {
        &self.library
    }

    pub fn material(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        let before = (project.material.clone(), project.thickness_mm);
        let library = &self.library;
        let library_material = find_material(library, &project.material).is_some();
        // Solange das Namensfeld bearbeitet wird, bleibt es stehen, auch wenn
        // der getippte Name (etwa „PE“) einem Material der Bibliothek gleicht.
        let name_id = egui::Id::new("own-material-name");
        if ui.memory(|m| m.has_focus(name_id)) {
            self.own_material = true;
        } else if library_material {
            self.own_material = false;
        }
        let own = self.own_material || (!library_material && !project.material.is_empty());
        crate::form::row(ui, tr("Material"), |ui| {
            *dirty |= material_menu(ui, library, project, own, &mut self.own_material);
        });
        if own {
            crate::form::row(ui, tr("Bezeichnung"), |ui| {
                *dirty |= ui
                    .add(
                        egui::TextEdit::singleline(&mut project.material)
                            .id(name_id)
                            .hint_text(tr("Eigenes Material"))
                            .desired_width(190.0),
                    )
                    .changed();
            });
        }
        let list = find_material(library, &project.material)
            .map(thicknesses)
            .unwrap_or_default();
        *dirty |= thickness_choice(ui, list, &mut project.thickness_mm);
        if (project.material.clone(), project.thickness_mm) != before {
            // Das Materialprofil ist der Standard; Abweichungen zeigt die
            // Bearbeitung orange an.
            apply_presets(library, project);
        }
        if !project.material.is_empty()
            && preset(library, project, project.operation).is_none()
            && project.steps.is_empty()
        {
            crate::form::caption(
                ui,
                tr("Kein Profil für diese Kombination; Parameter manuell eingeben."),
            );
        }
        if let Some(hazard) = visicut_core::materials::hazard(&project.material) {
            ui.colored_label(crate::form::ALERT_RED, format!("⚠ {hazard}"));
        } else if own {
            ui.colored_label(WARNING, tr("⚠ Nicht jedes Material darf in den Laser. PVC, Vinyl und viele Kunstleder setzen giftige, ätzende Gase frei. Im Zweifel vorher im FabLab fragen."));
        }
        if ui
            .add_enabled(
                !project.material.trim().is_empty(),
                egui::Button::new(tr("Materialtest …")),
            )
            .on_hover_text(tr(
                "Testraster lasern und das beste Feld als Profil für dieses Material sichern",
            ))
            .on_disabled_hover_text(tr("Zuerst ein Material wählen"))
            .clicked()
        {
            self.ask_material_test = true;
        }
    }

    /// In „Einzeln“ gewählte Objekte, aufsteigend.
    pub fn selected_objects(&self) -> &[usize] {
        &self.selected_objects
    }

    /// Klick auf der Arbeitsfläche: `object` allein wählen, mit `toggle`
    /// (⌘/Strg oder Shift) hinzufügen oder entfernen; ein Klick neben die
    /// Objekte hebt die Auswahl auf.
    pub fn click_object(&mut self, object: Option<usize>, toggle: bool) {
        match object {
            Some(i) if toggle => {
                click_selection(
                    &mut self.selected_objects,
                    &mut self.selection_anchor,
                    i,
                    true,
                    false,
                );
            }
            Some(i) => {
                self.selected_objects = vec![i];
                self.selection_anchor = Some(i);
            }
            None if toggle => {}
            None => self.clear_object_selection(),
        }
    }

    /// Rechtsklick: ein nicht gewähltes Objekt wird allein gewählt, damit das
    /// Kontextmenü für das Objekt unter der Maus gilt.
    pub fn context_object(&mut self, object: usize) {
        if !self.selected_objects.contains(&object) {
            self.click_object(Some(object), false);
        }
    }

    pub fn clear_object_selection(&mut self) {
        self.selected_objects.clear();
        self.selection_anchor = None;
    }

    /// Ordnet alle gewählten Objekte `operation` zu (`None`: ignorieren).
    pub fn assign_selected(&self, project: &mut Project, operation: Option<Operation>) {
        assign_all(self.active(), project, &self.selected_objects, operation);
    }

    /// Objekt, das im Kontextmenü der Objektliste gelöscht wurde.
    pub fn take_deleted_object(&mut self) -> Option<usize> {
        self.delete_object.take()
    }

    /// Materialbibliothek eines FabLabs: ersetzt die bisherige und wird gesichert.
    pub fn adopt_library(&mut self, library: Library) -> Result<(), String> {
        library.save(&device::config_dir())?;
        self.library = library;
        self.custom = true;
        // Eine offene Bearbeitung zeigt die neue Bibliothek.
        self.editor = None;
        Ok(())
    }

    /// Zuordnungen eines FabLabs als Vorlagen; gleichnamige werden ersetzt,
    /// damit eine neue Fassung die alte ablöst.
    pub fn adopt_templates(&mut self, templates: Vec<Predefined>) -> Result<usize, String> {
        let mut count = 0;
        for template in templates {
            if self.templates.store(template).is_ok() {
                count += 1;
            }
        }
        self.templates.save(&device::config_dir())?;
        Ok(count)
    }

    pub fn apply_preset_to(&self, project: &mut Project, index: usize) {
        apply_step_preset(self.active(), project, index);
    }

    /// Neu geladene Zeichnungen beginnen mit „Regeln“ (Standardvorlage),
    /// wenn die Datei keine eigene Zuordnung mitbringt.
    pub fn start_with_rules(&self, project: &mut Project) {
        if !project.svg.is_empty() && project.steps.is_empty() {
            let template = self.templates.default_template();
            set_mode(self.active(), project, AssignmentMode::Rules, 0, &template);
        }
    }

    /// Opens the material library editor (also from the menu, Ctrl+Shift+M).
    pub fn open_library(&mut self) {
        if self.editor.is_none() {
            self.editor = Some(Editor {
                draft: self.library.materials.clone(),
                selected: 0,
            });
        }
    }

    /// Abschnitte wie im macOS-Inspektor: Objektzuordnung, bei Regeln
    /// „Regeln“ und „Ignorieren“, danach die Bearbeitung (gesamtes Motiv
    /// oder ein Abschnitt je Schritt).
    pub fn processing(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        if self.document.refresh(&project.svg) {
            // Andere Objekte: die alte Auswahl passt nicht mehr.
            self.clear_object_selection();
        }
        // Ohne Zeichnung gibt es noch nichts zuzuordnen; die nächste beginnt
        // mit „Regeln“.
        let empty = project.svg.is_empty();
        let rules = empty || assignment_mode(project) == AssignmentMode::Rules;
        let mode = assignment_mode(project);
        let help = |ui: &mut egui::Ui| {
            crate::form::help(ui, |ui| {
                if rules {
                    rules_help(ui);
                } else if mode == AssignmentMode::Whole {
                    crate::form::caption(
                        ui,
                        tr("Alles in der Zeichnung wird gleich bearbeitet, egal in welcher Farbe."),
                    );
                } else {
                    crate::form::caption(
                        ui,
                        tr(
                            "Jedes Objekt bekommt seine Bearbeitung einzeln: in der Liste oder mit Rechtsklick auf der Arbeitsfläche.",
                        ),
                    );
                }
            });
        };
        crate::form::section_with(ui, tr("Objektzuordnung"), help, |ui| {
            if project.part_count() > 1 {
                crate::form::caption(
                    ui,
                    tr!(
                        "Gilt für das gewählte Teil „{name}“.",
                        name = crate::part_title(&project.part_name, project.active_part)
                    ),
                );
            }
            let mode = if empty {
                AssignmentMode::Rules
            } else {
                assignment_mode(project)
            };
            let options = AssignmentMode::ALL.map(|m| (m, m.title()));
            let chosen = ui
                .add_enabled_ui(!empty, |ui| crate::form::segmented(ui, mode, &options))
                .inner;
            if let Some(candidate) = chosen {
                let count = self.document.objects.len();
                let template = self.templates.default_template();
                set_mode(self.active(), project, candidate, count, &template);
                *dirty = true;
            }
            // A click above may have changed the mode.
            match assignment_mode(project) {
                AssignmentMode::Whole => {}
                AssignmentMode::Rules if empty => {}
                AssignmentMode::Rules => self.open_objects(ui, project, dirty),
                AssignmentMode::Objects => self.objects(ui, project, dirty),
            }
        });
        if empty {
            return;
        }
        match assignment_mode(project) {
            AssignmentMode::Whole => {
                crate::form::section(ui, tr("Bearbeitung · gesamtes Motiv"), |ui| {
                    self.whole(ui, project, dirty);
                });
            }
            AssignmentMode::Objects => self.steps(ui, project, dirty),
            AssignmentMode::Rules => self.steps(ui, project, dirty),
        }
    }

    /// Objekte, die zu keiner Regel passen: je Farbe eine Wahl, die sofort
    /// gilt. Unter der Maus sind sie auf der Arbeitsfläche hervorgehoben.
    fn open_objects(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        // Hält die offenen Gruppen aktuell.
        let _ = self.document.selections(project);
        if self.document.unmatched == 0 {
            return;
        }
        ui.add_space(4.0);
        let hint = mapping::unmatched_hint(self.document.unmatched);
        ui.colored_label(WARNING, format!("⚠ {hint}"));
        let choice = crate::assign_ui::open_groups(ui, &self.document.open);
        if let Some(group) = choice.hovered.and_then(|i| self.document.open.get(i)) {
            self.step_hover = group.objects.clone();
        }
        if let Some((index, answer)) = choice.chosen
            && let Some(group) = self.document.open.get(index)
        {
            *dirty |= match answer {
                Some(operation) => unassigned::assign(project, group, operation, |p| {
                    default_step(self.active(), p, operation)
                }),
                None => unassigned::ignore(project, group),
            };
        }
        // Bei vielen Farben alles auf einmal.
        if self.document.open.len() != 1
            && ui
                .button(tr("Rest schneiden"))
                .on_hover_text(tr(
                    "Fügt einen Schritt hinzu, der alle übrigen Objekte schneidet",
                ))
                .clicked()
        {
            *dirty |= cut_rest(self.active(), project);
        }
    }

    /// One operation and its parameters for the whole motif.
    fn whole(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        if operation_selector(ui, project) {
            // Das Materialprofil ist der Standard.
            apply_presets(self.active(), project);
            *dirty = true;
        }
        let profile = preset(self.active(), project, project.operation).cloned();
        let changed = parameters(
            ui,
            &mut project.power_percent,
            &mut project.speed_percent,
            &mut project.passes,
            profile.as_ref(),
        );
        *dirty |= changed;
        let candidate = whole_profile(project);
        if offers_profile(project, profile.as_ref(), &candidate, true)
            && store_button_for(
                ui,
                &project.material,
                project.thickness_mm,
                project.operation,
            )
        {
            self.profile_status = Some((None, self.store_profile(project, candidate, true)));
        } else if changed {
            self.profile_status = None;
        }
        show_profile_status(ui, self.profile_status.as_ref(), None);
        if project.operation.is_raster() {
            *dirty |= raster_options(
                ui,
                "whole",
                &mut project.raster,
                project.operation,
                self.expert,
            );
        }
    }

    /// Individual assignment: one row per SVG object.
    fn objects(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        if let Some(e) = &self.document.error {
            ui.colored_label(WARNING, e);
        }
        if self.document.objects.is_empty() {
            crate::form::caption(ui, tr("Keine auswählbaren Objekte in der SVG."));
            return;
        }
        let library = &self.library;
        let count = self.document.objects.len();
        self.selected_objects.retain(|o| *o < count);
        let selection = self.selected_objects.clone();
        let mut clear = false;
        if selection.len() > 1 {
            // Muss in die feste Breite der Seitenleiste passen; bricht sonst um.
            ui.horizontal_wrapped(|ui| {
                ui.label(tr!("{count} gewählt:", count = selection.len()));
                crate::form::Dropdown::from_id_salt("objects-selection")
                    .width(90.0)
                    .selected_text(tr("Zuordnen"))
                    .show_ui(ui, |ui| {
                        let options = Operation::ALL.map(Some);
                        for candidate in options.into_iter().chain([None]) {
                            if ui
                                .selectable_label(false, assignment_title(candidate))
                                .clicked()
                            {
                                assign_all(library, project, &selection, candidate);
                                *dirty = true;
                            }
                        }
                    });
                clear = ui
                    .button(tr("Aufheben"))
                    .on_hover_text(tr("Auswahl aufheben (Esc)"))
                    .clicked();
            });
        } else if count > 1 {
            crate::form::caption(
                ui,
                tr(
                    "Mehrere Objekte wählen: ⌘/Strg- oder Shift-Klick, in der Liste oder auf der Arbeitsfläche.",
                ),
            );
        }
        let mut clicked = None;
        let mut row_hover = None;
        if self.canvas_hover.is_none() {
            self.scrolled_to = None;
        }
        // Wächst bis zu fünf Zeilen mit, darüber scrollt die Liste.
        let row = ui.spacing().interact_size.y + 2.0 + ui.spacing().item_spacing.y;
        egui::ScrollArea::vertical()
            .id_salt("objects")
            .max_height(5.0 * row)
            .show(ui, |ui| {
                for (i, row) in self.document.objects.iter().enumerate() {
                    let chosen = selection.contains(&i);
                    // Hervorgehoben: gewählt oder unter der Maus (Liste oder
                    // Arbeitsfläche).
                    let hovered = self.canvas_hover == Some(i) || self.list_hover == Some(i);
                    let fill = if chosen {
                        ui.visuals().selection.bg_fill.gamma_multiply(0.8)
                    } else if hovered {
                        ui.visuals().selection.bg_fill.gamma_multiply(0.45)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    // Die Zuordnung einer gewählten Zeile gilt für die ganze Auswahl.
                    let targets: Vec<usize> = if chosen { selection.clone() } else { vec![i] };
                    let line = egui::Frame::new()
                        .fill(fill)
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(4, 1))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                swatch(ui, row.color);
                                let current = assignment(project, i);
                                crate::form::Dropdown::from_id_salt(("object", i))
                                    .width(90.0)
                                    .selected_text(assignment_title(current))
                                    .show_ui(ui, |ui| {
                                        let options = Operation::ALL.map(Some);
                                        for candidate in options.into_iter().chain([None]) {
                                            let differs = targets
                                                .iter()
                                                .any(|o| assignment(project, *o) != candidate);
                                            if ui
                                                .selectable_label(
                                                    current == candidate,
                                                    assignment_title(candidate),
                                                )
                                                .clicked()
                                                && differs
                                            {
                                                assign_all(library, project, &targets, candidate);
                                                *dirty = true;
                                            }
                                        }
                                    });
                                let label = ui
                                    .add(
                                        egui::Label::new(&row.label)
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text(&row.label);
                                if label.clicked() {
                                    clicked = Some(i);
                                }
                                label.context_menu(|ui| {
                                    if ui.button(tr("Objekt löschen")).clicked() {
                                        self.delete_object = Some(i);
                                    }
                                });
                            })
                        });
                    if line.response.contains_pointer() {
                        row_hover = Some(i);
                    }
                    // Steht die Maus auf der Arbeitsfläche, die Zeile ins Bild holen.
                    if self.canvas_hover == Some(i) && self.scrolled_to != Some(i) {
                        line.response.scroll_to_me(Some(egui::Align::Center));
                        self.scrolled_to = Some(i);
                    }
                }
            });
        if clear {
            self.clear_object_selection();
        }
        if let Some(i) = clicked {
            let modifiers = ui.input(|input| input.modifiers);
            click_selection(
                &mut self.selected_objects,
                &mut self.selection_anchor,
                i,
                modifiers.command,
                modifiers.shift,
            );
        }
        self.list_hover = row_hover;
        self.hovered_object = row_hover.or(self.canvas_hover);
    }

    /// Einstellungen → Job, „Regeln und Vorlagen“: alle Vorlagen in einer
    /// Liste (Standard, übernehmen, eigene umbenennen oder löschen), darunter
    /// Sichern der aktuellen Regeln, Import aus VisiCut und Farbtoleranz.
    pub fn rules_settings(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        crate::form::caption(
            ui,
            tr("\
                Jeder Schritt bearbeitet die Objekte, die alle Bedingungen erfüllen. \
             Ein Objekt kann mehrere Schritte durchlaufen; „Rest“ erfasst alles, \
             was sonst nicht bearbeitet oder ignoriert wird."),
        );
        ui.add_space(6.0);
        let clicks = self.template_list(ui);
        if let Some(template) = clicks.apply {
            apply_predefined(self.active(), project, &template);
            *dirty = true;
        }
        if let Some(reference) = clicks.default {
            self.templates.default = Some(reference);
            self.finish_template_change(Ok(()), tr("Standardvorlage gesichert").into());
        }
        if let Some(action) = clicks.action {
            self.template_action(action);
        }
        ui.add_space(8.0);
        let rules = assignment_mode(project) == AssignmentMode::Rules;
        self.template_store_row(ui, project, rules);
        crate::form::caption(
            ui,
            if rules {
                tr("\
                    Eine Vorlage enthält die Regel-Schritte mit Bedingungen und Verfahren sowie \
                 die Ignorierregeln, aber keine Leistung oder Geschwindigkeit: Diese kommen \
                 weiter aus dem Materialprofil.")
            } else {
                tr("Zum Sichern einer Vorlage unter „Vorbereiten“ die Zuordnung „Regeln“ wählen.")
            },
        );
        match &self.template_status {
            Some(Ok(message)) => crate::form::caption(ui, message.clone()),
            Some(Err(error)) => {
                ui.colored_label(WARNING, error);
            }
            None => {}
        }
        ui.add_space(8.0);
        *dirty |= similar_colors(ui, &mut project.similar_colors);
    }

    /// Tabelle aller Vorlagen; liefert, was darin angeklickt wurde.
    fn template_list(&mut self, ui: &mut egui::Ui) -> TemplateClicks {
        let templates = self.templates.all();
        let mut clicks = TemplateClicks::default();
        egui::Grid::new("templates")
            .num_columns(4)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for title in [tr("Standard"), tr("Vorlage"), "", ""] {
                    ui.label(egui::RichText::new(title).color(egui::Color32::from_gray(110)));
                }
                ui.end_row();
                for (reference, template) in &templates {
                    let selected = self.templates.is_default(reference);
                    if ui
                        .radio(selected, "")
                        .on_hover_text(tr("Standard für neue Projekte"))
                        .clicked()
                        && !selected
                    {
                        clicks.default = Some(reference.clone());
                    }
                    let own = matches!(reference, mapping::TemplateRef::Own(_));
                    template_name_cell(ui, template, own, &mut self.renaming, &mut clicks);
                    ui.horizontal(|ui| {
                        if own
                            && self.renaming.is_none()
                            && let Some(action) = template_edit_buttons(ui, &template.name)
                        {
                            clicks.action = Some(action);
                        }
                    });
                    ui.end_row();
                }
            });
        clicks
    }

    /// Führt Umbenennen oder Löschen einer eigenen Vorlage aus.
    fn template_action(&mut self, action: TemplateAction) {
        match action {
            TemplateAction::StartRename(name) => self.renaming = Some((name.clone(), name)),
            TemplateAction::CancelRename => self.renaming = None,
            TemplateAction::Rename(old, new) => {
                let result = self.templates.rename(&old, &new);
                if result.is_ok() {
                    self.renaming = None;
                }
                let message = tr!("Vorlage „{name}“ umbenannt", name = new.trim());
                self.finish_template_change(result, message);
            }
            TemplateAction::Remove(name) => {
                self.templates.remove(&name);
                self.finish_template_change(Ok(()), tr!("Vorlage „{name}“ gelöscht", name = name));
            }
        }
    }

    /// Namensfeld mit „Als Vorlage sichern“ (nur bei Regeln) und Import aus VisiCut.
    fn template_store_row(&mut self, ui: &mut egui::Ui, project: &Project, rules: bool) {
        // Aktuelle Regeln als eigene Vorlage sichern oder aus VisiCut holen.
        let name = self.template_name.trim().to_string();
        let exists = self.templates.own.iter().any(|p| p.name == name);
        ui.horizontal(|ui| {
            ui.add_enabled(
                rules,
                egui::TextEdit::singleline(&mut self.template_name)
                    .hint_text(tr("Name der Vorlage"))
                    .desired_width(220.0),
            );
            let title = if exists {
                tr("Vorlage ersetzen")
            } else {
                tr("Als Vorlage sichern")
            };
            if ui
                .add_enabled(rules && !name.is_empty(), egui::Button::new(title))
                .clicked()
            {
                let template = Predefined::from_project(&name, project);
                let result = self.templates.store(template);
                self.finish_template_change(result, tr!("Vorlage „{name}“ gesichert", name = name));
            }
            if ui
                .button(tr("Aus VisiCut importieren …"))
                .on_hover_text(tr(
                    "Zuordnungen (mappings/*.xml) aus VisiCut-Einstellungen oder einem \
                     .vcsettings-Archiv",
                ))
                .clicked()
                && let Some(paths) = rfd::FileDialog::new()
                    .add_filter(tr("VisiCut-Zuordnungen"), &["xml", "vcsettings", "zip"])
                    .pick_files()
            {
                self.import_templates(&paths);
            }
        });
    }

    fn import_templates(&mut self, paths: &[std::path::PathBuf]) {
        let mut names = Vec::new();
        let mut warnings = Vec::new();
        for path in paths {
            let file_name = path.file_name().unwrap_or_default().to_string_lossy();
            let imported = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    visicut_core::import::import_templates(&bytes, &file_name).map_err(String::from)
                });
            match imported {
                Ok((templates, notes)) => {
                    warnings.extend(notes);
                    for mut template in templates {
                        // Eigene Vorlagen gleichen Namens bleiben erhalten.
                        template.name = self.templates.free_name(&template.name);
                        names.push(template.name.clone());
                        if let Err(e) = self.templates.store(template) {
                            warnings.push(e.to_string());
                        }
                    }
                }
                Err(e) => warnings.push(format!("{file_name}: {e}")),
            }
        }
        if names.is_empty() {
            self.template_status = Some(Err(warnings.join("; ")));
            return;
        }
        let mut message = tr!("Importiert: {names}", names = names.join(", "));
        if !warnings.is_empty() {
            message = format!("{message}. {}", warnings.join("; "));
        }
        self.finish_template_change(Ok(()), message);
    }

    /// Sichert die Vorlagen nach einer Änderung und zeigt das Ergebnis.
    fn finish_template_change(
        &mut self,
        result: Result<(), mapping::MappingError>,
        message: String,
    ) {
        self.template_status = Some(
            result
                .and_then(|()| self.templates.save(&device::config_dir()))
                .map(|()| message)
                .map_err(String::from),
        );
    }

    fn steps(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        let selections = self.document.selections(project);
        if let Err(e) = &selections {
            ui.colored_label(WARNING, e);
        }
        let mut edits = StepEdits::default();
        let mut store = None;
        let mut clear_status = false;
        let expert = self.expert;
        let mut number = 0;
        for i in laser_order(&project.steps) {
            let objects = match &selections {
                Ok(s) => s.get(i).map_or(0, Vec::len),
                Err(_) if !is_rule(&project.steps[i]) => project.steps[i].objects.len(),
                Err(_) => 0,
            };
            // In „Einzeln“ nur Verfahren, denen Objekte zugeordnet sind; die
            // Einstellungen der übrigen bleiben erhalten.
            if objects == 0 && assignment_mode(project) == AssignmentMode::Objects {
                continue;
            }
            let profile = preset(self.active(), project, project.steps[i].operation).cloned();
            let candidate = step_profile(project, &project.steps[i]);
            let offered = offers_profile(project, profile.as_ref(), &candidate, false);
            let (material, thickness) = (project.material.clone(), project.thickness_mm);
            let step = &mut project.steps[i];
            let open = self.open_step == Some(i);
            // Ohne Objekte läuft der Schritt nicht: nur ein blasser Kopf.
            let idle = objects == 0 && selections.is_ok();
            number += 1;
            let title = format!("{number}. {}", operation_title(step.operation));
            let selected: &[usize] = match &selections {
                Ok(s) => s.get(i).map_or(&[], Vec::as_slice),
                Err(_) => &[],
            };
            let status = self.profile_status.as_ref();
            let mut toggled = false;
            let card = egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 10,
                    top: 6,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    toggled = crate::form::color_card(
                        ui,
                        crate::preview_ui::operation_color(step.operation),
                        operation_icon(step.operation),
                        (&title, &object_count(objects)),
                        open,
                        idle,
                        |ui| {
                            // Immer sichtbar: Objekte, Werte, Hinweise dazu
                            // und das Sichern.
                            step_objects(ui, &self.document.summary(selected));
                            let mut changed = parameters(
                                ui,
                                &mut step.power_percent,
                                &mut step.speed_percent,
                                &mut step.passes,
                                profile.as_ref(),
                            );
                            if step.operation == Operation::Mark && step.power_percent == 0.0 {
                                crate::form::caption(
                                    ui,
                                    tr("Zum Markieren zuerst eine eigene Leistung einstellen."),
                                );
                            }
                            if !open && !step.additional.is_empty() {
                                crate::form::caption(
                                    ui,
                                    tr!(
                                        "{count} Parametersätze",
                                        count = step.additional.len() + 1
                                    ),
                                );
                            }
                            if offered && store_button_for(ui, &material, thickness, step.operation)
                            {
                                store = Some((i, candidate));
                            }
                            show_profile_status(ui, status, Some(i));
                            if open {
                                ui.add_space(4.0);
                                if is_rule(step) {
                                    step_operation(ui, i, step, &mut edits);
                                    *dirty |= step_conditions(ui, i, step, &self.document);
                                }
                                *dirty |= step_options(ui, i, step, expert);
                                if expert || !step.additional.is_empty() {
                                    changed |= additional_parameter_sets(ui, step);
                                }
                                if is_rule(step) {
                                    step_buttons(ui, i, &mut edits);
                                }
                            }
                            if changed && store.is_none() {
                                clear_status |= status.is_some_and(|s| s.0 == Some(i));
                            }
                            *dirty |= changed;
                        },
                    );
                });
            if card.response.contains_pointer() {
                self.step_hover = selected.to_vec();
            }
            if toggled {
                self.open_step = (!open).then_some(i);
            }
        }
        // Ein eingefügter Schritt braucht als Erstes Bedingungen.
        if let Some(i) = edits.insert_after {
            self.open_step = Some(i + 1);
        } else if edits.remove.is_some() {
            self.open_step = None;
        }
        if let Some((i, candidate)) = store {
            let result = self.store_profile(project, candidate, false);
            self.profile_status = Some((Some(i), result));
        } else if clear_status {
            self.profile_status = None;
        }
        *dirty |= self.apply_step_edits(project, edits);
    }

    /// Ändert, ergänzt oder entfernt die angeklickten Schritte; `true`, wenn
    /// sich etwas geändert hat.
    fn apply_step_edits(&self, project: &mut Project, edits: StepEdits) -> bool {
        let mut changed = false;
        if let Some((i, operation)) = edits.change
            && project.steps[i].operation != operation
        {
            // Bedingungen bleiben, Leistung und Tempo kommen aus dem Profil.
            let old = project.steps[i].clone();
            project.steps[i] = JobStep {
                filters: old.filters,
                alternatives: old.alternatives,
                rest: old.rest,
                ..default_step(self.active(), project, operation)
            };
            changed = true;
        }
        // Mehr Schritte ließen sich nicht mehr sichern und öffnen.
        if let Some(i) = edits.insert_after
            && project.steps.len() < visicut_core::project::MAX_STEPS
        {
            let step = JobStep {
                filters: Some(Vec::new()),
                ..default_step(self.active(), project, project.steps[i].operation)
            };
            project.steps.insert(i + 1, step);
            changed = true;
        }
        if let Some(i) = edits.remove {
            project.steps.remove(i);
            changed = true;
        }
        changed
    }

    /// Einstellungen → Job, „Ignorieren“: Objekte, die kein Schritt bearbeitet.
    pub fn ignore_rules(&mut self, ui: &mut egui::Ui, project: &mut Project, dirty: &mut bool) {
        let mut remove = None;
        for (i, list) in project.ignore_filters.iter_mut().enumerate() {
            let removed = crate::form::row(ui, tr!("Regel {number}", number = i + 1), |ui| {
                ui.add(egui::Button::new("🗑").frame(false))
                    .on_hover_text(tr("Ignorierregel entfernen"))
                    .clicked()
            });
            if removed {
                remove = Some(i);
            }
            *dirty |= filters(ui, ("ignore", i), list, &self.document);
        }
        if let Some(i) = remove {
            project.ignore_filters.remove(i);
            *dirty = true;
        }
        if ui.button(tr("Ignorierregel hinzufügen")).clicked() {
            project.ignore_filters.push(vec![Filter {
                attribute: Attribute::Color,
                value: self.document.first_color("#0000ff"),
                compare: false,
                inverted: false,
            }]);
            *dirty = true;
        }
    }

    /// Seite „Einstellungen → Materialien“; Änderungen bleiben ein Entwurf
    /// bis „Sichern“.
    pub fn library_page(&mut self, ui: &mut egui::Ui, status: &mut String) {
        self.open_library();
        let Some(Editor {
            mut draft,
            mut selected,
        }) = self.editor.take()
        else {
            return;
        };
        // Liste und Profile füllen die Seite; ihre Symbolleisten sitzen unten
        // über den Knöpfen (Importieren … Sichern), Platz für diese bleibt frei.
        let spacing = ui.spacing().item_spacing.y;
        let row = ui.spacing().interact_size.y;
        // Unten: Trennlinie und die Knopfzeile.
        let columns = (ui.available_height() - row - 6.0 * spacing - 8.0).max(240.0);
        let footer = 28.0 + spacing;
        egui::ScrollArea::vertical()
            .id_salt("material_library")
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    material_list(ui, &mut draft, &mut selected, columns - footer);
                    column_rule(ui, columns);
                    material_details(ui, draft.get_mut(selected), columns - footer);
                });
                ui.separator();
                ui.horizontal(|ui| {
                    self.library_buttons(ui, &mut draft, &mut selected, status);
                });
            });
        self.editor = Some(Editor { draft, selected });
    }

    /// Knopfzeile der Materialbibliothek: Importieren, Exportieren, FAU
    /// wiederherstellen, Herkunft, Verwerfen und Sichern.
    fn library_buttons(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut Vec<Material>,
        selected: &mut usize,
        status: &mut String,
    ) {
        if ui.button(tr("Importieren …")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr("Materialbibliothek importieren"))
                .add_filter("JSON", &["json"])
                .pick_file()
        {
            *status = self.import_materials(&path, draft);
        }
        if ui.button(tr("Exportieren …")).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr("Materialbibliothek exportieren"))
                .add_filter("JSON", &["json"])
                .set_file_name("Materialien.json")
                .save_file()
        {
            *status = match self.with_materials(draft).export(&path) {
                Ok(()) => tr("Materialbibliothek exportiert").into(),
                Err(e) => e.to_string(),
            };
        }
        let asking = egui::Id::new("restore_fau_library");
        if ui
            .add_enabled(self.custom, egui::Button::new(tr("FAU wiederherstellen")))
            .on_hover_text(tr(
                "Ersetzt die eigene Materialbibliothek durch die FAU-Vorgabe; die eigene bleibt als materials.json.bak erhalten und lässt sich importieren.",
            ))
            .clicked()
        {
            ui.data_mut(|d| d.insert_temp(asking, true));
        }
        // Ersetzt die eigene Bibliothek: erst nachfragen.
        if ui.data(|d| d.get_temp::<bool>(asking)).is_some() {
            let unsaved = *draft != self.library.materials;
            let mut answer = None;
            let modal = crate::form::dialog(ui.ctx(), asking, crate::form::ACCENT, |ui| {
                crate::form::dialog_title(
                    ui,
                    tr("FAU-Materialbibliothek wiederherstellen?"),
                    true,
                    crate::form::ACCENT,
                );
                crate::form::dialog_text(
                    ui,
                    tr(
                        "Die eigene Materialbibliothek wird durch die FAU-Vorgabe ersetzt. Die gesicherte eigene bleibt als materials.json.bak im Einstellungsordner erhalten.",
                    ),
                );
                if unsaved {
                    crate::form::dialog_text(
                        ui,
                        tr("Ungesicherte Änderungen an der Bibliothek gehen verloren."),
                    );
                }
                crate::form::dialog_buttons(ui, |ui| {
                    if ui
                        .add(crate::form::secondary_button(tr("Abbrechen")))
                        .clicked()
                    {
                        answer = Some(false);
                    }
                    if ui
                        .add(crate::form::primary_button(tr("Wiederherstellen")))
                        .clicked()
                    {
                        answer = Some(true);
                    }
                });
            });
            if answer.is_some() || modal.should_close() {
                ui.data_mut(|d| d.remove::<bool>(asking));
            }
            if answer == Some(true) {
                match Library::reset(&device::config_dir()) {
                    Ok(library) => {
                        *draft = library.materials.clone();
                        *selected = 0;
                        self.library = library;
                        self.custom = false;
                        *status = tr("FAU-Materialbibliothek wiederhergestellt; die eigene liegt als materials.json.bak im Einstellungsordner").into();
                    }
                    Err(e) => *status = e.to_string(),
                }
            }
        }
        ui.weak(self.library_origin());
        let changed = *draft != self.library.materials;
        if ui
            .add_enabled(changed, egui::Button::new(tr("Verwerfen")))
            .on_hover_text(tr("Ungesicherte Änderungen verwerfen"))
            .clicked()
        {
            *draft = self.library.materials.clone();
            *selected = (*selected).min(draft.len().saturating_sub(1));
        }
        if ui
            .add_enabled(changed, egui::Button::new(tr("Sichern")))
            .clicked()
        {
            let library = self.with_materials(draft);
            match library.save(&device::config_dir()) {
                Ok(()) => {
                    self.library = library;
                    self.custom = true;
                    *status = tr("Materialbibliothek gesichert").into();
                }
                Err(e) => *status = e.to_string(),
            }
        }
    }

    /// Die Bibliothek mit den Materialien des Entwurfs.
    fn with_materials(&self, materials: &[Material]) -> Library {
        Library {
            materials: materials.to_vec(),
            ..self.library.clone()
        }
    }

    /// Fügt die Materialien der Datei `path` dem Entwurf hinzu; liefert die
    /// Meldung dazu.
    fn import_materials(&self, path: &std::path::Path, draft: &mut Vec<Material>) -> String {
        let mut library = self.with_materials(draft);
        match std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| Library::import(&b).map_err(String::from))
        {
            Ok(other) => {
                let count = library.merge(other);
                *draft = library.materials;
                tr!("{count} Materialien importiert", count = count)
            }
            Err(e) => e,
        }
    }

    /// Herkunft der gesicherten Bibliothek für die Knopfzeile.
    fn library_origin(&self) -> String {
        if !self.custom {
            tr("FAU-Bibliothek").to_string()
        } else if self.library.source != visicut_core::materials::BUNDLED_SOURCE {
            tr!("Bibliothek von „{lab}“", lab = self.library.source)
        } else {
            tr("Eigene Bibliothek").to_string()
        }
    }

    /// Ob die Materialbibliothek ungesicherte Änderungen hat.
    pub fn library_unsaved(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|e| e.draft != self.library.materials)
    }

    /// Stores `profile` for the project's material in the library and saves
    /// it; an open library editor gets the same change.
    pub fn store_profile(
        &mut self,
        project: &Project,
        profile: MaterialProfile,
        keep_additional: bool,
    ) -> Result<String, String> {
        let label = format!(
            "{}, {} mm, {}",
            project.material,
            profile.thickness_mm,
            operation_title(profile.operation)
        );
        let mut library = self.library.clone();
        store_profile(
            &mut library.materials,
            &project.material,
            profile.clone(),
            keep_additional,
        );
        library.save(&device::config_dir())?;
        self.library = library;
        self.custom = true;
        if let Some(editor) = &mut self.editor {
            store_profile(
                &mut editor.draft,
                &project.material,
                profile,
                keep_additional,
            );
        }
        Ok(tr!("Profil gesichert: {label}", label = label))
    }

    /// Sichert den Entwurf der Materialbibliothek (wie „Sichern“).
    pub fn save_library(&mut self) -> Result<(), String> {
        let Some(editor) = &self.editor else {
            return Ok(());
        };
        let library = Library {
            materials: editor.draft.clone(),
            ..self.library.clone()
        };
        library.save(&device::config_dir())?;
        self.library = library;
        self.custom = true;
        Ok(())
    }

    /// Verwirft den Entwurf der Materialbibliothek.
    pub fn discard_library(&mut self) {
        self.editor = None;
    }

    /// Verwirft den Entwurf der Bibliothek, wenn er nichts Ungesichertes enthält.
    pub fn close_library_if_clean(&mut self) {
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.draft == self.library.materials)
        {
            self.editor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60">
        <rect id="Rahmen" x="1" y="1" width="98" height="58" fill="none" stroke="#ff0000"/>
        <circle id="Kreis" cx="25" cy="30" r="16" fill="#222222"/>
        <path id="Dreieck" d="M55 15 L85 30 L55 45 Z" fill="none" stroke="#00ff00"/>
    </svg>"##;

    fn profile(thickness_mm: f32, operation: Operation, power: f32) -> MaterialProfile {
        MaterialProfile {
            thickness_mm,
            operation,
            power_percent: power,
            speed_percent: 20.0,
            passes: 1,
            additional: Vec::new(),
            source: None,
        }
    }

    fn library() -> Library {
        Library {
            source: "Test".into(),
            device: "LTT iLaser 4000".into(),
            materials: vec![Material {
                id: "pappel".into(),
                name: "Pappel".into(),
                profiles: vec![
                    profile(4.0, Operation::Cut, 90.0),
                    profile(3.0, Operation::Cut, 80.0),
                    profile(3.0, Operation::Engrave, 30.0),
                    profile(3.0, Operation::Mark, 0.0),
                    profile(0.0, Operation::Engrave, 25.0),
                ],
            }],
        }
    }

    fn project() -> Project {
        Project {
            svg: SVG.into(),
            material: "Pappel".into(),
            thickness_mm: 3.0,
            operation: Operation::Engrave,
            power_percent: 55.0,
            speed_percent: 66.0,
            passes: 2,
            ..Default::default()
        }
    }

    #[test]
    fn storing_a_profile_replaces_the_same_operation_and_thickness() {
        let mut materials = library().materials;
        let mut project = project();
        project.power_percent = 42.0;
        let candidate = whole_profile(&project);
        let original = library();
        let current = preset(&original, &project, Operation::Engrave);
        assert!(offers_profile(&project, current, &candidate, true));
        store_profile(&mut materials, "Pappel", candidate.clone(), true);
        let pappel = &materials[0];
        assert_eq!(pappel.profiles.len(), 5);
        assert_eq!(pappel.profiles[2], candidate);
        let stored = Library {
            materials,
            ..library()
        };
        let current = preset(&stored, &project, Operation::Engrave);
        assert!(!offers_profile(&project, current, &candidate, true));
    }

    #[test]
    fn storing_from_the_whole_motif_keeps_further_parameter_sets() {
        let mut materials = library().materials;
        let set = ParameterSet {
            power_percent: 10.0,
            speed_percent: 50.0,
            passes: 1,
        };
        materials[0].profiles[1].additional = vec![set.clone()];
        let mut project = project();
        (project.operation, project.power_percent) = (Operation::Cut, 85.0);
        store_profile(&mut materials, "Pappel", whole_profile(&project), true);
        assert_eq!(materials[0].profiles[1].power_percent, 85.0);
        assert_eq!(materials[0].profiles[1].additional, [set]);

        let mut step = JobStep::new(Operation::Cut);
        step.power_percent = 70.0;
        let candidate = step_profile(&project, &step);
        let current = materials[0].profiles[1].clone();
        assert!(offers_profile(&project, Some(&current), &candidate, false));
        store_profile(&mut materials, "Pappel", candidate, false);
        assert!(materials[0].profiles[1].additional.is_empty());
    }

    #[test]
    fn storing_adds_new_thicknesses_and_own_materials() {
        let mut materials = library().materials;
        let mut project = project();
        project.thickness_mm = 6.0;
        store_profile(&mut materials, "Pappel", whole_profile(&project), true);
        assert_eq!(thicknesses(&materials[0]), [0.0, 3.0, 4.0, 6.0]);

        project.material = "Kork".into();
        assert!(offers_profile(
            &project,
            None,
            &whole_profile(&project),
            true
        ));
        store_profile(&mut materials, "Kork", whole_profile(&project), true);
        let kork = materials.last().unwrap();
        assert_eq!((kork.name.as_str(), kork.profiles.len()), ("Kork", 1));
        assert_ne!(kork.id, materials[0].id);
        Library {
            materials,
            ..library()
        }
        .validate()
        .unwrap();
    }

    #[test]
    fn no_profile_is_offered_without_material_or_power() {
        let mut project = project();
        project.power_percent = 0.0;
        assert!(!offers_profile(
            &project,
            None,
            &whole_profile(&project),
            true
        ));
        project.power_percent = 40.0;
        project.material.clear();
        assert!(!offers_profile(
            &project,
            None,
            &whole_profile(&project),
            true
        ));
    }

    #[test]
    fn thickness_list_is_sorted_and_unique() {
        assert_eq!(thicknesses(&library().materials[0]), [0.0, 3.0, 4.0]);
    }

    #[test]
    fn selecting_material_keeps_or_fixes_thickness_and_allows_own_names() {
        let library = library();
        let mut p = project();
        p.material.clear();
        p.thickness_mm = 3.0;
        select_material(&library, &mut p, Some("Pappel"));
        assert_eq!((p.material.as_str(), p.thickness_mm), ("Pappel", 3.0));
        p.thickness_mm = 7.0;
        select_material(&library, &mut p, Some("Pappel"));
        assert_eq!(p.thickness_mm, 0.0);
        select_material(&library, &mut p, None);
        assert_eq!(p.material, "Eigenes Material");
        assert!(preset(&library, &p, Operation::Cut).is_none());
    }

    #[test]
    fn command_line_chooses_material_and_thickness() {
        let library = library();
        let mut p = project();
        p.material.clear();
        choose_material(&library, &mut p, Some("pappel"), Some(4.0)).unwrap();
        assert_eq!((p.material.as_str(), p.thickness_mm), ("Pappel", 4.0));
        let error = choose_material(&library, &mut p, None, Some(7.0)).unwrap_err();
        assert!(error.contains("3 mm, 4 mm"), "{error}");
        assert_eq!(p.thickness_mm, 4.0);
        assert!(choose_material(&library, &mut p, Some("Gold"), None).is_err());
        assert_eq!(p.material, "Pappel");
    }

    #[test]
    fn profiles_with_several_sets_carry_them_into_steps() {
        let mut library = library();
        let profile = library.materials[0]
            .profiles
            .iter_mut()
            .find(|p| p.operation == Operation::Cut && p.thickness_mm == 3.0)
            .unwrap();
        profile.passes = 2;
        profile.additional = vec![ParameterSet {
            power_percent: 40.0,
            speed_percent: 50.0,
            passes: 1,
        }];
        let mut p = project();
        let step = default_step(&library, &p, Operation::Cut);
        assert_eq!((step.power_percent, step.passes), (80.0, 2));
        assert_eq!(step.additional.len(), 1);
        p.steps = vec![JobStep::new(Operation::Cut)];
        assert!(apply_step_preset(&library, &mut p, 0));
        assert_eq!(
            (p.steps[0].passes, p.steps[0].additional[0].power_percent),
            (2, 40.0)
        );
        // Das ganze Motiv nimmt nur den ersten Satz.
        p.steps.clear();
        p.operation = Operation::Cut;
        apply_presets(&library, &mut p);
        assert_eq!((p.power_percent, p.passes), (80.0, 2));
    }

    #[test]
    fn default_steps_use_profiles_and_start_at_zero_without_profile() {
        let library = library();
        let p = project();
        let cut = default_step(&library, &p, Operation::Cut);
        assert_eq!((cut.power_percent, cut.speed_percent), (80.0, 20.0));
        // Passes of the profile, not the two of the engraved motif.
        assert_eq!(cut.passes, 1);
        // The 0 % mark profile is not applicable.
        let mark = default_step(&library, &p, Operation::Mark);
        assert_eq!((mark.power_percent, mark.speed_percent), (0.0, 100.0));
        // Ohne Profil keine Werte eines anderen Verfahrens übernehmen …
        let engrave3d = default_step(&library, &p, Operation::Engrave3d);
        assert_eq!(
            (engrave3d.power_percent, engrave3d.speed_percent),
            (0.0, 100.0)
        );
        assert_eq!(engrave3d.raster, p.raster);
        assert_eq!(engrave3d.passes, 1);
        // … wohl aber die des gleichen Verfahrens.
        let mut deep = p.clone();
        deep.operation = Operation::Engrave3d;
        let engrave3d = default_step(&library, &deep, Operation::Engrave3d);
        assert_eq!(
            (
                engrave3d.power_percent,
                engrave3d.speed_percent,
                engrave3d.passes
            ),
            (55.0, 66.0, 2)
        );
        let mut engraving = p.clone();
        engraving.operation = Operation::Cut;
        select_operation(&mut engraving, Operation::Engrave3d);
        assert_eq!(engraving.power_percent, 0.0);
        let mut marking = p.clone();
        select_operation(&mut marking, Operation::Mark);
        assert_eq!(
            (marking.power_percent, marking.speed_percent, marking.passes),
            (0.0, 100.0, 1)
        );
        let mark = default_step(&library, &marking, Operation::Mark);
        assert_eq!(mark.power_percent, 0.0);
    }

    #[test]
    fn list_selection_follows_clicks_and_modifiers() {
        let (mut selection, mut anchor) = (Vec::new(), None);
        click_selection(&mut selection, &mut anchor, 2, false, false);
        assert_eq!(selection, [2]);
        click_selection(&mut selection, &mut anchor, 5, true, false);
        assert_eq!(selection, [2, 5]);
        click_selection(&mut selection, &mut anchor, 2, true, false);
        assert_eq!(selection, [5]);
        // Shift: Bereich ab dem zuletzt angeklickten Objekt (2), ersetzt die Auswahl.
        click_selection(&mut selection, &mut anchor, 4, false, true);
        assert_eq!(selection, [2, 3, 4]);
        // ⌘/Strg+Shift: Bereich zur Auswahl hinzufügen.
        click_selection(&mut selection, &mut anchor, 0, true, true);
        assert_eq!(selection, [0, 1, 2, 3, 4]);
        click_selection(&mut selection, &mut anchor, 1, false, false);
        assert_eq!(selection, [1]);
        // Nochmals: Auswahl aufheben.
        click_selection(&mut selection, &mut anchor, 1, false, false);
        assert!(selection.is_empty());
    }

    #[test]
    fn several_objects_are_assigned_together() {
        let library = library();
        let mut p = project();
        set_mode(
            &library,
            &mut p,
            AssignmentMode::Objects,
            4,
            &mapping::predefined()[0],
        );
        assign_all(&library, &mut p, &[0, 2, 3], Some(Operation::Cut));
        let operations: Vec<_> = (0..4).map(|o| assignment(&p, o)).collect();
        assert_eq!(
            operations,
            [
                Some(Operation::Cut),
                Some(Operation::Engrave),
                Some(Operation::Cut),
                Some(Operation::Cut)
            ]
        );
        assign_all(&library, &mut p, &[1, 2], None);
        assert_eq!(assignment(&p, 1), None);
        assert_eq!(assignment(&p, 2), None);
        assert_eq!(assignment(&p, 3), Some(Operation::Cut));
    }

    #[test]
    fn individual_assignment_round_trips_through_steps() {
        let library = library();
        let mut p = project();
        assert_eq!(assignment_mode(&p), AssignmentMode::Whole);
        set_mode(
            &library,
            &mut p,
            AssignmentMode::Objects,
            3,
            &mapping::predefined()[0],
        );
        assert_eq!(assignment_mode(&p), AssignmentMode::Objects);
        let operations: Vec<_> = p.steps.iter().map(|s| s.operation).collect();
        assert_eq!(
            operations,
            [Operation::Engrave, Operation::Mark, Operation::Cut]
        );
        assert_eq!(p.steps[0].objects, [0, 1, 2]);
        assign(&library, &mut p, 0, Some(Operation::Cut));
        assign(&library, &mut p, 2, None);
        assert_eq!(assignment(&p, 0), Some(Operation::Cut));
        assert_eq!(assignment(&p, 1), Some(Operation::Engrave));
        assert_eq!(assignment(&p, 2), None);
        assign(&library, &mut p, 1, Some(Operation::Engrave3d));
        assert_eq!(p.steps.len(), 4);
        assert_eq!(p.steps[3].objects, [1]);
        assert!(p.steps[0].objects.is_empty());
        let selections = mapping::resolve(&p).unwrap();
        assert_eq!(selections, [vec![], vec![], vec![0], vec![1]]);
        // 3D engraving as the motif operation keeps all objects assigned.
        let mut deep = project();
        deep.operation = Operation::Engrave3d;
        set_mode(
            &library,
            &mut deep,
            AssignmentMode::Objects,
            3,
            &mapping::predefined()[0],
        );
        assert_eq!(assignment(&deep, 2), Some(Operation::Engrave3d));
        set_mode(
            &library,
            &mut deep,
            AssignmentMode::Whole,
            3,
            &mapping::predefined()[0],
        );
        assert!(deep.steps.is_empty());
    }

    #[test]
    fn rules_mode_applies_first_template_and_presets_cover_all_steps() {
        let library = library();
        let mut p = project();
        set_mode(
            &library,
            &mut p,
            AssignmentMode::Rules,
            3,
            &mapping::predefined()[0],
        );
        assert_eq!(assignment_mode(&p), AssignmentMode::Rules);
        // The first template maps pure red, black and green.
        assert_eq!(p.steps.len(), mapping::predefined()[0].rules.len());
        assert!(mapping::predefined()[0].name.starts_with("Farben"));
        for step in &mut p.steps {
            (step.power_percent, step.speed_percent, step.passes) = (1.0, 1.0, 3);
        }
        // Mark has no usable profile; cut and engrave do.
        assert_eq!(apply_presets(&library, &mut p), 2);
        let cut = p
            .steps
            .iter()
            .find(|s| s.operation == Operation::Cut)
            .unwrap();
        assert_eq!((cut.power_percent, cut.passes), (80.0, 1));
        let mark = p
            .steps
            .iter()
            .find(|s| s.operation == Operation::Mark)
            .unwrap();
        assert_eq!(mark.power_percent, 1.0);
        set_mode(
            &library,
            &mut p,
            AssignmentMode::Objects,
            3,
            &mapping::predefined()[0],
        );
        assert!(p.ignore_filters.is_empty());
        let mut whole = project();
        assert_eq!(apply_presets(&library, &mut whole), 1);
        assert_eq!((whole.power_percent, whole.passes), (30.0, 1));
    }

    #[test]
    fn unmatched_objects_are_counted_without_ignored_ones() {
        let mut p = project();
        p.svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">
            <path d="M0 0H5" stroke="#ff0000" fill="none"/><path d="M0 1H5" stroke="#ffff00" fill="none"/>
            <path d="M0 2H5" stroke="#ffff00" fill="none"/><path d="M0 3H5" stroke="#ff00ff" fill="none"/></svg>"##
            .into();
        assert_eq!(mapping::unmatched(&p).len(), 0);
        let mut ui = JobUi::bundled();
        ui.start_with_rules(&mut p);
        assert_eq!(assignment_mode(&p), AssignmentMode::Rules);
        assert_eq!(mapping::unmatched(&p).len(), 3);
        ui.document.refresh(&p.svg);
        ui.document.selections(&p).unwrap();
        assert_eq!(ui.document.unmatched, 3);
        p.ignore_filters = vec![vec![Filter {
            attribute: Attribute::Color,
            value: "#ff00ff".into(),
            compare: false,
            inverted: false,
        }]];
        assert_eq!(mapping::unmatched(&p).len(), 2);
        // „Rest schneiden“: Werte aus dem Profil, danach bleibt nichts übrig.
        assert!(cut_rest(ui.active(), &mut p));
        let rest = p.steps.last().unwrap();
        assert!(rest.rest && rest.operation == Operation::Cut);
        assert_eq!(mapping::resolve(&p).unwrap()[3], [1, 2]);
        assert_eq!(mapping::unmatched(&p).len(), 0);
        // An assignment from the file or the user stays.
        let steps = p.steps.clone();
        ui.start_with_rules(&mut p);
        assert_eq!(p.steps, steps);
    }

    #[test]
    fn rules_mode_starts_with_the_chosen_default_template() {
        let library = library();
        let mut templates = Templates::default();
        let own = Predefined {
            name: "Nur Rest schneiden".into(),
            rules: vec![mapping::Rule {
                alternatives: Vec::new(),
                operation: Operation::Cut,
                filters: None,
                rest: true,
                outline: true,
            }],
            ignore: vec![vec![Filter {
                attribute: Attribute::Color,
                value: "#0000ff".into(),
                compare: false,
                inverted: false,
            }]],
        };
        templates.store(own.clone()).unwrap();
        templates.default = Some(mapping::TemplateRef::Own(own.name.clone()));
        let mut p = project();
        set_mode(
            &library,
            &mut p,
            AssignmentMode::Rules,
            3,
            &templates.default_template(),
        );
        assert_eq!(p.steps.len(), 1);
        let step = &p.steps[0];
        assert!(step.rest && step.outline && step.filters.is_none());
        // Parameters come from the material profile, not from the template.
        assert_eq!(step.power_percent, 80.0);
        assert_eq!(p.ignore_filters, own.ignore);
        // Saved back from the project, the template is the same.
        assert_eq!(Predefined::from_project(&own.name, &p), own);
    }

    #[test]
    fn duplicating_materials_picks_free_names_and_ids() {
        let mut materials = library().materials;
        let copy = duplicate_material(&mut materials, 0);
        assert_eq!(materials[copy].name, "Pappel (2)");
        assert_eq!(materials[copy].profiles, materials[0].profiles);
        let again = duplicate_material(&mut materials, 0);
        assert_eq!(materials[again].name, "Pappel (3)");
        assert_ne!(materials[copy].id, materials[again].id);
        let new = new_material(&mut materials);
        let other = new_material(&mut materials);
        assert_eq!(materials[new].name, "Neues Material");
        assert_eq!(materials[other].name, "Neues Material (2)");
        assert!(materials[new].profiles.is_empty());
        // Neue Stärke: 3 mm, danach 1 mm über der größten.
        let first = add_profile(&mut materials[new]);
        assert_eq!(materials[new].profiles[first].thickness_mm, 3.0);
        materials[new].profiles[first].thickness_mm = 6.0;
        let second = add_profile(&mut materials[new]);
        let added = &materials[new].profiles[second];
        assert_eq!((added.thickness_mm, added.operation), (7.0, Operation::Cut));
        assert_eq!((added.power_percent, added.speed_percent), (100.0, 10.0));
        // Weitere Verfahren je Stärke in fester Reihenfolge, bis alle da sind.
        let mut ops = Vec::new();
        while let Some(i) = add_operation(&mut materials[new], 6.0) {
            ops.push(materials[new].profiles[i].operation);
        }
        assert_eq!(
            ops,
            [Operation::Engrave, Operation::Engrave3d, Operation::Mark]
        );
        // Gruppen: aufsteigend nach Stärke, je Gruppe in Verfahrensreihenfolge.
        let groups = profile_groups(&materials[new].profiles);
        let thicknesses: Vec<f32> = groups.iter().map(|g| g.0).collect();
        assert_eq!(thicknesses, [6.0, 7.0]);
        let order: Vec<Operation> = groups[0]
            .1
            .iter()
            .map(|i| materials[new].profiles[*i].operation)
            .collect();
        assert_eq!(order, Operation::ALL);
        // Entfernen: die Auswahl bleibt an der Stelle, am Ende rückt sie vor.
        let count = materials.len();
        let at = remove_material(&mut materials, 1);
        assert_eq!((at, materials.len()), (1, count - 1));
        let last = materials.len() - 1;
        assert_eq!(remove_material(&mut materials, last), last - 1);
        assert_eq!(remove_material(&mut materials, 99), materials.len() - 1);
        let mut empty = vec![materials[0].clone()];
        assert_eq!(remove_material(&mut empty, 0), 0);
        assert!(empty.is_empty());
        let library = Library {
            materials,
            ..library()
        };
        library.validate().unwrap();
    }

    #[test]
    fn document_lists_objects_values_and_colours() {
        let mut document = Document::default();
        document.refresh(SVG);
        assert_eq!(document.objects.len(), 3);
        assert!(document.objects[0].label.contains("Rahmen"));
        assert_eq!(
            document.objects[0].color,
            Some(egui::Color32::from_rgb(255, 0, 0))
        );
        assert_eq!(
            document.objects[1].color,
            Some(egui::Color32::from_rgb(0x22, 0x22, 0x22))
        );
        assert!(
            document
                .suggestions(Attribute::Id)
                .iter()
                .any(|(v, n)| v == "Kreis" && *n == 1)
        );
        assert!(parse_color(&document.first_color("#0000ff")).is_some());
        assert_eq!(parse_color("#00ff00"), Some(egui::Color32::GREEN));
        assert_eq!(parse_color("none"), None);
        assert_eq!(parse_color("#12345"), None);
    }
}
