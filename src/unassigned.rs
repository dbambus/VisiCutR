//! Objects that no rule of the assignment selects, grouped by kind and
//! colour for the choice below „Objektzuordnung“: „12 orange Linien:
//! schneiden, gravieren, markieren oder ignorieren?“. The answer becomes a
//! rule of the part, so it also holds after reloading the file.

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

/// Objects of one kind and colour in the active part.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: Kind,
    /// `#rrggbb`, or `pattern` for gradients; empty for images.
    pub color: String,
    /// Object numbers, ascending.
    pub objects: Vec<usize>,
}

impl Group {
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

/// Unassigned objects of the active part, the largest group first.
pub fn groups(project: &Project) -> Result<Vec<Group>, MappingError> {
    let mut result: Vec<Group> = Vec::new();
    let missing = mapping::unmatched(project);
    if missing.is_empty() {
        return Ok(result);
    }
    let attributes = mapping::attributes(&project.svg)?;
    for object in missing {
        let Some((kind, color)) = attributes.get(object).and_then(look) else {
            continue;
        };
        let known = result.iter_mut().find(|g| {
            g.kind == kind
                && (g.color == color
                    || (project.similar_colors && mapping::similar_colors(&g.color, &color)))
        });
        match known {
            Some(group) => group.objects.push(object),
            None => result.push(Group {
                kind,
                color,
                objects: vec![object],
            }),
        }
    }
    result.sort_by_key(|g| std::cmp::Reverse(g.objects.len()));
    Ok(result)
}

/// Processes the group with `operation`. An existing step of the operation
/// takes the objects, so there is one step per operation; otherwise `make`
/// returns a new one. They are selected by rule where a rule gives exactly
/// these objects, else listed (a rule would process objects twice that
/// another step already takes). `false` if there is no room for a step.
pub fn assign(
    project: &mut Project,
    group: &Group,
    operation: Operation,
    make: impl FnOnce(&Project) -> JobStep,
) -> bool {
    let filters = group.filters();
    let probe = JobStep {
        filters: Some(filters.clone()),
        ..JobStep::new(operation)
    };
    let mut only = project.clone();
    only.steps = vec![probe];
    let rule = mapping::resolve(&only)
        .ok()
        .and_then(|mut selections| selections.pop())
        .is_some_and(|selected| selected == group.objects);
    let existing = project.steps.iter().position(|s| {
        s.operation == operation && !s.rest && !s.outline && s.filters.is_some() == rule
    });
    if let Some(index) = existing {
        let step = &mut project.steps[index];
        if rule {
            step.alternatives.push(filters);
        } else {
            step.objects.extend(&group.objects);
            step.objects.sort_unstable();
        }
    } else if project.steps.len() >= MAX_STEPS {
        return false;
    } else {
        let step = JobStep {
            filters: rule.then_some(filters),
            alternatives: Vec::new(),
            rest: false,
            objects: if rule {
                Vec::new()
            } else {
                group.objects.clone()
            },
            ..make(project)
        };
        project.steps.push(step);
    }
    true
}

/// Leaves the group out on purpose, so it is no longer reported. Where a
/// rule would also hide other unassigned objects, `false`: nothing changes.
pub fn ignore(project: &mut Project, group: &Group) -> bool {
    let before = mapping::unmatched(project);
    project.ignore_filters.push(group.filters());
    let after = mapping::unmatched(project);
    let exact = before
        .iter()
        .filter(|o| !after.contains(o))
        .eq(&group.objects);
    if !exact {
        project.ignore_filters.pop();
    }
    exact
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

    fn document(objects: &str) -> Project {
        let mut project = Project {
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100mm" height="100mm" viewBox="0 0 100 100">{objects}</svg>"#
            ),
            ..Default::default()
        };
        let template = &mapping::predefined()[0];
        for rule in &template.rules {
            project.steps.push(JobStep {
                filters: rule.filters.clone(),
                alternatives: rule.alternatives.clone(),
                ..JobStep::new(rule.operation)
            });
        }
        project.ignore_filters = template.ignore.clone();
        project
    }

