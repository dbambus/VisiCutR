//! Objects that no rule of the assignment selects, grouped by kind and
//! colour for the question after an import: „12 schwarze Linien: schneiden,
//! gravieren, markieren oder ignorieren?“. The answer becomes a rule of the
//! part, so it also holds after reloading the file.

use crate::{
    i18n::tr,
    mapping::{self, Attribute, Filter, MappingError, ObjectAttributes},
    project::{JobStep, MAX_STEPS, Operation, Project},
};

/// What the objects of a group look like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Outlines without a fill.
    Line,
    /// Filled shapes and text.
    Area,
    Image,
}

/// Objects of one kind and colour in one or more parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: Kind,
    /// `#rrggbb`, or `pattern` for gradients; empty for images.
    pub color: String,
    /// Part index and object numbers in it.
    pub objects: Vec<(usize, Vec<usize>)>,
}

impl Group {
    pub fn count(&self) -> usize {
        self.objects.iter().map(|(_, list)| list.len()).sum()
    }

    fn filters(&self) -> Vec<Filter> {
        let equal = |attribute, value: &str| Filter {
            attribute,
            value: value.into(),
            compare: false,
            inverted: false,
        };
        match self.kind {
            Kind::Line => vec![
                equal(Attribute::StrokeColor, &self.color),
                equal(Attribute::FillColor, "none"),
            ],
            Kind::Area => vec![equal(Attribute::FillColor, &self.color)],
            Kind::Image => vec![equal(Attribute::Type, "Image")],
        }
    }
}

/// Kind and colour of an object; `None` if nothing of it is visible.
pub fn look(object: &ObjectAttributes) -> Option<(Kind, String)> {
    let visible = |list: &[String]| list.iter().find(|c| *c != "none").cloned();
    if object.r#type.iter().any(|t| t == "Image") {
        Some((Kind::Image, String::new()))
    } else if let Some(fill) = visible(&object.fill_color) {
        Some((Kind::Area, fill))
    } else {
        visible(&object.stroke_color).map(|stroke| (Kind::Line, stroke))
    }
}

/// Unassigned objects of the given parts, the largest group first.
pub fn groups(project: &Project, parts: &[usize]) -> Result<Vec<Group>, MappingError> {
    let mut result: Vec<Group> = Vec::new();
    for &part in parts.iter().filter(|p| **p < project.part_count()) {
        let mut view = project.clone();
        view.select_part(part);
        let missing = mapping::unmatched(&view);
        if missing.is_empty() {
            continue;
        }
        let attributes = mapping::attributes(&view.svg)?;
        for object in missing {
            let Some((kind, color)) = attributes.get(object).and_then(look) else {
                continue;
            };
            let known = result.iter().position(|g| {
                g.kind == kind
                    && (g.color == color
                        || (project.similar_colors && mapping::similar_colors(&g.color, &color)))
            });
            let index = match known {
                Some(index) => index,
                None => {
                    result.push(Group {
                        kind,
                        color,
                        objects: Vec::new(),
                    });
                    result.len() - 1
                }
            };
            let objects = &mut result[index].objects;
            match objects.iter_mut().find(|(p, _)| *p == part) {
                Some((_, list)) => list.push(object),
                None => objects.push((part, vec![object])),
            }
        }
    }
    result.sort_by_key(|g| std::cmp::Reverse(g.count()));
    Ok(result)
}

/// Carries out the answers: one step per part and operation, however many
/// groups got that answer, with the settings `make` returns. `false` if a
/// part has no room for another step.
pub fn apply(
    project: &mut Project,
    answers: &[(Group, Option<Operation>)],
    make: impl Fn(&Project, Operation) -> JobStep,
) -> bool {
    for (group, _) in answers.iter().filter(|(_, answer)| answer.is_none()) {
        ignore(project, group);
    }
    let active = project.active_part;
    let mut complete = true;
    for part in 0..project.part_count() {
        project.select_part(part);
        let mut wanted: Vec<(Operation, Vec<&Group>)> = Operation::ALL
            .into_iter()
            .map(|operation| {
                let groups = answers
                    .iter()
                    .filter(|(group, answer)| {
                        *answer == Some(operation) && group.objects.iter().any(|(p, _)| *p == part)
                    })
                    .map(|(group, _)| group)
                    .collect();
                (operation, groups)
            })
            .filter(|(_, groups): &(_, Vec<_>)| !groups.is_empty())
            .collect();
        // Several groups need „the rest“, which only fits what is left over.
        wanted.sort_by_key(|(_, groups)| groups.len());
        for (operation, groups) in wanted {
            complete &= assign(project, part, operation, &groups, &make);
        }
    }
    project.select_part(active);
    complete
}

