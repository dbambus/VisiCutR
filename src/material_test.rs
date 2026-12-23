//! Material test: a grid of small fields, each with its own power (columns)
//! and speed (rows). The best field gives the profile of the material.

use crate::{
    compose::{self, Align, ComposeError, Shape},
    i18n::tr,
    materials::MaterialProfile,
    project::{JobStep, Operation, ParameterSet, Project},
    tr,
};

/// Fields per direction; with labels this stays below `MAX_STEPS`.
pub const MIN_FIELDS: usize = 2;
pub const MAX_FIELDS: usize = 6;

const FIELD: f64 = 10.0;
const PITCH: f64 = 14.0;
/// Left of the fields: speeds. Above: title, axis and powers.
const LEFT: f64 = 24.0;
const TOP: f64 = 17.0;
const TEXT_MM: f64 = 3.5;

#[derive(Clone, Debug, PartialEq)]
pub struct TestSettings {
    pub operation: Operation,
    /// First and last column in percent.
    pub power: [f32; 2],
    /// First and last row in percent.
    pub speed: [f32; 2],
    pub columns: usize,
    pub rows: usize,
    pub passes: u32,
}

/// `count` even steps from `from` to `to`, on tenths of a percent.
fn steps([from, to]: [f32; 2], count: usize, min: f32) -> Vec<f32> {
    let count = count.clamp(MIN_FIELDS, MAX_FIELDS);
    (0..count)
        .map(|i| {
            let value = from + (to - from) * i as f32 / (count - 1) as f32;
            ((value * 10.0).round() / 10.0).clamp(min, 100.0)
        })
        .collect()
}

impl TestSettings {
    /// Range around the current profile, without one a broad range.
    pub fn around(operation: Operation, profile: Option<&MaterialProfile>) -> Self {
        let (power, speed) = match (profile, operation) {
            (Some(p), _) => (
                [p.power_percent * 0.6, (p.power_percent * 1.4).min(100.0)],
                [
                    (p.speed_percent * 0.5).max(0.1),
                    (p.speed_percent * 1.5).min(100.0),
                ],
            ),
            (None, Operation::Cut) => ([40.0, 100.0], [2.0, 20.0]),
            (None, Operation::Mark) => ([5.0, 25.0], [50.0, 100.0]),
            (None, _) => ([10.0, 50.0], [50.0, 100.0]),
        };
        let tenth = |v: [f32; 2]| v.map(|v| (v * 10.0).round() / 10.0);
        Self {
            operation,
            power: tenth(power),
            speed: tenth(speed),
            columns: 5,
            rows: 5,
            passes: profile.map_or(1, |p| p.passes),
        }
    }

    pub fn powers(&self) -> Vec<f32> {
        steps(self.power, self.columns, 0.1)
    }

    pub fn speeds(&self) -> Vec<f32> {
        steps(self.speed, self.rows, 0.1)
    }

    /// The profile of a field (column, row) for `thickness_mm`.
    pub fn profile(&self, column: usize, row: usize, thickness_mm: f32) -> Option<MaterialProfile> {
        Some(MaterialProfile {
            thickness_mm,
            operation: self.operation,
            power_percent: *self.powers().get(column)?,
            speed_percent: *self.speeds().get(row)?,
            passes: self.passes,
            additional: Vec::new(),
            source: None,
        })
    }
}

/// Number as on the pattern and the buttons: at most one decimal.
pub fn label(value: f32) -> String {
    let whole = (value - value.round()).abs() < 0.05;
    crate::i18n::number(f64::from(value), usize::from(!whole))
}

/// Text outlines with the top left (or, `right`, top right) corner at x, y.
fn text(text: &str, x: f64, y: f64, right: bool) -> Result<String, ComposeError> {
    let (d, [left, top, width, _]) = compose::outline(&Shape::Text {
        text: text.into(),
        font: "sans-serif".into(),
        size_mm: TEXT_MM,
        bold: false,
        italic: false,
        align: Align::Left,
        line_spacing: 1.2,
    })?;
    let x = if right { x - width } else { x };
    Ok(format!(
        r#"<path transform="translate({} {})" d="{d}" fill="black"/>"#,
        x - left,
        y - top
    ))
}

