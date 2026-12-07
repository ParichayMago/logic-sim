//! Sizes and pin positions of components, in canvas coordinates.

use egui::{Pos2, Rect, Vec2, pos2, vec2};

use crate::circuit::{ChipDef, Component, ComponentKind, InputPin, OutputPin, Pin};

pub const GRID: f32 = 10.0;
/// Pins sit at the end of a short lead sticking out of the body.
pub const PIN_LEAD: f32 = 10.0;
pub const PIN_HIT_RADIUS: f32 = 8.0;

pub fn body_size(kind: ComponentKind) -> Vec2 {
    match kind {
        ComponentKind::And | ComponentKind::Or | ComponentKind::Xor => vec2(50.0, 40.0),
        // Ten wider to make room for the output bubble.
        ComponentKind::Nand | ComponentKind::Nor | ComponentKind::Xnor => vec2(60.0, 40.0),
        ComponentKind::Not | ComponentKind::Switch | ComponentKind::Lamp => vec2(40.0, 40.0),
        ComponentKind::Clock => vec2(50.0, 40.0),
        ComponentKind::High | ComponentKind::Low => vec2(30.0, 20.0),
        ComponentKind::Dff => vec2(60.0, 60.0),
        ComponentKind::Jk => vec2(60.0, 80.0),
        ComponentKind::Chip => vec2(60.0, 40.0),
    }
}

/// The body of a chip made from `def`: tall enough for the pins 20 apart
/// and wide enough for the pin names on both sides.
pub fn chip_size(def: &ChipDef) -> Vec2 {
    let longest = |names: Vec<&str>| names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
    let names = (longest(def.input_names()) + longest(def.output_names())) as f32;
    let width = ((names * 8.0 + 24.0) / GRID).ceil() * GRID;
    let pins = def.input_names().len().max(def.output_names().len()).max(2);
    vec2(width.max(60.0), 20.0 * pins as f32)
}

/// A part's body. Gates grow taller with each input beyond two, so the pins
/// stay 20 apart.
pub fn body_rect(c: &Component) -> Rect {
    let mut size = c.chip().map_or_else(|| body_size(c.kind), chip_size);
    if c.kind.input_range().end() > &c.kind.input_count() {
        size.y = size.y.max(20.0 * c.input_count() as f32);
    }
    Rect::from_min_size(c.pos, size)
}

/// Where a switch's, clock's, lamp's or chip's name sits, above its body. Gates have no name.
pub fn label_rect(c: &Component) -> Option<Rect> {
    matches!(
        c.kind,
        ComponentKind::Switch | ComponentKind::Clock | ComponentKind::Lamp | ComponentKind::Chip
    )
    .then(|| {
        let r = body_rect(c);
        let width = (c.label.chars().count() as f32 * 8.0 + 8.0).max(30.0);
        Rect::from_center_size(pos2(r.center().x, r.top() - 11.0), vec2(width, 18.0))
    })
}

/// The run/pause button on a clock's body.
pub fn clock_button_rect(c: &Component) -> Option<Rect> {
    (c.kind == ComponentKind::Clock).then(|| {
        let r = body_rect(c);
        Rect::from_center_size(pos2(r.center().x, r.bottom() - 9.0), vec2(24.0, 12.0))
    })
}

pub fn snap(p: Pos2) -> Pos2 {
    pos2((p.x / GRID).round() * GRID, (p.y / GRID).round() * GRID)
}

/// Where a component's top-left goes so that its body is centred on `p`.
pub fn placement_for_center(kind: ComponentKind, p: Pos2) -> Pos2 {
    snap(p - body_size(kind) / 2.0)
}

/// Like [`placement_for_center`] for a body of any size, such as a chip's.
pub fn placement_for_size(size: Vec2, p: Pos2) -> Pos2 {
    snap(p - size / 2.0)
}

pub fn input_pin_pos(c: &Component, index: usize) -> Pos2 {
    let r = body_rect(c);
    let y = match c.input_count() {
        1 => r.center().y,
        _ => r.top() + 10.0 + 20.0 * index as f32,
    };
    pos2(r.left() - PIN_LEAD, y)
}

pub fn output_pin_pos(c: &Component, index: usize) -> Pos2 {
    let r = body_rect(c);
    let y = match c.output_count() {
        _ if c.kind == ComponentKind::Chip && c.output_count() > 1 => {
            r.top() + 10.0 + 20.0 * index as f32
        }
        2 => [r.top() + 10.0, r.bottom() - 10.0][index],
        _ => r.center().y,
    };
    pos2(r.right() + PIN_LEAD, y)
}

/// Control points of the curve from an output pin to an input pin.
pub fn wire_curve(from: Pos2, to: Pos2) -> [Pos2; 4] {
    let reach = ((to.x - from.x).abs() / 2.0).max(30.0);
    [from, from + vec2(reach, 0.0), to - vec2(reach, 0.0), to]
}

pub fn wire_polyline(from: Pos2, to: Pos2) -> Vec<Pos2> {
    egui::epaint::CubicBezierShape::from_points_stroke(
        wire_curve(from, to),
        false,
        egui::Color32::TRANSPARENT,
        egui::Stroke::NONE,
    )
    .flatten(Some(0.5))
}

pub fn distance_to_polyline(p: Pos2, line: &[Pos2]) -> f32 {
    line.windows(2)
        .map(|seg| {
            let (a, b) = (seg[0], seg[1]);
            let ab = b - a;
            let t = if ab.length_sq() > 0.0 {
                ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance(a + ab * t)
        })
        .fold(f32::INFINITY, f32::min)
}

pub fn pins(c: &Component) -> impl Iterator<Item = (Pin, Pos2)> + '_ {
    let inputs = (0..c.input_count()).map(move |index| {
        let pin = InputPin {
            component: c.id,
            index,
        };
        (Pin::Input(pin), input_pin_pos(c, index))
    });
    let outputs = (0..c.output_count()).map(move |index| {
        let pin = OutputPin {
            component: c.id,
            index,
        };
        (Pin::Output(pin), output_pin_pos(c, index))
    });
    inputs.chain(outputs)
}