/// One step of the active part `part` for all `groups`. It selects by rule
/// where a rule gives exactly these objects, otherwise it lists them (a rule
/// would process objects twice that another step already takes). A rule step
/// of the operation that selects nothing is used instead of adding another.
fn assign(
    project: &mut Project,
    part: usize,
    operation: Operation,
    groups: &[&Group],
    make: impl Fn(&Project, Operation) -> JobStep,
) -> bool {
    let mut objects: Vec<usize> = groups
        .iter()
        .flat_map(|g| &g.objects)
        .filter(|(p, _)| *p == part)
        .flat_map(|(_, list)| list.iter().copied())
        .collect();
    objects.sort_unstable();
    let idle = mapping::resolve(project).ok().and_then(|selections| {
        project
            .steps
            .iter()
            .zip(selections)
            .position(|(step, selected)| {
                step.operation == operation && step.filters.is_some() && selected.is_empty()
            })
    });
    if idle.is_none() && project.steps.len() >= MAX_STEPS {
        return false;
    }
    let mut step = JobStep {
        filters: None,
        rest: false,
        objects: Vec::new(),
        ..match idle {
            Some(index) => project.steps[index].clone(),
            None => make(project, operation),
        }
    };
    let rule = match groups {
        [group] => Some(group.filters()),
        _ => None,
    };
    if rule.is_some() {
        step.filters = rule;
        if selected(project, &step).as_ref() != Some(&objects) {
            step.filters = None;
            step.objects = objects;
        }
    } else if mapping::unmatched(project) == objects {
        step.rest = true;
    } else {
        step.objects = objects;
    }
    match idle {
        Some(index) => project.steps[index] = step,
        None => project.steps.push(step),
    }
    true
}

/// Leaves the group out on purpose, so it is no longer reported. Where a
/// rule would also hide other unassigned objects, they stay reported.
fn ignore(project: &mut Project, group: &Group) {
    let active = project.active_part;
    for (part, objects) in &group.objects {
        project.select_part(*part);
        let before = mapping::unmatched(project);
        project.ignore_filters.push(group.filters());
        let after = mapping::unmatched(project);
        let hidden: Vec<usize> = before.into_iter().filter(|o| !after.contains(o)).collect();
        if &hidden != objects {
            project.ignore_filters.pop();
        }
    }
    project.select_part(active);
}

/// Objects a rule step selects in the active part.
fn selected(project: &Project, step: &JobStep) -> Option<Vec<usize>> {
    let mut only = project.clone();
    only.steps = vec![step.clone()];
    mapping::resolve(&only).ok()?.pop()
}