    fn selected(project: &Project, operation: Operation) -> Vec<Vec<usize>> {
        project
            .steps
            .iter()
            .zip(mapping::resolve(project).unwrap())
            .filter(|(step, _)| step.operation == operation)
            .map(|(_, objects)| objects)
            .collect()
    }

    const LINES: &str = r##"<path d="M0 0H10" stroke="#ff0000" fill="none"/>
        <path d="M0 10H10" stroke="#ff9900" fill="none"/>
        <path d="M0 20H10" stroke="#ffa000" fill="none"/>
        <rect x="20" y="20" width="9" height="9" fill="#ff9900"/>
        <path d="M0 30H10" stroke="none" fill="none"/>"##;

    /// Black and pictures engrave, red cuts, green marks, blue is ignored.
    #[test]
    fn default_rules_leave_only_other_colours_open() {
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let p = document(&format!(
            r##"<rect width="9" height="9" fill="#000000"/>
            <image x="20" width="9" height="9" xlink:href="data:image/png;base64,{PNG}"/>
            <path d="M0 20H10" stroke="#ff0000" fill="none"/>
            <path d="M0 30H10" stroke="#00ff00" fill="none"/>
            <path d="M0 40H10" stroke="#0000ff" fill="none"/>
            <path d="M0 50H10" stroke="#ffff00" fill="none"/>"##
        ));
        assert_eq!(selected(&p, Operation::Engrave), [[0, 1]]);
        assert_eq!(selected(&p, Operation::Cut), [[2]]);
        assert_eq!(selected(&p, Operation::Mark), [[3]]);
        let open = groups(&p).unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!((open[0].kind, &open[0].objects[..]), (Kind::Line, &[5][..]));
        assert_eq!(color_name(&open[0].color), "Gelb");
        p.validate().unwrap();
    }

    #[test]
    fn groups_by_kind_and_colour_without_invisible_objects() {
        let mut p = document(LINES);
        p.similar_colors = false;
        assert_eq!(groups(&p).unwrap().len(), 3);
        // With tolerance the two oranges are one group.
        p.similar_colors = true;
        let found = groups(&p).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].kind, &found[0].objects[..]),
            (Kind::Line, &[1, 2][..])
        );
    }

    /// The answer joins the step of its operation: no second card.
    #[test]
    fn answers_extend_the_step_of_the_operation() {
        let mut p = document(LINES);
        p.similar_colors = false;
        let found = groups(&p).unwrap();
        let steps = p.steps.len();
        for group in &found {
            assert!(assign(&mut p, group, Operation::Cut, |_| unreachable!()));
        }
        assert_eq!(p.steps.len(), steps);
        assert_eq!(selected(&p, Operation::Cut), [[0, 1, 2, 3]]);
        assert!(groups(&p).unwrap().is_empty());
        p.validate().unwrap();
    }

    #[test]
    fn ignored_groups_are_no_longer_open() {
        let mut p = document(LINES);
        p.similar_colors = false;
        for group in groups(&p).unwrap() {
            assert!(ignore(&mut p, &group));
        }
        assert!(groups(&p).unwrap().is_empty());
        assert_eq!(selected(&p, Operation::Cut), [[0]]);
    }

    #[test]
    fn objects_of_other_steps_are_not_processed_twice() {
        // The red outlined yellow area is cut already; a rule for yellow
        // areas would take it as well.
        let mut p = document(
            r##"<rect width="9" height="9" fill="#ffff00" stroke="#ff0000"/>
            <rect x="20" width="9" height="9" fill="#ffff00"/>"##,
        );
        let found = groups(&p).unwrap();
        assert_eq!(found.len(), 1);
        assert!(assign(&mut p, &found[0], Operation::Engrave, |_| {
            JobStep::new(Operation::Engrave)
        }));
        assert_eq!(selected(&p, Operation::Engrave), [vec![], vec![1]]);
        assert!(mapping::unmatched(&p).is_empty());
        p.validate().unwrap();
    }
}
