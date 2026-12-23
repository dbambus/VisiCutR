//! Teile in unregelmäßige Flächen legen (Reststücke mit schrägen Kanten,
//! Einbuchtungen und Löchern).
//!
//! Gerechnet wird auf einem Raster: Eine Zelle der Fläche ist frei, wenn sie
//! ganz im Material liegt; ein Teil belegt jede Zelle, die sein Umriss
//! berührt oder umschließt. Teile ragen deshalb nie über die Fläche hinaus
//! und halten den Abstand mindestens ein.
//!
//! Teile kommen dicht an dicht in eine Ecke statt in die Mitte. Welche Ecke,
//! Reihenfolge und Drehung am besten sind, zeigt erst das Ergebnis: Viele
//! Möglichkeiten werden durchgerechnet und die besten weiter verbessert. Es
//! gewinnt, wo am meisten Platz findet, dann die Anordnung mit großem
//! zusammenhängendem Rest und wenig Verschnitt zwischen den Teilen. Passt
//! alles auf ein Reststück, wird das kleinste ausreichende benutzt.
use crate::compose::{NestRotation, Orientation, convex_hull, turned};
use crate::geometry::Contour;
use crate::remnant::Remnant;
use crate::vectorize::simplify_closed;
use std::collections::HashMap;

/// Feinste Rasterweite in mm.
const CELL_MM: f64 = 0.5;
/// Größere Flächen bekommen ein gröberes Raster mit höchstens so viel Zellen.
const MAX_CELLS: f64 = 800_000.0;
/// Ab so vielen Teilen weniger Anfangsversuche.
const MANY_PARTS: usize = 40;
/// So viele der besten Anfangsversuche werden weiter verbessert.
const IMPROVED: usize = 8;
/// Verschnitt zwischen den Teilen zählt so viel wie diese Fläche am Rest.
const WASTE_WEIGHT: i64 = 2;
/// Der erkannte Umriss ist fein gestuft; für die Richtung seiner Kanten
/// werden Abweichungen bis hierhin begradigt (mm).
const EDGE_TOLERANCE_MM: f64 = 2.0;
/// Kanten auf einer Rasterlinie berühren die Zellen daneben nicht (in Zellen).
const EPS: f64 = 5e-3;

/// Platz eines Teils auf dem Bett.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    /// Linke obere Ecke des umschließenden Rechtecks in mm.
    pub x: f64,
    pub y: f64,
    pub orientation: Orientation,
}

/// Zusammengehörige Zeichnungselemente.
#[derive(Debug)]
pub(crate) struct Group {
    pub members: Vec<usize>,
    /// Umschließt eine Fläche.
    pub solid: bool,
}

/// Rastermaske, zeilenweise.
#[derive(Clone, PartialEq)]
struct Mask {
    w: usize,
    h: usize,
    cells: Vec<bool>,
}

impl Mask {
    fn count(&self) -> usize {
        self.cells.iter().filter(|c| **c).count()
    }

    /// Spiegelt und transponiert (in dieser Reihenfolge) nach den Bits von
    /// `symmetry`: 1 waagerecht, 2 senkrecht, 4 transponieren.
    fn view(&self, symmetry: usize) -> Mask {
        let (w, h) = if symmetry & 4 == 0 {
            (self.w, self.h)
        } else {
            (self.h, self.w)
        };
        let mut cells = Vec::with_capacity(self.cells.len());
        for y in 0..h {
            for x in 0..w {
                let [sx, sy] = original([x, y], [1, 1], [self.w, self.h], symmetry);
                cells.push(self.cells[sy * self.w + sx]);
            }
        }
        Mask { w, h, cells }
    }
}

/// Lage eines Rechtecks (`size` ungespiegelt) aus der Ansicht `symmetry` im
/// ursprünglichen Raster der Größe `grid`.
fn original([x, y]: [usize; 2], size: [usize; 2], grid: [usize; 2], symmetry: usize) -> [usize; 2] {
    let [mut x, mut y] = if symmetry & 4 == 0 { [x, y] } else { [y, x] };
    if symmetry & 1 != 0 {
        x = grid[0] - x - size[0];
    }
    if symmetry & 2 != 0 {
        y = grid[1] - y - size[1];
    }
    [x, y]
}

/// Meldet die Zellen, durch deren Inneres die Strecke läuft. Strecken genau
/// auf einer Rasterlinie treffen keine Zelle, mit `keep` eine daneben.
fn cross(
    a: [f64; 2],
    b: [f64; 2],
    [w, h]: [usize; 2],
    keep: bool,
    mut mark: impl FnMut(usize, usize),
) {
    let range = |low: f64, high: f64, count: usize| -> Option<(usize, usize)> {
        let last = count as f64 - 1.0;
        let (from, to) = ((low + EPS).floor(), (high - EPS).ceil() - 1.0);
        let (from, to) = if to < from {
            if !keep {
                return None;
            }
            let middle = ((low + high) / 2.0).floor();
            (middle, middle)
        } else {
            (from, to)
        };
        Some((from.clamp(0.0, last) as usize, to.clamp(0.0, last) as usize))
    };
    let Some((top, bottom)) = range(a[1].min(b[1]), a[1].max(b[1]), h) else {
        return;
    };
    let dy = b[1] - a[1];
    for row in top..=bottom {
        let at = |y: f64| {
            let t = ((y - a[1]) / dy).clamp(0.0, 1.0);
            a[0] + (b[0] - a[0]) * t
        };
        let (x0, x1) = if dy.abs() < 1e-9 {
            (a[0], b[0])
        } else {
            (at(row as f64), at(row as f64 + 1.0))
        };
        if let Some((left, right)) = range(x0.min(x1), x0.max(x1), w) {
            for x in left..=right {
                mark(x, row);
            }
        }
    }
}

/// Zellen, die die Linien berühren oder umschließen, und ob sie etwas
/// umschließen. Die Linien liegen in Zellen ab der linken oberen Ecke.
fn silhouette(lines: &[Contour], [w, h]: [usize; 2]) -> (Mask, bool) {
    // Ein Rand ringsum verbindet alles, was außen liegt.
    let (pw, ph) = (w + 2, h + 2);
    let mut line = vec![false; pw * ph];
    for contour in lines {
        let mut mark = |a, b| {
            cross(a, b, [w, h], true, |x, y| {
                line[(y + 1) * pw + x + 1] = true;
            });
        };
        if let [point] = contour[..] {
            mark(point, point);
        }
        for s in contour.windows(2) {
            mark(s[0], s[1]);
        }
    }
    let mut outside = vec![false; pw * ph];
    let mut open = vec![0];
    outside[0] = true;
    while let Some(i) = open.pop() {
        let (x, y) = (i % pw, i / pw);
        let mut visit = |next: usize| {
            if !outside[next] && !line[next] {
                outside[next] = true;
                open.push(next);
            }
        };
        if x > 0 {
            visit(i - 1);
        }
        if x + 1 < pw {
            visit(i + 1);
        }
        if y > 0 {
            visit(i - pw);
        }
        if y + 1 < ph {
            visit(i + pw);
        }
    }
    let mut solid = false;
    let mut cells = Vec::with_capacity(w * h);
    for y in 1..=h {
        for i in y * pw + 1..=y * pw + w {
            solid |= !outside[i] && !line[i];
            cells.push(!outside[i]);
        }
    }
    (Mask { w, h, cells }, solid)
}

/// Rechteck `[x0, y0, x1, y1]` um alle Punkte.
fn extent<'a>(contours: impl IntoIterator<Item = &'a Contour>) -> [f64; 4] {
    let mut e = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in contours.into_iter().flatten() {
        e = [
            e[0].min(p[0]),
            e[1].min(p[1]),
            e[2].max(p[0]),
            e[3].max(p[1]),
        ];
    }
    e
}