/// Name of a colour for the question, e.g. „Schwarz“.
pub fn color_name(color: &str) -> &'static str {
    let Some([hue, saturation, value]) = mapping::hsv(color) else {
        return tr("Verlauf oder Muster");
    };
    if value < 0.25 {
        tr("Schwarz")
    } else if saturation < 0.15 {
        if value > 0.93 {
            tr("Weiß")
        } else {
            tr("Grau")
        }
    } else {
        match hue {
            h if h < 15.0 => tr("Rot"),
            h if h < 45.0 => tr("Orange"),
            h if h < 70.0 => tr("Gelb"),
            h if h < 170.0 => tr("Grün"),
            h if h < 200.0 => tr("Türkis"),
            h if h < 260.0 => tr("Blau"),
            h if h < 330.0 => tr("Violett"),
            _ => tr("Rot"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
        <path d="M0 0H10" stroke="#ff0000" fill="none"/>
        <path d="M0 10H10" stroke="#000000" fill="none"/>
        <path d="M0 20H10" stroke="#111111" fill="none"/>
        <rect x="20" y="20" width="9" height="9" fill="#000000"/>
        <path d="M0 30H10" stroke="none" fill="none"/></svg>"##;

    fn project(svg: &str) -> Project {
        let mut project = Project {
            svg: svg.into(),
            ..Default::default()
        };
        for rule in &mapping::predefined()[0].rules {
            project.steps.push(JobStep {
                filters: rule.filters.clone(),
                ..JobStep::new(rule.operation)
            });
        }
        project
    }

    #[test]
    fn groups_by_kind_and_similar_colour_without_invisible_objects() {
        let groups = groups(&project(SVG), &[0]).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].kind, groups[0].count()), (Kind::Line, 2));
        assert_eq!(groups[0].objects, [(0, vec![1, 2])]);
        assert_eq!((groups[1].kind, groups[1].count()), (Kind::Area, 1));
        assert_eq!(color_name(&groups[0].color), "Schwarz");
    }

    #[test]
    fn answers_become_rules_and_leave_nothing_open() {
        let mut p = project(SVG);
        let found = groups(&p, &[0]).unwrap();
        let answers = [
            (found[0].clone(), Some(Operation::Cut)),
            (found[1].clone(), None),
        ];
        assert!(apply(&mut p, &answers, |_, o| JobStep::new(o)));
        let step = p.steps.last().unwrap();
        assert!(step.filters.is_some());
        assert_eq!(mapping::resolve(&p).unwrap().last().unwrap(), &[1, 2]);
        assert!(groups(&p, &[0]).unwrap().is_empty());
    }

    #[test]
    fn objects_of_other_steps_are_not_processed_twice() {
        // The red outlined black area is cut already; a rule for black areas
        // would take it as well.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
            <rect width="9" height="9" fill="#000000" stroke="#ff0000"/>
            <rect x="20" width="9" height="9" fill="#000000"/></svg>"##;
        let mut p = project(svg);
        let found = groups(&p, &[0]).unwrap();
        assert_eq!(found.len(), 1);
        apply(
            &mut p,
            &[(found[0].clone(), Some(Operation::Engrave))],
            |_, o| JobStep::new(o),
        );
        // The engraving step without objects is used, not a second one.
        assert_eq!(p.steps.len(), 3);
        assert_eq!(
            (p.steps[0].operation, &p.steps[0].filters),
            (Operation::Engrave, &None)
        );
        assert_eq!(mapping::resolve(&p).unwrap()[0], [1]);
        assert!(mapping::unmatched(&p).is_empty());
    }

    #[test]
    fn one_answer_holds_for_all_parts() {
        let mut p = project(SVG);
        let part = p.active();
        p.add_part(part).unwrap();
        p.select_part(0);
        let found = groups(&p, &[0, 1]).unwrap();
        assert_eq!(found[0].count(), 4);
        apply(
            &mut p,
            &[(found[0].clone(), Some(Operation::Cut))],
            |_, o| JobStep::new(o),
        );
        assert_eq!(p.active_part, 0);
        for index in [0, 1] {
            p.select_part(index);
            assert_eq!(mapping::resolve(&p).unwrap().last().unwrap(), &[1, 2]);
        }
    }
    /// Black shapes and pictures, both engraved: one step, not two.
    #[test]
    fn groups_with_the_same_answer_share_one_step() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
            <path d="M0 0H10" stroke="#ff0000" fill="none"/>
            <rect x="20" width="9" height="9" fill="#000000"/>
            <rect x="40" width="9" height="9" fill="#00ffff"/>
            <path d="M0 50H10" stroke="#ff00ff" fill="none"/></svg>"##;
        let answer = |line| {
            let mut p = project(svg);
            let answers: Vec<_> = groups(&p, &[0])
                .unwrap()
                .into_iter()
                .map(|g| {
                    let area = g.kind == Kind::Area;
                    (g, if area { Some(Operation::Engrave) } else { line })
                })
                .collect();
            assert_eq!(answers.len(), 3);
            assert!(apply(&mut p, &answers, |_, o| JobStep::new(o)));
            assert!(mapping::unmatched(&p).is_empty());
            p
        };
        for line in [None, Some(Operation::Mark), Some(Operation::Cut)] {
            let p = answer(line);
            assert_eq!(mapping::resolve(&p).unwrap()[0], [1, 2]);
            let engravings = p.steps.iter().filter(|s| s.operation == Operation::Engrave);
            assert_eq!(engravings.count(), 1);
            assert!(p.steps[0].rest);
            p.validate().unwrap();
        }
        // A second colour to cut stays apart from the red rule.
        assert_eq!(answer(Some(Operation::Cut)).steps.len(), 4);
        assert_eq!(answer(Some(Operation::Mark)).steps.len(), 3);
    }
}