/// A project with the pattern for the material of `base`; its device
/// settings are kept. `labels` engraves or marks the numbers.
pub fn project(
    base: &Project,
    settings: &TestSettings,
    labels: (Operation, ParameterSet),
) -> Result<Project, ComposeError> {
    let (powers, speeds) = (settings.powers(), settings.speeds());
    let title = format!("{} {} mm", base.material, label(base.thickness_mm));
    let mut body = text(&title, 0.0, 0.0, false)?;
    body += &text(tr("Tempo % / Leistung %"), 0.0, 6.0, false)?;
    for (column, power) in powers.iter().enumerate() {
        body += &text(
            &label(*power),
            LEFT + column as f64 * PITCH,
            TOP - 5.0,
            false,
        )?;
    }
    for (row, speed) in speeds.iter().enumerate() {
        let y = TOP + row as f64 * PITCH + (FIELD - TEXT_MM) / 2.0;
        body += &text(&label(*speed), LEFT - 4.0, y, true)?;
    }
    let first_field = 2 + powers.len() + speeds.len();
    let (operation, set) = labels;
    let mut job = vec![JobStep {
        objects: (0..first_field).collect(),
        power_percent: set.power_percent,
        speed_percent: set.speed_percent,
        passes: set.passes,
        ..JobStep::new(operation)
    }];
    let paint = if settings.operation.is_raster() {
        r#"fill="black""#
    } else {
        r#"fill="none" stroke="red" stroke-width="0.1""#
    };
    for (row, speed) in speeds.iter().enumerate() {
        for (column, power) in powers.iter().enumerate() {
            body += &format!(
                r#"<rect x="{}" y="{}" width="{FIELD}" height="{FIELD}" {paint}/>"#,
                LEFT + column as f64 * PITCH,
                TOP + row as f64 * PITCH
            );
            job.push(JobStep {
                objects: vec![first_field + row * powers.len() + column],
                power_percent: *power,
                speed_percent: *speed,
                passes: settings.passes,
                ..JobStep::new(settings.operation)
            });
        }
    }
    // A long title must not reach past the page.
    let title_width = compose::outline(&Shape::Text {
        text: title,
        font: "sans-serif".into(),
        size_mm: TEXT_MM,
        bold: false,
        italic: false,
        align: Align::Left,
        line_spacing: 1.2,
    })?
    .1[2];
    let width = (LEFT + powers.len() as f64 * PITCH - PITCH + FIELD + 0.5).max(title_width + 0.5);
    let height = TOP + speeds.len() as f64 * PITCH - PITCH + FIELD + 0.5;
    Ok(Project {
        name: tr!("Materialtest {material}", material = base.material),
        svg: format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}mm" height="{height}mm" viewBox="0 0 {width} {height}">{body}</svg>"#
        ),
        part_name: tr("Materialtest").into(),
        part_source_file: None,
        part_parametric: None,
        part_text: None,
        part_rotation_deg: 0.0,
        // Room for the overscan of an engraving on both sides.
        x_mm: 50.0,
        y_mm: 20.0,
        width_mm: width as f32,
        height_mm: height as f32,
        operation: settings.operation,
        passes: 1,
        steps: job,
        rotary_axis: false,
        ignore_filters: Vec::new(),
        clip_to_bed: None,
        active_part: 0,
        parts: Vec::new(),
        ..base.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ltt, project::MAX_STEPS, selection};

    fn labels() -> (Operation, ParameterSet) {
        (
            Operation::Engrave,
            ParameterSet {
                power_percent: 20.0,
                speed_percent: 100.0,
                passes: 1,
            },
        )
    }

    fn base() -> Project {
        Project {
            material: "Sperrholz Birke".into(),
            thickness_mm: 4.0,
            ..Default::default()
        }
    }

    #[test]
    fn largest_grid_fits_the_step_limit_and_can_be_sent() {
        for operation in Operation::ALL {
            let settings = TestSettings {
                columns: MAX_FIELDS,
                rows: MAX_FIELDS,
                ..TestSettings::around(operation, None)
            };
            let project = project(&base(), &settings, labels()).unwrap();
            assert_eq!(project.steps.len(), MAX_FIELDS * MAX_FIELDS + 1);
            assert!(project.steps.len() <= MAX_STEPS);
            project.validate().unwrap();
            // Every object belongs to exactly one step.
            let mut used: Vec<usize> = project
                .steps
                .iter()
                .flat_map(|s| s.objects.clone())
                .collect();
            used.sort_unstable();
            let count = selection::objects(&project.svg).unwrap().len();
            assert_eq!(used, (0..count).collect::<Vec<_>>());
            assert_eq!(
                ltt::prepare(&project).unwrap().steps.len(),
                project.steps.len()
            );
        }
    }

    #[test]
    fn a_field_gives_the_values_it_was_lasered_with() {
        let settings = TestSettings {
            columns: 4,
            rows: 3,
            ..TestSettings::around(Operation::Cut, None)
        };
        let project = project(&base(), &settings, labels()).unwrap();
        for row in 0..3 {
            for column in 0..4 {
                let step = &project.steps[1 + row * 4 + column];
                let profile = settings.profile(column, row, 4.0).unwrap();
                assert_eq!(step.power_percent, profile.power_percent);
                assert_eq!(step.speed_percent, profile.speed_percent);
            }
        }
        assert_eq!(settings.profile(4, 0, 4.0), None);
    }

    #[test]
    fn ranges_follow_the_profile_and_stay_valid() {
        let profile = MaterialProfile {
            thickness_mm: 4.0,
            operation: Operation::Cut,
            power_percent: 100.0,
            speed_percent: 0.1,
            passes: 2,
            additional: Vec::new(),
            source: None,
        };
        let settings = TestSettings::around(Operation::Cut, Some(&profile));
        assert_eq!(settings.powers(), [60.0, 70.0, 80.0, 90.0, 100.0]);
        assert!(settings.speeds().iter().all(|s| *s >= 0.1));
        assert_eq!(settings.passes, 2);
        assert_eq!(label(1.5), "1,5");
        assert_eq!(label(40.0), "40");
    }
}
