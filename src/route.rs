//! Where a wire runs. A wire is a smooth curve from its output pin to its
//! input pin when that curve is clear of every part. Otherwise, as for a wire
//! that feeds back to the part it leaves, it is routed around the parts along
//! horizontal and vertical lines, with rounded corners.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use egui::{Pos2, Rect, pos2, vec2};

use crate::circuit::Component;
use crate::layout::{self, PIN_LEAD};

/// How close a smooth curve may come to a part.
const CURVE_CLEARANCE: f32 = 4.0;
/// How far a routed wire keeps from a part: twice a pin's lead, so a wire
/// passing a part is as far from its pins as the pins are from its body.
const CLEARANCE: f32 = 20.0;
/// How far any wire keeps from the pins it doesn't connect to, measured from
/// the pin's centre. The pin dot and its highlight ring reach about 7.
const PIN_CLEARANCE: f32 = 10.0;
/// What a corner costs, in pixels of extra length, so routes prefer few bends.
const BEND_COST: f32 = 20.0;
const CORNER_RADIUS: f32 = 10.0;
/// Routed wires run a little way straight out of and into their pins.
const STUB: f32 = PIN_LEAD;

/// What wires must stay clear of.
#[derive(Default)]
pub struct Obstacles {
    /// The bodies of all parts, and their names.
    pub bodies: Vec<Rect>,
    /// Where all pins are.
    pub pins: Vec<Pos2>,
}

pub fn obstacles<'a>(components: impl IntoIterator<Item = &'a Component>) -> Obstacles {
    let mut found = Obstacles::default();
    for c in components {
        found.bodies.push(layout::body_rect(c));
        found.bodies.extend(layout::label_rect(c));
        found.pins.extend(layout::pins(c).map(|(_, at)| at));
    }
    found
}

/// The points of the wire from an output pin at `from` to an input pin at `to`.
/// Only the pins at its own two ends may touch it.
pub fn wire_path(from: Pos2, to: Pos2, obstacles: &Obstacles) -> Vec<Pos2> {
    let curve = layout::wire_polyline(from, to);
    let hits_body = obstacles.bodies.iter().any(|o| {
        let o = o.expand(CURVE_CLEARANCE);
        curve.windows(2).any(|s| segment_enters(s[0], s[1], o))
    });
    let near_other_pin = obstacles
        .pins
        .iter()
        .filter(|&&p| p.distance(from) > 0.5 && p.distance(to) > 0.5)
        .any(|&p| layout::distance_to_polyline(p, &curve) < PIN_CLEARANCE);
    if !hits_body && !near_other_pin {
        return curve;
    }
    route_around(from, to, &obstacles.bodies).unwrap_or(curve)
}