/// Die Konturen in Zellen ab `origin`.
fn in_cells(contours: &[Contour], origin: [f64; 2], cell: f64) -> Vec<Contour> {
    contours
        .iter()
        .map(|c| {
            c.iter()
                .map(|p| [(p[0] - origin[0]) / cell, (p[1] - origin[1]) / cell])
                .collect()
        })
        .collect()
}

/// Anzahl der Zellen für eine Länge.
fn cells(length: f64, cell: f64) -> usize {
    ((length / cell - EPS).ceil() as usize).max(1)
}

fn rotated(p: [f64; 2], degrees: i32) -> [f64; 2] {
    let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
    [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]
}

fn rotate_all(contours: &[Contour], degrees: i32) -> Vec<Contour> {
    contours
        .iter()
        .map(|c| c.iter().map(|p| rotated(*p, degrees)).collect())
        .collect()
}

// ---------------------------------------------------------------- Gruppen

/// Fasst zusammen, was seine Anordnung behalten muss: Elemente, die zum
/// größeren Teil ineinander liegen (Bohrung oder Gravur in einer Platte), und
/// offene Linien mit allem, was sie berühren (ein Umriss aus Einzellinien).
/// `items` sind die Linien der Elemente in mm; leere bleiben für sich.
pub(crate) fn groups(items: &[Vec<Contour>]) -> Vec<Group> {
    struct Shape {
        members: Vec<usize>,
        lines: Vec<Contour>,
        open: bool,
        /// Lage im gemeinsamen Raster.
        at: [usize; 2],
        mask: Mask,
        count: usize,
        solid: bool,
    }
    let all = extent(items.iter().flatten());
    if all[0] > all[2] {
        return (0..items.len())
            .map(|i| Group {
                members: vec![i],
                solid: false,
            })
            .collect();
    }
    let cell = ((all[2] - all[0]).max(all[3] - all[1]) / 2000.0).max(0.25);
    let shape = |members: Vec<usize>, lines: Vec<Contour>, open: bool| -> Shape {
        let e = extent(&lines);
        let at = [0, 1].map(|i| ((e[i] - all[i]) / cell + EPS).floor().max(0.0) as usize);
        let origin = [0, 1].map(|i| all[i] + at[i] as f64 * cell);
        let size = [cells(e[2] - origin[0], cell), cells(e[3] - origin[1], cell)];
        let (mask, solid) = silhouette(&in_cells(&lines, origin, cell), size);
        Shape {
            members,
            lines,
            open,
            at,
            count: mask.count(),
            mask,
            solid,
        }
    };
    // Ob die beiden zusammengehören und wie viele Zellen sie teilen.
    let relation = |a: &Shape, b: &Shape| -> (bool, usize) {
        // Linien, die sich berühren, können in Nachbarzellen enden.
        let near = usize::from(a.open || b.open);
        let from = [0, 1].map(|i| a.at[i].max(b.at[i]).saturating_sub(near));
        let to = [
            (a.at[0] + a.mask.w).min(b.at[0] + b.mask.w) + near,
            (a.at[1] + a.mask.h).min(b.at[1] + b.mask.h) + near,
        ];
        let hit = |s: &Shape, x: usize, y: usize| {
            x >= s.at[0]
                && y >= s.at[1]
                && x < s.at[0] + s.mask.w
                && y < s.at[1] + s.mask.h
                && s.mask.cells[(y - s.at[1]) * s.mask.w + x - s.at[0]]
        };
        let (mut shared, mut touching) = (0, false);
        for y in from[1]..to[1] {
            for x in from[0]..to[0] {
                if !hit(a, x, y) {
                    continue;
                }
                shared += usize::from(hit(b, x, y));
                touching |= near == 1
                    && (y.saturating_sub(1)..=y + 1)
                        .any(|y| (x.saturating_sub(1)..=x + 1).any(|x| hit(b, x, y)));
            }
        }
        (touching || shared * 2 >= a.count.min(b.count), shared)
    };
    let mut shapes: Vec<Shape> = Vec::new();
    let mut empty = Vec::new();
    for (index, lines) in items.iter().enumerate() {
        if lines.iter().all(Vec::is_empty) {
            empty.push(Group {
                members: vec![index],
                solid: false,
            });
            continue;
        }
        let closed = |c: &Contour| match (c.first(), c.last()) {
            (Some(a), Some(b)) => {
                c.len() > 3 && (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
            }
            _ => true,
        };
        let open = !lines.iter().all(closed);
        let mut new = shape(vec![index], lines.clone(), open);
        // Vereint kann es weitere berühren oder umschließen.
        while let Some((other, shared)) = shapes.iter().enumerate().find_map(|(i, s)| {
            let (belong, shared) = relation(s, &new);
            belong.then_some((i, shared))
        }) {
            let old = shapes.swap_remove(other);
            // Ganz im anderen: Eine Linie in einer Platte verbindet diese
            // nicht mit der Platte daneben.
            let within = |s: &Shape| shared * 20 >= s.count * 19;
            let open = match (old.open, new.open) {
                (true, false) => !within(&old),
                (false, true) => !within(&new),
                (old, _) => old,
            };
            new.members.extend(old.members);
            new.lines.extend(old.lines);
            new = shape(new.members, new.lines, open);
        }
        shapes.push(new);
    }
    let mut result: Vec<Group> = shapes
        .into_iter()
        .map(|s| {
            let mut members = s.members;
            members.sort_unstable();
            Group {
                members,
                solid: s.solid,
            }
        })
        .chain(empty)
        .collect();
    result.sort_by_key(|g| g.members[0]);
    result
}

/// Auf welchen der `pieces` ein Element liegt (Linien in mm): alle, durch
/// deren Fläche ein nennenswerter Teil seiner Linien läuft. Mit `covers`
/// zählen auch Teile, die es überdeckt (ein Bild größer als das Teil).
pub(crate) fn lies_on(item: &[Contour], covers: bool, pieces: &[Vec<Contour>]) -> Vec<usize> {
    let area = |lines: &[Contour]| {
        let e = extent(lines);
        let cell = ((e[2] - e[0]).max(e[3] - e[1]) / 2000.0).max(0.25);
        let size = [cells(e[2] - e[0], cell), cells(e[3] - e[1], cell)];
        let (mask, _) = silhouette(&in_cells(lines, [e[0], e[1]], cell), size);
        (mask, [e[0], e[1]], cell)
    };
    // Anteil der Punkte in der Fläche, mindestens `inset` Zellen vom Rand.
    let share = |points: &[[f64; 2]], (mask, origin, cell): &(Mask, [f64; 2], f64), inset: f64| {
        let hits = points.iter().filter(|p| {
            let hit = |dx: f64, dy: f64| {
                let x = ((p[0] - origin[0]) / cell).floor() + dx;
                let y = ((p[1] - origin[1]) / cell).floor() + dy;
                x >= 0.0
                    && y >= 0.0
                    && x < mask.w as f64
                    && y < mask.h as f64
                    && mask.cells[y as usize * mask.w + x as usize]
            };
            hit(0.0, 0.0)
                && [(inset, 0.0), (-inset, 0.0), (0.0, inset), (0.0, -inset)]
                    .iter()
                    .all(|(dx, dy)| hit(*dx, *dy))
        });
        hits.count() as f64 / points.len().max(1) as f64
    };
    let samples = |lines: &[Contour]| -> Vec<[f64; 2]> {
        let mut points: Vec<[f64; 2]> = lines.iter().filter_map(|l| l.first().copied()).collect();
        for s in lines.iter().flat_map(|l| l.windows(2)) {
            let length = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
            let steps = (length / 0.25).ceil().clamp(1.0, 4000.0);
            points.extend((1..=steps as usize).map(|k| {
                let t = k as f64 / steps;
                [0, 1].map(|i| s[0][i] + (s[1][i] - s[0][i]) * t)
            }));
        }
        points
    };
    if item.iter().all(Vec::is_empty) {
        return Vec::new();
    }
    let e = extent(item);
    let points = samples(item);
    let own = covers.then(|| area(item));
    let shares = |inset: f64| -> Vec<f64> {
        pieces
            .iter()
            .map(|piece| {
                let o = extent(piece);
                if e[0] > o[2] || e[1] > o[3] || o[0] > e[2] || o[1] > e[3] {
                    return 0.0;
                }
                let covered = own
                    .as_ref()
                    .map_or(0.0, |own| share(&samples(piece), own, inset));
                share(&points, &area(piece), inset).max(covered)
            })
            .collect()
    };
    let most = |shares: &[f64]| shares.iter().copied().fold(0.0, f64::max);
    let inner = shares(2.0);
    let largest = most(&inner);
    if largest > 0.0 {
        return (0..pieces.len())
            .filter(|i| inner[*i] > 0.0 && (inner[*i] >= 0.03 || inner[*i] == largest))
            .collect();
    }
    // Nur auf Kanten, vielleicht mehrerer Teile: zu einem davon.
    let edge = shares(0.0);
    let largest = most(&edge);
    (0..pieces.len())
        .find(|i| largest > 0.0 && edge[*i] == largest)
        .into_iter()
        .collect()
}

/// Das Element, dessen umschließendes Rechteck `item` am nächsten liegt, bei
/// Gleichstand das kleinste.
pub(crate) fn nearest(item: &[Contour], pieces: &[Vec<Contour>]) -> Option<usize> {
    let e = extent(item);
    let key = |piece: &Vec<Contour>| {
        let o = extent(piece);
        let away = |i: usize| (o[i] - e[i + 2]).max(e[i] - o[i + 2]).max(0.0);
        (away(0).hypot(away(1)), (o[2] - o[0]) * (o[3] - o[1]))
    };
    (0..pieces.len())
        .filter(|i| pieces[*i].iter().any(|c| !c.is_empty()))
        .min_by(|a, b| {
            let (a, b) = (key(&pieces[*a]), key(&pieces[*b]));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        })
}

// ----------------------------------------------------------- Platzierung

/// Ein Teil in einer Drehung für eine Ansicht des Rasters.
struct Stamp {
    /// Drehung im Koordinatensystem der Fläche.
    degrees: i32,
    w: usize,
    h: usize,
    count: usize,
    /// Belegte Abschnitte `[Zeile, erste Zelle, Länge]`.
    runs: Vec<[i32; 3]>,
    /// Konvexe Hülle der belegten Zellen.
    hull: Vec<[f64; 2]>,
}

impl Stamp {
    fn new(degrees: i32, mask: &Mask) -> Self {
        let mut runs = Vec::new();
        for (y, row) in mask.cells.chunks(mask.w).enumerate() {
            let mut start = None;
            for x in 0..=mask.w {
                match (start, row.get(x).copied().unwrap_or(false)) {
                    (None, true) => start = Some(x),
                    (Some(s), false) => {
                        runs.push([y as i32, s as i32, (x - s) as i32]);
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        let corners = runs.iter().flat_map(|[y, x, length]| {
            [(0, 0), (0, 1), (*length, 0), (*length, 1)]
                .map(|(dx, dy)| [f64::from(x + dx), f64::from(y + dy)])
        });
        let hull = convex_hull(corners.collect());
        // Lange Abschnitte zuerst: Sie scheiden Plätze am schnellsten aus.
        runs.sort_by_key(|r| -r[2]);
        Self {
            degrees,
            w: mask.w,
            h: mask.h,
            count: mask.count(),
            runs,
            hull,
        }
    }
}

/// Freie Zellen beim Füllen.
#[derive(Clone)]
struct Sheet {
    w: usize,
    h: usize,
    /// Zahl der freien Zellen ab hier nach rechts, belegte negativ.
    right: Vec<i32>,
}

impl Sheet {
    fn new(mask: &Mask) -> Self {
        let mut sheet = Self {
            w: mask.w,
            h: mask.h,
            right: mask.cells.iter().map(|c| if *c { 1 } else { -1 }).collect(),
        };
        for y in 0..sheet.h {
            sheet.measure(y);
        }
        sheet
    }

    /// Zählt eine Zeile neu; bisher stimmen nur die Vorzeichen.
    fn measure(&mut self, y: usize) {
        let row = &mut self.right[y * self.w..(y + 1) * self.w];
        for x in (0..row.len()).rev() {
            let sign = row[x].signum();
            row[x] = match row.get(x + 1) {
                Some(next) if next.signum() == sign => next + sign,
                _ => sign,
            };
        }
    }

    /// Oberster, dann linker Platz innerhalb der ersten `width` Spalten.
    fn find(&self, stamp: &Stamp, width: usize) -> Option<[usize; 2]> {
        if stamp.w > width || stamp.h > self.h {
            return None;
        }
        let mut last = 0;
        for y in 0..=self.h - stamp.h {
            let mut x = 0;
            'next: while x <= width - stamp.w {
                // Der zuletzt störende Abschnitt stört meist wieder.
                for i in std::iter::once(last).chain(0..stamp.runs.len()) {
                    let [dy, dx, length] = stamp.runs[i];
                    let free = self.right[(y + dy as usize) * self.w + x + dx as usize];
                    if free < length {
                        x += if free > 0 { free + 1 } else { -free } as usize;
                        last = i;
                        continue 'next;
                    }
                }
                return Some([x, y]);
            }
        }
        None
    }

    /// Belegt den Platz samt Abstand `gap` (in Zellen) ringsum.
    fn block(&mut self, stamp: &Stamp, [px, py]: [usize; 2], gap: f64) {
        let reach = (gap - EPS).ceil().max(0.0) as i32;
        let mut touched = vec![false; self.h];
        for dy in -reach..=reach {
            let side = reach_beside(gap, dy);
            for [row, start, length] in &stamp.runs {
                let y = py as i32 + row + dy;
                if y < 0 || y >= self.h as i32 {
                    continue;
                }
                let from = (px as i32 + start - side).max(0) as usize;
                let to = ((px as i32 + start + length + side).max(0) as usize).min(self.w);
                let y = y as usize;
                self.right[y * self.w + from..y * self.w + to].fill(-1);
                touched[y] = true;
            }
        }
        for y in (0..self.h).filter(|y| touched[*y]) {
            self.measure(y);
        }
    }

    /// Zellen im größten freien Rechteck.
    fn largest_rectangle(&self) -> usize {
        let mut heights = vec![0usize; self.w + 1];
        let mut best = 0;
        let mut stack: Vec<usize> = Vec::new();
        for row in self.right.chunks(self.w) {
            for (height, free) in heights.iter_mut().zip(row) {
                *height = if *free > 0 { *height + 1 } else { 0 };
            }
            for x in 0..=self.w {
                while let Some(&top) = stack.last()
                    && heights[top] >= heights[x]
                {
                    stack.pop();
                    let left = stack.last().map_or(0, |l| l + 1);
                    best = best.max(heights[top] * (x - left));
                }
                stack.push(x);
            }
            stack.clear();
        }
        best
    }
}

/// Belegte Zellen, dann größtes freies Rechteck abzüglich Verschnitt.
type Score = (usize, i64);

/// Eine gefüllte Fläche.
#[derive(Clone)]
struct Fill {
    /// Teil und Platz.
    placed: Vec<(usize, Spot)>,
    score: Score,
}

struct Arranger<'a> {
    parts: &'a [Vec<Contour>],
    /// Was schon auf dem Bett liegt.
    fixed: &'a [Vec<Contour>],
    /// Fläche der Teile in Zellen.
    areas: Vec<usize>,
    /// Drehungen je Teil im Koordinatensystem der Fläche.
    turns: Vec<Vec<i32>>,
    rotation: NestRotation,
    cell: f64,
    gap: f64,
}

/// Fläche eines Vielecks.
fn polygon_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// Richtungen der Hauptkanten in ganzen Grad (0 bis 89), längste zuerst.
/// Leer, wenn keine Richtung heraussticht (Kreis, gerissener Rand).
fn edge_directions(contours: &[Contour], count: usize) -> Vec<i32> {
    let mut lengths = [0.0; 90];
    for contour in contours {
        let n = contour.len();
        for i in 0..n {
            let (a, b) = (contour[i], contour[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            if dx.hypot(dy) > 1e-6 {
                let degrees = dy.atan2(dx).to_degrees().round() as i32;
                lengths[degrees.rem_euclid(90) as usize] += dx.hypot(dy);
            }
        }
    }
    let total: f64 = lengths.iter().sum();
    let mut order: Vec<i32> = (0..90)
        .filter(|d| lengths[*d as usize] > total * 0.12)
        .collect();
    order.sort_by(|a, b| lengths[*b as usize].total_cmp(&lengths[*a as usize]));
    // Fast gleiche Richtungen (Rundung) nur einmal.
    let mut result: Vec<i32> = Vec::new();
    for direction in order {
        let apart = |other: &i32| {
            let d = (direction - other).abs();
            d.min(90 - d) > 2
        };
        if result.len() < count && result.iter().all(apart) {
            result.push(direction);
        }
    }
    result
}

/// Führt `job` für 0 bis `count` auf allen Kernen aus; Ergebnisse in
/// Reihenfolge, unabhängig von den Threads.
fn parallel<T: Send>(count: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(count);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= count {
                            return done;
                        }
                        done.push((i, job(i)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("Platzierung ohne Absturz"))
            .collect()
    });
    results.sort_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, result)| result).collect()
}

/// Einfacher Zufallsgenerator: gleiche Eingaben, gleiches Ergebnis.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }
}

/// So viele Zellen neben einem Teil bleiben `dy` Zeilen weiter frei, damit
/// der Abstand `gap` (in Zellen) eingehalten ist.
fn reach_beside(gap: f64, dy: i32) -> i32 {
    if gap <= EPS {
        return 0;
    }
    // Zwischen den nächsten Kanten zweier Zellen liegt eine weniger.
    let between = f64::from((dy.abs() - 1).max(0));
    ((gap * gap - between * between).max(0.0).sqrt() - EPS)
        .ceil()
        .max(0.0) as i32
}

/// Eine Ansicht der Fläche: gedreht und gespiegelt, gefüllt von oben links.
struct View {
    frame: i32,
    symmetry: usize,
    /// Ecke (mm) und Größe des ungespiegelten Rasters.
    origin: [f64; 2],
    size: [usize; 2],
    sheet: Sheet,
    stamps: HashMap<usize, Vec<Stamp>>,
}

/// Reihenfolge der Teile und nutzbare Breite in Hundertsteln.
#[derive(Clone, PartialEq)]
struct Plan {
    order: Vec<usize>,
    width: usize,
}

impl<'a> Arranger<'a> {
    fn new(
        parts: &'a [Vec<Contour>],
        regions: &[Remnant],
        fixed: &'a [Vec<Contour>],
        gap_mm: f64,
        rotation: NestRotation,
    ) -> Self {
        let largest = regions
            .iter()
            .map(|r| {
                let [_, _, w, h] = r.bounds();
                w * h
            })
            .fold(0.0, f64::max);
        let cell = (largest / MAX_CELLS).sqrt().max(CELL_MM);
        let turns = parts
            .iter()
            .map(|part| {
                let mut turns = vec![0];
                if rotation == NestRotation::Free {
                    // Die Hauptkanten des Teils an der Kante der Fläche, egal
                    // wie es bisher gedreht ist.
                    let edges = edge_directions(part, 2);
                    if !edges.is_empty() {
                        turns = edges.into_iter().map(|d| -d).collect();
                    }
                }
                if rotation != NestRotation::None {
                    turns = turns
                        .iter()
                        .flat_map(|t| [0, 90, 180, 270].map(|q| t + q))
                        .collect();
                }
                turns
            })
            .collect();
        let mut arranger = Self {
            parts,
            fixed,
            areas: Vec::new(),
            turns,
            rotation,
            cell,
            gap: gap_mm / cell,
        };
        arranger.areas = (0..parts.len())
            .map(|p| arranger.mask(p, 0).count())
            .collect();
        arranger
    }

    fn mask(&self, part: usize, degrees: i32) -> Mask {
        let turned = rotate_all(&self.parts[part], degrees);
        let e = extent(&turned);
        let size = [cells(e[2] - e[0], self.cell), cells(e[3] - e[1], self.cell)];
        silhouette(&in_cells(&turned, [e[0], e[1]], self.cell), size).0
    }

    /// Füllt eine Fläche mit möglichst vielen der Teile `wanted`.
    fn fill(&self, region: &Remnant, wanted: &[usize]) -> Fill {
        // Schräge Flächen: Raster an ihren Hauptkanten ausrichten.
        let mut frames = Vec::new();
        if self.rotation == NestRotation::Free {
            let outline = simplify_closed(&region.outline, EDGE_TOLERANCE_MM);
            frames = edge_directions(&[outline], 3);
        }
        if frames.is_empty() {
            return self.fill_frames(region, wanted, &[0]);
        }
        let best = self.fill_frames(region, wanted, &frames);
        if best.placed.len() < wanted.len() && !frames.contains(&0) {
            let other = self.fill_frames(region, wanted, &[0]);
            if other.score.0 > best.score.0 {
                return other;
            }
        }
        best
    }

    fn fill_frames(&self, region: &Remnant, wanted: &[usize], frames: &[i32]) -> Fill {
        let grids: Vec<([f64; 2], Mask)> = frames.iter().map(|f| self.grid(region, *f)).collect();
        // Masken nur einmal je Drehung; doppelte (Rechteck um 180°) entfallen.
        let masks: HashMap<usize, Vec<(i32, Mask)>> = wanted
            .iter()
            .map(|&part| {
                let mut different: Vec<(i32, Mask)> = Vec::new();
                for degrees in &self.turns[part] {
                    let mask = self.mask(part, *degrees);
                    if different.iter().all(|(_, m)| *m != mask) {
                        different.push((*degrees, mask));
                    }
                }
                (part, different)
            })
            .collect();
        let views = parallel(frames.len() * 8, |i| {
            let (index, symmetry) = (i / 8, i % 8);
            let (origin, grid) = &grids[index];
            let view = |(degrees, mask): &(i32, Mask)| Stamp::new(*degrees, &mask.view(symmetry));
            View {
                frame: frames[index],
                symmetry,
                origin: *origin,
                size: [grid.w, grid.h],
                sheet: Sheet::new(&grid.view(symmetry)),
                stamps: masks
                    .iter()
                    .map(|(part, turns)| (*part, turns.iter().map(view).collect()))
                    .collect(),
            }
        });
        // Anfangsversuche: jede Ecke, mehrere Reihenfolgen und Breiten. Mit
        // begrenzter Breite entstehen kompakte Blöcke statt langer Reihen.
        let plans = self.first_plans(wanted, &masks);
        let mut attempts: Vec<(usize, Plan, Attempt)> = parallel(views.len() * plans.len(), |i| {
            let (view, plan) = (i / plans.len(), &plans[i % plans.len()]);
            (view, plan.clone(), self.attempt(&views[view], plan))
        });
        // Stabil sortiert: Bei Gleichstand gewinnt der frühere Versuch.
        attempts.sort_by_key(|a| std::cmp::Reverse(a.2.score));
        attempts.truncate(IMPROVED);
        // Die besten durch kleine Änderungen verbessern.
        let rounds = if wanted.len() < 2 {
            0
        } else {
            (6000 / wanted.len()).clamp(20, 400)
        };
        let improved = parallel(attempts.len(), |i| {
            let (view, plan, first) = &attempts[i];
            let view = &views[*view];
            let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ (i as u64 + 1));
            let (mut plan, mut best) = (plan.clone(), first.clone());
            for _ in 0..rounds {
                let next = changed(&plan, &best.missing, &mut random);
                if next == plan {
                    continue;
                }
                let attempt = self.attempt(view, &next);
                // Gleich gute übernehmen: So bleibt die Suche nicht stecken.
                if attempt.score >= best.score {
                    (plan, best) = (next, attempt);
                }
            }
            (view, best)
        });
        let mut best: Option<&(&View, Attempt)> = None;
        for candidate in &improved {
            if best.is_none_or(|b| candidate.1.score > b.1.score) {
                best = Some(candidate);
            }
        }
        best.map_or(
            Fill {
                placed: Vec::new(),
                score: (0, 0),
            },
            |(view, attempt)| self.on_bed(view, attempt),
        )
    }

    /// Reihenfolgen nach Größe, je mit verschiedenen Breiten.
    fn first_plans(&self, wanted: &[usize], masks: &HashMap<usize, Vec<(i32, Mask)>>) -> Vec<Plan> {
        let side = |p: usize| (masks[&p][0].1.w, masks[&p][0].1.h);
        let sorted = |key: &dyn Fn(usize) -> usize| {
            let mut order = wanted.to_vec();
            order.sort_by_key(|p| std::cmp::Reverse(key(*p)));
            order
        };
        let mut orders = vec![sorted(&|p| self.areas[p])];
        let mut widths = vec![100];
        if wanted.len() > 1 {
            widths.extend([75, 50]);
            if wanted.len() <= MANY_PARTS {
                orders.push(sorted(&|p| side(p).0.max(side(p).1)));
                orders.push(sorted(&|p| side(p).0.min(side(p).1)));
                widths.extend([90, 60, 40, 30]);
            }
        }
        orders.dedup();
        orders
            .iter()
            .flat_map(|order| {
                widths.iter().map(|width| Plan {
                    order: order.clone(),
                    width: *width,
                })
            })
            .collect()
    }

    /// Freie Zellen der um `-frame` Grad gedrehten Fläche und die Ecke des
    /// Rasters in mm.
    fn grid(&self, region: &Remnant, frame: i32) -> ([f64; 2], Mask) {
        let contours: Vec<Contour> = region.contours().cloned().collect();
        let turned = rotate_all(&contours, -frame);
        let e = extent(&turned);
        let [w, h] = [cells(e[2] - e[0], self.cell), cells(e[3] - e[1], self.cell)];
        let lines = in_cells(&turned, [e[0], e[1]], self.cell);
        let mut mask = Mask {
            w,
            h,
            cells: vec![false; w * h],
        };
        let edges: Vec<[[f64; 2]; 2]> = lines
            .iter()
            .flat_map(|c| (0..c.len()).map(move |i| [c[i], c[(i + 1) % c.len()]]))
            .collect();
        // Innen nach der Zellmitte (gerade/ungerade, so fallen Löcher heraus) …
        for y in 0..h {
            let middle = y as f64 + 0.5;
            let mut hits: Vec<f64> = edges
                .iter()
                .filter(|[a, b]| (a[1] > middle) != (b[1] > middle))
                .map(|[a, b]| a[0] + (b[0] - a[0]) * (middle - a[1]) / (b[1] - a[1]))
                .collect();
            hits.sort_by(f64::total_cmp);
            for pair in hits.chunks_exact(2) {
                let from = (pair[0] - 0.5).ceil().max(0.0) as usize;
                let to = ((pair[1] - 0.5).ceil().max(0.0) as usize).min(w);
                if from < to {
                    mask.cells[y * w + from..y * w + to].fill(true);
                }
            }
        }
        // … und ohne die Zellen, durch die der Rand läuft.
        for [a, b] in edges {
            cross(a, b, [w, h], false, |x, y| mask.cells[y * w + x] = false);
        }
        for part in self.fixed {
            self.keep_clear(&mut mask, &rotate_all(part, -frame), [e[0], e[1]]);
        }
        ([e[0], e[1]], mask)
    }

    /// Nimmt die Fläche der Linien und den Abstand darum aus der Maske, deren
    /// linke obere Ecke bei `origin` liegt.
    fn keep_clear(&self, mask: &mut Mask, lines: &[Contour], origin: [f64; 2]) {
        if lines.iter().all(Vec::is_empty) {
            return;
        }
        let e = extent(lines);
        let far = |i: usize, size: usize| {
            e[i] > origin[i] + (size as f64 + self.gap) * self.cell
                || e[i + 2] < origin[i] - self.gap * self.cell
        };
        if far(0, mask.w) || far(1, mask.h) {
            return;
        }
        // Im selben Raster, damit die Zellen aufeinander liegen.
        let first = [0, 1].map(|i| ((e[i] - origin[i]) / self.cell).floor());
        let corner = [0, 1].map(|i| origin[i] + first[i] * self.cell);
        let size = [0, 1].map(|i| cells(e[i + 2] - corner[i], self.cell));
        let (own, _) = silhouette(&in_cells(lines, corner, self.cell), size);
        let reach = (self.gap - EPS).ceil().max(0.0) as i64;
        for (row, line) in own.cells.chunks(own.w).enumerate() {
            let mut runs = Vec::new();
            let mut x = 0;
            while x < own.w {
                let length = line[x..].iter().take_while(|c| **c).count();
                if length > 0 {
                    runs.push((x as i64, length as i64));
                }
                x += length + 1;
            }
            for dy in -reach..=reach {
                let y = first[1] as i64 + row as i64 + dy;
                if y < 0 || y >= mask.h as i64 {
                    continue;
                }
                let side = reach_beside(self.gap, dy as i32) as i64;
                for (start, length) in &runs {
                    let from = first[0] as i64 + start - side;
                    let to = (from + length + 2 * side).clamp(0, mask.w as i64) as usize;
                    let from = from.clamp(0, to as i64) as usize;
                    let y = y as usize * mask.w;
                    mask.cells[y + from..y + to].fill(false);
                }
            }
        }
    }

    /// Die Plätze eines Versuchs auf dem Bett.
    fn on_bed(&self, view: &View, attempt: &Attempt) -> Fill {
        let placed = attempt
            .placed
            .iter()
            .map(|&(part, turn, at)| {
                let stamp = &view.stamps[&part][turn];
                let size = if view.symmetry & 4 == 0 {
                    [stamp.w, stamp.h]
                } else {
                    [stamp.h, stamp.w]
                };
                let at = original(at, size, view.size, view.symmetry);
                (
                    part,
                    self.spot(part, view.frame, stamp.degrees, view.origin, at),
                )
            })
            .collect();
        Fill {
            placed,
            score: attempt.score,
        }
    }

    /// Lage auf dem Bett für die Zelle `at` im um `frame` gedrehten Raster.
    fn spot(
        &self,
        part: usize,
        frame: i32,
        degrees: i32,
        origin: [f64; 2],
        at: [usize; 2],
    ) -> Spot {
        let points: Vec<[f64; 2]> = self.parts[part].iter().flatten().copied().collect();
        let inner = turned(&points, degrees);
        let shift = [0, 1].map(|i| origin[i] + at[i] as f64 * self.cell - inner.min[i]);
        let shift = rotated(shift, frame);
        // −180 < Winkel ≤ 180
        let total = 180 - (180 - degrees - frame).rem_euclid(360);
        let orientation = turned(&points, total);
        Spot {
            x: shift[0] + orientation.min[0],
            y: shift[1] + orientation.min[1],
            orientation,
        }
    }

    /// Legt die Teile der Reihe nach so weit oben wie möglich ab.
    fn attempt(&self, view: &View, plan: &Plan) -> Attempt {
        let mut sheet = view.sheet.clone();
        let width = (sheet.w * plan.width / 100).max(1);
        let mut placed = Vec::new();
        let mut missing = Vec::new();
        let mut used = 0;
        let mut covered = 0;
        let mut corners = Vec::new();
        for &part in &plan.order {
            let mut best: Option<((usize, usize), usize, [usize; 2])> = None;
            for (turn, stamp) in view.stamps[&part].iter().enumerate() {
                if let Some(at) = sheet.find(stamp, width) {
                    let key = (at[1] + stamp.h, at[0] + stamp.w);
                    if best.is_none_or(|b| key < b.0) {
                        best = Some((key, turn, at));
                    }
                }
            }
            let Some((_, turn, at)) = best else {
                missing.push(part);
                continue;
            };
            let stamp = &view.stamps[&part][turn];
            sheet.block(stamp, at, self.gap);
            used += self.areas[part].max(1);
            covered += stamp.count as i64;
            corners.extend(
                stamp
                    .hull
                    .iter()
                    .map(|p| [p[0] + at[0] as f64, p[1] + at[1] as f64]),
            );
            placed.push((part, turn, at));
        }
        let waste = polygon_area(&convex_hull(corners)) as i64 - covered;
        Attempt {
            score: (
                used,
                sheet.largest_rectangle() as i64 - WASTE_WEIGHT * waste.max(0),
            ),
            placed,
            missing,
        }
    }
}