/// Whether the segment passes through the inside of `rect`.
fn segment_enters(a: Pos2, b: Pos2, rect: Rect) -> bool {
    // Liang–Barsky clipping against the open rectangle.
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    let d = b - a;
    for (p, q) in [
        (-d.x, a.x - rect.min.x),
        (d.x, rect.max.x - a.x),
        (-d.y, a.y - rect.min.y),
        (d.y, rect.max.y - a.y),
    ] {
        if p == 0.0 {
            if q <= 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    t0 < t1
}

fn strictly_inside(rect: &Rect, p: Pos2) -> bool {
    p.x > rect.min.x && p.x < rect.max.x && p.y > rect.min.y && p.y < rect.max.y
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dir {
    East,
    West,
    South,
    North,
}

const DIRS: [Dir; 4] = [Dir::East, Dir::West, Dir::South, Dir::North];

/// Shortest route with few bends along the lines that run beside the parts,
/// found by A* over the crossings of those lines.
fn route_around(from: Pos2, to: Pos2, bodies: &[Rect]) -> Option<Vec<Pos2>> {
    let start = from + vec2(STUB, 0.0);
    let goal = to - vec2(STUB, 0.0);
    let walls: Vec<Rect> = bodies
        .iter()
        .map(|b| b.expand(CLEARANCE))
        .filter(|w| !strictly_inside(w, start) && !strictly_inside(w, goal))
        .collect();

    let lines = |extra: [f32; 2], at: fn(&Rect) -> [f32; 2]| {
        let mut v: Vec<f32> = extra.to_vec();
        v.extend(walls.iter().flat_map(at));
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        v
    };
    let xs = lines([start.x, goal.x], |w| [w.min.x, w.max.x]);
    let ys = lines([start.y, goal.y], |w| [w.min.y, w.max.y]);
    let nearest = |v: &[f32], target: f32| {
        (0..v.len())
            .min_by(|&i, &j| (v[i] - target).abs().total_cmp(&(v[j] - target).abs()))
            .unwrap()
    };
    let (sx, sy) = (nearest(&xs, start.x), nearest(&ys, start.y));
    let (gx, gy) = (nearest(&xs, goal.x), nearest(&ys, goal.y));
    let at = |ix: usize, iy: usize| pos2(xs[ix], ys[iy]);

    let free = |a: Pos2, b: Pos2| !walls.iter().any(|w| segment_enters(a, b, *w));
    let cost = |length: f32| (length * 10.0) as i64;
    let state = |ix: usize, iy: usize, dir: usize| (iy * xs.len() + ix) * 4 + dir;
    let heuristic = |ix: usize, iy: usize| cost((xs[ix] - xs[gx]).abs() + (ys[iy] - ys[gy]).abs());

    let mut best = vec![i64::MAX; xs.len() * ys.len() * 4];
    let mut came_from = vec![usize::MAX; best.len()];
    let mut queue = BinaryHeap::new();
    let first = state(sx, sy, 0);
    best[first] = 0;
    queue.push(Reverse((heuristic(sx, sy), 0i64, first)));

    let mut found = None;
    while let Some(Reverse((_, spent, current))) = queue.pop() {
        if spent > best[current] {
            continue;
        }
        let (dir, cell) = (current % 4, current / 4);
        let (ix, iy) = (cell % xs.len(), cell / xs.len());
        if (ix, iy) == (gx, gy) {
            found = Some(current);
            break;
        }
        for (next_dir, d) in DIRS.iter().enumerate() {
            let (nx, ny) = match d {
                Dir::East => (ix + 1, iy),
                Dir::West => (ix.wrapping_sub(1), iy),
                Dir::South => (ix, iy + 1),
                Dir::North => (ix, iy.wrapping_sub(1)),
            };
            if nx >= xs.len() || ny >= ys.len() || !free(at(ix, iy), at(nx, ny)) {
                continue;
            }
            let length = (at(nx, ny) - at(ix, iy)).length();
            let mut step = cost(length);
            if next_dir != dir {
                step += cost(BEND_COST);
            }
            if (nx, ny) == (gx, gy) && next_dir != 0 {
                step += cost(BEND_COST);
            }
            let next = state(nx, ny, next_dir);
            let total = spent + step;
            if total < best[next] {
                best[next] = total;
                came_from[next] = current;
                queue.push(Reverse((total + heuristic(nx, ny), total, next)));
            }
        }
    }

    let mut cells = vec![found?];
    while let Some(&last) = cells.last() {
        match came_from[last] {
            usize::MAX => break,
            previous => cells.push(previous),
        }
    }
    cells.reverse();
    let mut points = vec![from, start];
    points.extend(
        cells
            .iter()
            .map(|&s| at((s / 4) % xs.len(), (s / 4) / xs.len())),
    );
    points.extend([goal, to]);
    Some(round_corners(&straighten(points)))
}

/// Drops repeated points and points in the middle of a straight run.
fn straighten(points: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::new();
    for p in points {
        if out.last().is_some_and(|&q| (q - p).length() < 0.01) {
            continue;
        }
        while out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let same_row = (a.y - b.y).abs() < 0.01 && (b.y - p.y).abs() < 0.01;
            let same_column = (a.x - b.x).abs() < 0.01 && (b.x - p.x).abs() < 0.01;
            if same_row || same_column {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    out
}

fn round_corners(points: &[Pos2]) -> Vec<Pos2> {
    let mut out = vec![points[0]];
    for w in points.windows(3) {
        let (a, b, c) = (w[0], w[1], w[2]);
        let radius = CORNER_RADIUS
            .min((b - a).length() / 2.0)
            .min((c - b).length() / 2.0);
        let enter = b + (a - b).normalized() * radius;
        let leave = b + (c - b).normalized() * radius;
        const STEPS: usize = 6;
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            out.push(pos2(
                u * u * enter.x + 2.0 * u * t * b.x + t * t * leave.x,
                u * u * enter.y + 2.0 * u * t * b.y + t * t * leave.y,
            ));
        }
    }
    out.push(*points.last().unwrap());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::{Circuit, ComponentKind, InputPin, OutputPin, Pin};

    fn enters_any(path: &[Pos2], bodies: &[Rect]) -> bool {
        bodies
            .iter()
            .any(|b| path.windows(2).any(|s| segment_enters(s[0], s[1], *b)))
    }

    fn is_orthogonal_between(path: &[Pos2], from: Pos2, to: Pos2) -> bool {
        path.first() == Some(&from) && path.last() == Some(&to)
    }

    #[test]
    fn a_clear_wire_stays_a_smooth_curve() {
        let (from, to) = (pos2(0.0, 0.0), pos2(200.0, 80.0));
        let far = Rect::from_min_size(pos2(80.0, 300.0), vec2(40.0, 40.0));
        let obstacles = Obstacles {
            bodies: vec![far],
            pins: vec![],
        };
        assert_eq!(
            wire_path(from, to, &obstacles),
            layout::wire_polyline(from, to)
        );
    }

    #[test]
    fn a_wire_goes_around_a_part_in_its_way() {
        let (from, to) = (pos2(0.0, 50.0), pos2(200.0, 50.0));
        let part = Rect::from_min_size(pos2(80.0, 30.0), vec2(40.0, 40.0));
        let obstacles = Obstacles {
            bodies: vec![part],
            pins: vec![],
        };
        let path = wire_path(from, to, &obstacles);
        assert!(is_orthogonal_between(&path, from, to));
        assert!(!enters_any(&path, &[part]));
        assert!(path.iter().any(|p| p.y < part.top() || p.y > part.bottom()));
    }

    #[test]
    fn a_wire_back_to_its_own_part_goes_around_it() {
        let mut c = Circuit::new();
        let ff = c.add(ComponentKind::Dff, pos2(100.0, 100.0));
        c.connect(
            Pin::Output(OutputPin {
                component: ff,
                index: ComponentKind::DFF_QN,
            }),
            Pin::Input(InputPin {
                component: ff,
                index: ComponentKind::DFF_D,
            }),
        )
        .unwrap();
        let wire = c.wires()[0];
        let part = c.component(ff).unwrap();
        let from = layout::output_pin_pos(part, wire.from.index);
        let to = layout::input_pin_pos(part, wire.to.index);
        let bodies = obstacles(c.components());

        let path = wire_path(from, to, &bodies);
        assert!(is_orthogonal_between(&path, from, to));
        assert!(!enters_any(&path, &bodies.bodies), "{path:?}");
        let body = layout::body_rect(part);
        assert!(
            path.iter().any(|p| p.y < body.top() || p.y > body.bottom()),
            "it passes above or below the part"
        );
    }

    #[test]
    fn every_wire_of_a_ripple_counter_avoids_every_part() {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, pos2(0.0, 100.0));
        let clear = c.add(ComponentKind::Switch, pos2(0.0, 260.0));
        let mut clock_from = Pin::Output(OutputPin {
            component: clk,
            index: 0,
        });
        for stage in 0..3 {
            let ff = c.add(
                ComponentKind::Dff,
                pos2(120.0 + 140.0 * stage as f32, 100.0),
            );
            let qn = Pin::Output(OutputPin {
                component: ff,
                index: ComponentKind::DFF_QN,
            });
            let input = |index| {
                Pin::Input(InputPin {
                    component: ff,
                    index,
                })
            };
            c.connect(qn, input(ComponentKind::DFF_D)).unwrap();
            c.connect(clock_from, input(ComponentKind::DFF_CLK))
                .unwrap();
            c.connect(
                Pin::Output(OutputPin {
                    component: clear,
                    index: 0,
                }),
                input(ComponentKind::DFF_RESET),
            )
            .unwrap();
            clock_from = qn;
        }
        let bodies = obstacles(c.components());
        for w in c.wires() {
            let from = layout::output_pin_pos(c.component(w.from.component).unwrap(), w.from.index);
            let to = layout::input_pin_pos(c.component(w.to.component).unwrap(), w.to.index);
            let path = wire_path(from, to, &bodies);
            assert!(is_orthogonal_between(&path, from, to));
            assert!(!enters_any(&path, &bodies.bodies), "{w:?}: {path:?}");
        }
    }

    fn out(component: crate::circuit::ComponentId, index: usize) -> Pin {
        Pin::Output(OutputPin { component, index })
    }

    fn inp(component: crate::circuit::ComponentId, index: usize) -> Pin {
        Pin::Input(InputPin { component, index })
    }

    /// A full adder with its inputs at the given heights.
    fn full_adder(input_y: [f32; 3]) -> Circuit {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, pos2(60.0, input_y[0]));
        let b = c.add(ComponentKind::Switch, pos2(60.0, input_y[1]));
        let cin = c.add(ComponentKind::Switch, pos2(60.0, input_y[2]));
        let xor1 = c.add(ComponentKind::Xor, pos2(200.0, 80.0));
        let and1 = c.add(ComponentKind::And, pos2(200.0, 180.0));
        let xor2 = c.add(ComponentKind::Xor, pos2(340.0, 120.0));
        let and2 = c.add(ComponentKind::And, pos2(340.0, 240.0));
        let or = c.add(ComponentKind::Or, pos2(480.0, 200.0));
        let wires = [
            (a, xor1, 0),
            (b, xor1, 1),
            (a, and1, 0),
            (b, and1, 1),
            (xor1, xor2, 0),
            (cin, xor2, 1),
            (xor1, and2, 0),
            (cin, and2, 1),
            (and1, or, 0),
            (and2, or, 1),
        ];
        for (from, to, input) in wires {
            c.connect(out(from, 0), inp(to, input)).unwrap();
        }
        c
    }

    #[test]
    fn wires_keep_clear_of_pins_they_do_not_connect() {
        for input_y in [
            [60.0, 160.0, 300.0],
            [60.0, 120.0, 200.0],
            [40.0, 100.0, 260.0],
        ] {
            let c = full_adder(input_y);
            let found = obstacles(c.components());
            for w in c.wires() {
                let from =
                    layout::output_pin_pos(c.component(w.from.component).unwrap(), w.from.index);
                let to = layout::input_pin_pos(c.component(w.to.component).unwrap(), w.to.index);
                let path = wire_path(from, to, &found);
                assert!(!enters_any(&path, &found.bodies), "{w:?}: {path:?}");
                for &pin in &found.pins {
                    if pin.distance(from) < 0.5 || pin.distance(to) < 0.5 {
                        continue;
                    }
                    let gap = layout::distance_to_polyline(pin, &path);
                    assert!(
                        gap >= PIN_CLEARANCE - 0.01,
                        "{w:?} passes {gap} from the pin at {pin:?}: {path:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_curve_close_to_another_pin_is_rerouted() {
        // A pin sits right on the straight curve between the two ends.
        let (from, to) = (pos2(0.0, 0.0), pos2(200.0, 0.0));
        let obstacles = Obstacles {
            bodies: vec![],
            pins: vec![pos2(100.0, 3.0), from, to],
        };
        assert_ne!(
            wire_path(from, to, &obstacles),
            layout::wire_polyline(from, to)
        );
        let clear = Obstacles {
            bodies: vec![],
            pins: vec![pos2(100.0, 30.0), from, to],
        };
        assert_eq!(wire_path(from, to, &clear), layout::wire_polyline(from, to));
    }
}