/// Der Plan mit einer kleinen zufälligen Änderung; was nicht passte, kommt
/// weiter nach vorn.
fn changed(plan: &Plan, missing: &[usize], random: &mut Random) -> Plan {
    let mut plan = plan.clone();
    let n = plan.order.len();
    match random.below(4) {
        0 => plan.width = 25 + random.below(76),
        1 => plan.order.swap(random.below(n), random.below(n)),
        _ => {
            let from = if missing.is_empty() {
                random.below(n)
            } else {
                let part = missing[random.below(missing.len())];
                plan.order.iter().position(|p| *p == part).unwrap_or(0)
            };
            let part = plan.order.remove(from);
            let to = if missing.is_empty() {
                random.below(n)
            } else {
                random.below(from + 1)
            };
            plan.order.insert(to, part);
        }
    }
    plan
}

/// Ergebnis eines Versuchs.
#[derive(Clone)]
struct Attempt {
    /// Teil, Drehung (Index) und Zelle.
    placed: Vec<(usize, usize, [usize; 2])>,
    missing: Vec<usize>,
    score: Score,
}

/// Wie [`arrange`], aber mit Ziel je Teil: `Some` nennt die einzige Fläche,
/// auf die es darf. Diese Teile kommen zuerst, die übrigen in den Rest.
pub(crate) fn arrange_to(
    parts: &[Vec<Contour>],
    targets: &[Option<usize>],
    regions: &[Remnant],
    fixed: &[Vec<Contour>],
    gap_mm: f64,
    rotation: NestRotation,
) -> Vec<Option<Spot>> {
    let mut spots = vec![None; parts.len()];
    let mut fixed = fixed.to_vec();
    for target in (0..regions.len()).map(Some).chain([None]) {
        let members: Vec<usize> = (0..parts.len()).filter(|p| targets[*p] == target).collect();
        if members.is_empty() {
            continue;
        }
        let own: Vec<Vec<Contour>> = members.iter().map(|p| parts[*p].clone()).collect();
        let allowed = target.map_or(regions, |r| &regions[r..=r]);
        let found = arrange(&own, allowed, &fixed, gap_mm, rotation);
        for (part, spot) in members.into_iter().zip(found) {
            if let Some(spot) = &spot {
                fixed.push(on_spot(&parts[part], spot));
            }
            spots[part] = spot;
        }
    }
    spots
}

/// Die Linien eines Teils an seinem Platz auf dem Bett.
fn on_spot(part: &[Contour], spot: &Spot) -> Vec<Contour> {
    let o = &spot.orientation;
    let shift = [spot.x - o.min[0], spot.y - o.min[1]];
    let mut lines = rotate_all(part, o.degrees);
    for p in lines.iter_mut().flatten() {
        *p = [p[0] + shift[0], p[1] + shift[1]];
    }
    lines
}

/// Verteilt die Teile (Linien in mm) auf die Flächen. Zwischen Teilen und zu
/// dem, was schon auf dem Bett liegt (`fixed`), bleibt `gap_mm` frei. `None`
/// für Teile, die nirgends mehr passen.
fn arrange(
    parts: &[Vec<Contour>],
    regions: &[Remnant],
    fixed: &[Vec<Contour>],
    gap_mm: f64,
    rotation: NestRotation,
) -> Vec<Option<Spot>> {
    let arranger = Arranger::new(parts, regions, fixed, gap_mm, rotation);
    let everything: Vec<usize> = (0..parts.len()).collect();
    let mut spots = vec![None; parts.len()];
    let total: usize = arranger.areas.iter().sum();
    let mut ascending: Vec<&Remnant> = regions.iter().collect();
    ascending.sort_by(|a, b| a.area_mm2.total_cmp(&b.area_mm2));
    // Das kleinste Reststück, auf das alles passt.
    let enough = total as f64 * arranger.cell * arranger.cell * 0.7;
    let mut largest = None;
    for region in ascending.iter().filter(|r| r.area_mm2 >= enough) {
        let fill = arranger.fill(region, &everything);
        if fill.placed.len() == parts.len() {
            for (part, spot) in fill.placed {
                spots[part] = Some(spot);
            }
            return spots;
        }
        largest = Some(fill);
    }
    // Sonst auf mehrere verteilen: kleine oder große Reststücke zuerst.
    let distribute = |order: &[&Remnant], mut first: Option<Fill>| {
        let mut left = everything.clone();
        let mut placed = Vec::new();
        for region in order {
            if left.is_empty() {
                break;
            }
            let fill = first.take().unwrap_or_else(|| arranger.fill(region, &left));
            left.retain(|p| fill.placed.iter().all(|(q, _)| q != p));
            placed.extend(fill.placed);
        }
        placed
    };
    let area = |placed: &[(usize, Spot)]| -> usize {
        placed.iter().map(|(p, _)| arranger.areas[*p]).sum()
    };
    let descending: Vec<&Remnant> = ascending.iter().rev().copied().collect();
    let mut best = distribute(&descending, largest);
    if regions.len() > 1 {
        let other = distribute(&ascending, None);
        if area(&other) > area(&best) {
            best = other;
        }
    }
    for (part, spot) in best {
        spots[part] = Some(spot);
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Contour {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]]
    }

    fn region(outline: Contour, holes: Vec<Contour>) -> Remnant {
        let area = |c: &Contour| {
            (0..c.len())
                .map(|i| {
                    let (a, b) = (c[i], c[(i + 1) % c.len()]);
                    a[0] * b[1] - b[0] * a[1]
                })
                .sum::<f64>()
                .abs()
                / 2.0
        };
        Remnant {
            area_mm2: area(&outline) - holes.iter().map(area).sum::<f64>(),
            outline,
            holes,
        }
    }

    /// Die Linien eines Teils an seinem Platz.
    fn placed(part: &[Contour], spot: &Spot) -> Vec<Contour> {
        let o = &spot.orientation;
        rotate_all(part, o.degrees)
            .into_iter()
            .map(|c| {
                c.into_iter()
                    .map(|p| [p[0] - o.min[0] + spot.x, p[1] - o.min[1] + spot.y])
                    .collect()
            })
            .collect()
    }

    fn inside(contours: &[&Contour], p: [f64; 2]) -> bool {
        let mut inside = false;
        for c in contours {
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                if (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
                {
                    inside = !inside;
                }
            }
        }
        inside
    }

    fn distance(contours: &[&Contour], p: [f64; 2]) -> f64 {
        let mut best = f64::MAX;
        for c in contours {
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = (dx * dx + dy * dy).max(1e-12);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0);
                best = best.min((a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1]));
            }
        }
        best
    }

    /// Prüft unabhängig vom Raster an den Linien selbst: alles im Material,
    /// Abstand eingehalten. Liefert die Zahl der platzierten Teile.
    fn check(
        parts: &[Vec<Contour>],
        regions: &[Remnant],
        gap: f64,
        spots: &[Option<Spot>],
    ) -> usize {
        let all: Vec<Vec<Contour>> = parts
            .iter()
            .zip(spots)
            .filter_map(|(p, s)| s.as_ref().map(|s| placed(p, s)))
            .collect();
        for (i, part) in all.iter().enumerate() {
            let samples: Vec<[f64; 2]> = part
                .iter()
                .flat_map(|c| c.windows(2))
                .flat_map(|s| {
                    (0..=40).map(|k| {
                        let t = f64::from(k) / 40.0;
                        [0, 1].map(|a| s[0][a] + (s[1][a] - s[0][a]) * t)
                    })
                })
                .collect();
            let fits = regions.iter().any(|r| {
                let edges: Vec<&Contour> = r.contours().collect();
                samples
                    .iter()
                    .all(|p| inside(&edges, *p) || distance(&edges, *p) < 0.02)
                    // Kein Loch der Fläche liegt im Teil.
                    && r.holes.iter().all(|h| {
                        let lines: Vec<&Contour> = part.iter().collect();
                        !inside(&lines, h[0])
                    })
            });
            assert!(fits, "Teil {i} ragt aus dem Material: {part:?}");
            for (j, other) in all.iter().enumerate().filter(|(j, _)| *j != i) {
                let lines: Vec<&Contour> = other.iter().collect();
                let (a, b) = (extent(part), extent(other));
                if (0..2).any(|k| a[k] > b[k + 2] + gap || b[k] > a[k + 2] + gap) {
                    continue;
                }
                for p in &samples {
                    let d = distance(&lines, *p);
                    assert!(d >= gap - 0.02, "Teile {i} und {j}: {d} mm");
                    assert!(!inside(&lines, *p) || d < 0.02, "Teile {i}/{j} überlappen");
                }
            }
        }
        all.len()
    }

    #[test]
    fn parts_go_into_a_corner_and_leave_the_largest_rest() {
        let regions = [region(rect(20.0, 30.0, 200.0, 100.0), vec![])];
        let parts = [vec![rect(500.0, 0.0, 50.0, 100.0)]];
        let spots = arrange(&parts, &regions, &[], 1.0, NestRotation::Quarter);
        assert_eq!(check(&parts, &regions, 1.0, &spots), 1);
        // Hochkant an einer kurzen Seite bleiben 149 × 100 mm frei.
        let spot = spots[0].unwrap();
        assert_eq!(spot.orientation.size, [50.0, 100.0]);
        assert!((spot.y - 30.0).abs() < 1e-6);
        assert!((spot.x - 20.0).abs() < 1e-6 || (spot.x - 170.0).abs() < 1e-6);
    }

    #[test]
    fn every_part_goes_to_its_own_target_around_what_is_there() {
        let regions = [
            region(rect(0.0, 0.0, 200.0, 100.0), vec![]),
            region(
                rotate_all(&[rect(300.0, 0.0, 200.0, 100.0)], 12)[0].clone(),
                vec![],
            ),
        ];
        let parts: Vec<Vec<Contour>> = [[60.0, 40.0], [80.0, 50.0], [50.0, 50.0], [30.0, 90.0]]
            .iter()
            .map(|[w, h]| vec![rect(0.0, 0.0, *w, *h)])
            .collect();
        // Liegt schon mitten auf der ersten Fläche.
        let there = vec![rect(90.0, 0.0, 20.0, 100.0)];
        let targets = [Some(1), Some(0), Some(1), None];
        for (rotation, gap) in [
            (NestRotation::Quarter, 0.0),
            (NestRotation::Free, 1.0),
            (NestRotation::Free, 3.0),
        ] {
            let fixed = std::slice::from_ref(&there);
            let spots = arrange_to(&parts, &targets, &regions, fixed, gap, rotation);
            for (part, spot) in spots.iter().enumerate() {
                let spot = spot.unwrap_or_else(|| panic!("Teil {part} fehlt"));
                if let Some(target) = targets[part] {
                    assert_eq!(usize::from(spot.x > 250.0), target, "Teil {part}");
                }
            }
            // Mit dem liegenden Teil zusammen geprüft.
            let mut all = parts.clone();
            all.push(there.clone());
            let mut spots = spots;
            let points: Vec<[f64; 2]> = there[0].clone();
            spots.push(Some(Spot {
                x: 90.0,
                y: 0.0,
                orientation: turned(&points, 0),
            }));
            assert_eq!(check(&all, &regions, gap, &spots), 5);
        }
        // Kein Platz am Ziel: nicht auf eine andere Fläche.
        let big = [vec![rect(0.0, 0.0, 95.0, 95.0)]];
        let spots = arrange_to(
            &big,
            &[Some(0)],
            &regions,
            &[there],
            1.0,
            NestRotation::Free,
        );
        assert!(spots[0].is_none());
    }

    #[test]
    fn irregular_remnant_with_a_hole_is_used_up_to_its_edges() {
        // L-Form mit Loch: Das umschließende Rechteck der Teile passt nicht.
        let outline = vec![
            [0.0, 0.0],
            [200.0, 0.0],
            [200.0, 60.0],
            [60.0, 60.0],
            [60.0, 200.0],
            [0.0, 200.0],
        ];
        let regions = [region(outline, vec![rect(80.0, 10.0, 40.0, 40.0)])];
        let l = vec![
            [0.0, 0.0],
            [70.0, 0.0],
            [70.0, 9.0],
            [30.0, 9.0],
            [30.0, 100.0],
            [0.0, 100.0],
            [0.0, 0.0],
        ];
        let parts = [
            vec![l],
            vec![rect(0.0, 0.0, 70.0, 55.0)],
            vec![rect(0.0, 0.0, 25.0, 90.0)],
            vec![rect(0.0, 0.0, 50.0, 50.0)],
        ];
        for rotation in [NestRotation::Quarter, NestRotation::Free] {
            let spots = arrange(&parts, &regions, &[], 2.0, rotation);
            assert_eq!(check(&parts, &regions, 2.0, &spots), 4, "{rotation:?}");
        }
    }

    #[test]
    fn free_rotation_follows_a_slanted_remnant() {
        let turned = rotate_all(&[rect(100.0, 0.0, 121.0, 61.0)], 23);
        let regions = [region(turned[0].clone(), vec![])];
        let parts = [
            vec![rect(0.0, 0.0, 59.0, 59.0)],
            vec![rect(0.0, 0.0, 59.0, 59.0)],
        ];
        let quarter = arrange(&parts, &regions, &[], 1.0, NestRotation::Quarter);
        assert!(check(&parts, &regions, 1.0, &quarter) < 2);
        let free = arrange(&parts, &regions, &[], 1.0, NestRotation::Free);
        assert_eq!(check(&parts, &regions, 1.0, &free), 2);
    }

    #[test]
    fn stepped_camera_outlines_do_not_tilt_the_parts() {
        // Ein um 12° liegendes Stück, dessen Kanten wie im Kamerabild in
        // halben Millimetern gestuft sind.
        let exact = &rotate_all(&[rect(0.0, 0.0, 326.0, 236.0)], 12)[0];
        let mut outline: Contour = Vec::new();
        for s in exact.windows(2) {
            for k in 0..300 {
                let t = f64::from(k) / 300.0;
                let p = [0, 1].map(|a| s[0][a] + (s[1][a] - s[0][a]) * t);
                outline.push(p.map(|v| (v * 2.0).round() / 2.0));
            }
        }
        let outline = simplify_closed(&outline, 0.5);
        let regions = [region(outline, vec![])];
        let l = vec![
            [0.0, 0.0],
            [120.0, 0.0],
            [120.0, 40.0],
            [40.0, 40.0],
            [40.0, 120.0],
            [0.0, 120.0],
            [0.0, 0.0],
        ];
        let mut parts = vec![
            vec![rect(0.0, 0.0, 150.0, 90.0)],
            vec![l],
            vec![rect(0.0, 0.0, 160.0, 50.0)],
        ];
        // Auch ein zweites Mal, ausgehend von den schon gedrehten Teilen.
        for _ in 0..2 {
            let spots = arrange(&parts, &regions, &[], 1.0, NestRotation::Free);
            assert_eq!(check(&parts, &regions, 1.0, &spots), 3);
            parts = parts
                .iter()
                .zip(&spots)
                .map(|(part, spot)| placed(part, spot.as_ref().unwrap()))
                .collect();
            for part in &parts {
                assert_eq!(edge_directions(part, 1), [12]);
            }
            // Dicht beieinander: höchstens ein Drittel Verschnitt.
            let hull = convex_hull(parts.iter().flatten().flatten().copied().collect());
            let covered: f64 = parts.iter().map(|p| polygon_area(&p[0])).sum();
            let share = covered / polygon_area(&hull);
            assert!(share > 0.67, "{share}");
        }
    }

    #[test]
    fn the_smallest_sufficient_remnant_is_used() {
        let regions = [
            region(rect(0.0, 0.0, 300.0, 200.0), vec![]),
            region(rect(400.0, 0.0, 100.0, 60.0), vec![]),
            region(rect(600.0, 0.0, 30.0, 30.0), vec![]),
        ];
        let parts = [
            vec![rect(0.0, 0.0, 48.0, 58.0)],
            vec![rect(0.0, 0.0, 58.0, 48.0)],
        ];
        let spots = arrange(&parts, &regions, &[], 1.0, NestRotation::Quarter);
        assert_eq!(check(&parts, &regions, 1.0, &spots), 2);
        assert!(
            spots
                .iter()
                .flatten()
                .all(|s| (400.0..500.0).contains(&s.x))
        );
        // Ohne Drehung passen sie dort nicht nebeneinander.
        let spots = arrange(&parts, &regions, &[], 1.0, NestRotation::None);
        assert_eq!(check(&parts, &regions, 1.0, &spots), 2);
        assert!(spots.iter().flatten().all(|s| s.x < 300.0));
    }

    #[test]
    fn several_remnants_share_the_parts_and_the_rest_is_reported() {
        let regions = [
            region(rect(0.0, 0.0, 50.0, 50.0), vec![]),
            region(rect(100.0, 0.0, 30.0, 30.0), vec![]),
        ];
        let parts = [
            vec![rect(0.0, 0.0, 28.0, 28.0)],
            vec![rect(0.0, 0.0, 50.0, 50.0)],
            vec![rect(0.0, 0.0, 80.0, 10.0)],
        ];
        let spots = arrange(&parts, &regions, &[], 1.0, NestRotation::Quarter);
        assert_eq!(check(&parts, &regions, 1.0, &spots), 2);
        assert!(spots[2].is_none());
    }

    #[test]
    fn what_belongs_together_is_grouped() {
        let items = [
            vec![rect(0.0, 0.0, 50.0, 50.0)],
            // Bohrung und Beschriftung in der Platte.
            vec![rect(10.0, 10.0, 5.0, 5.0)],
            vec![vec![[20.0, 20.0], [40.0, 20.0]]],
            // Zweite Platte an der Kante der ersten.
            vec![rect(50.0, 0.0, 50.0, 50.0)],
            // Umriss aus vier Einzellinien.
            vec![vec![[200.0, 0.0], [230.0, 0.0]]],
            vec![vec![[230.0, 30.0], [200.0, 30.0]]],
            vec![vec![[230.0, 0.0], [230.0, 30.0]]],
            vec![vec![[200.0, 30.0], [200.0, 0.0]]],
            vec![],
        ];
        let found = groups(&items);
        let members: Vec<_> = found.iter().map(|g| (g.members.clone(), g.solid)).collect();
        assert_eq!(
            members,
            [
                (vec![0, 1, 2], true),
                (vec![3], true),
                (vec![4, 5, 6, 7], true),
                (vec![8], false),
            ]
        );
    }

    #[test]
    fn a_part_as_large_as_the_remnant_fits_without_a_gap() {
        let regions = [region(rect(3.3, 7.7, 100.0, 40.0), vec![])];
        let parts = [
            vec![rect(0.0, 0.0, 60.0, 40.0)],
            vec![rect(0.0, 0.0, 40.0, 40.0)],
        ];
        let spots = arrange(&parts, &regions, &[], 0.0, NestRotation::Quarter);
        assert_eq!(check(&parts, &regions, 0.0, &spots), 2);
    }

    /// Zeitmessung: `cargo test --profile fast --lib arrange -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn timing_on_a_whole_bed() {
        let regions = [
            region(
                vec![[0.0, 0.0], [990.0, 20.0], [900.0, 590.0], [30.0, 500.0]],
                vec![rect(300.0, 200.0, 150.0, 100.0)],
            ),
            region(rect(1000.0, 0.0, 300.0, 200.0), vec![]),
        ];
        for count in [1, 10, 40, 150] {
            let parts: Vec<Vec<Contour>> = (0..count)
                .map(|i| {
                    let r = 15.0 + f64::from(i * 7 % 23);
                    vec![
                        (0..=60)
                            .map(|k| {
                                let a = f64::from(k % 60) / 60.0 * std::f64::consts::TAU;
                                [r * a.cos(), (r + f64::from(i % 5) * 4.0) * a.sin()]
                            })
                            .collect(),
                    ]
                })
                .collect();
            for rotation in [NestRotation::Quarter, NestRotation::Free] {
                let start = std::time::Instant::now();
                let spots = arrange(&parts, &regions, &[], 1.0, rotation);
                let time = start.elapsed();
                let fitted = check(&parts, &regions, 1.0, &spots);
                println!("{count} Teile, {rotation:?}: {fitted} platziert, {time:?}");
            }
        }
    }
}
