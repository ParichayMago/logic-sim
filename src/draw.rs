//! Painting components and wires. Everything here takes screen coordinates.

use egui::epaint::Mesh;
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};

use crate::circuit::ComponentKind;

pub const HIGH: Color32 = Color32::from_rgb(80, 220, 100);
pub const LOW: Color32 = Color32::from_rgb(90, 100, 110);
/// Rings an input pin that has nothing wired to it.
pub const EMPTY_PIN: Color32 = Color32::from_rgb(255, 170, 60);
pub const SELECTED: Color32 = Color32::from_rgb(110, 170, 255);
const OUTLINE: Color32 = Color32::from_gray(210);
const BODY: Color32 = Color32::from_gray(48);
const LAMP_ON: Color32 = Color32::from_rgb(255, 210, 60);
const LAMP_OFF: Color32 = Color32::from_gray(60);

pub fn level_color(high: bool) -> Color32 {
    if high { HIGH } else { LOW }
}

pub fn wire(painter: &Painter, path: &[Pos2], high: bool, selected: bool) {
    if selected {
        painter.add(Shape::line(
            path.to_vec(),
            Stroke::new(6.0, SELECTED.gamma_multiply(0.6)),
        ));
    }
    painter.add(Shape::line(
        path.to_vec(),
        Stroke::new(if high { 3.0 } else { 2.0 }, level_color(high)),
    ));
}

pub fn pin(painter: &Painter, at: Pos2, high: bool, hovered: bool) {
    let radius = if hovered { 5.5 } else { 3.5 };
    painter.circle_filled(at, radius, level_color(high));
    if hovered {
        painter.circle_stroke(at, radius + 1.5, Stroke::new(1.5, Color32::WHITE));
    }
}

/// Rings an empty input pin so it stands out among the wired ones.
pub fn empty_pin(painter: &Painter, at: Pos2) {
    painter.circle_stroke(at, 9.0, Stroke::new(2.5, EMPTY_PIN));
    painter.circle_stroke(at, 12.0, Stroke::new(1.0, EMPTY_PIN.gamma_multiply(0.5)));
}

pub struct Body<'a> {
    pub kind: ComponentKind,
    pub rect: Rect,
    pub label: &'a str,
    pub value: bool,
    pub input_pins: &'a [(Pos2, bool)],
    pub output_pins: &'a [(Pos2, bool)],
    pub selected: bool,
    /// Whether a clock is running by itself.
    pub running: bool,
    /// A clock's run/pause button.
    pub button: Option<Rect>,
    /// What a chip calls its input pins and its output pins, top to bottom.
    pub pin_names: Option<(Vec<&'a str>, Vec<&'a str>)>,
}

pub fn body(painter: &Painter, b: &Body<'_>) {
    let stroke = Stroke::new(
        if b.selected { 2.5 } else { 1.5 },
        if b.selected { SELECTED } else { OUTLINE },
    );
    let r = b.rect;
    let (x0, x1, y0, y1, ym) = (r.left(), r.right(), r.top(), r.bottom(), r.center().y);

    // Leads from the pins into the body; `input_reach` is where they end.
    let lead = |from: Pos2, to_x: f32, high: bool| {
        painter.line_segment(
            [from, pos2(to_x, from.y)],
            Stroke::new(2.0, level_color(high)),
        );
    };
    let input_reach = |at: Pos2| match b.kind {
        // Where the curved back edge of the shape is at this height.
        ComponentKind::Or | ComponentKind::Xor | ComponentKind::Nor | ComponentKind::Xnor => {
            let t = ((at.y - y0) / r.height()).clamp(0.0, 1.0);
            x0 + 2.0 * t * (1.0 - t) * 14.0
        }
        ComponentKind::Lamp => r.center().x - 16.0,
        _ => x0,
    };
    for &(at, high) in b.input_pins {
        lead(at, input_reach(at), high);
    }
    for &(at, high) in b.output_pins {
        lead(at, x1, high);
    }

    const BUBBLE: f32 = 4.0;
    let inverted = matches!(
        b.kind,
        ComponentKind::Not | ComponentKind::Nand | ComponentKind::Nor | ComponentKind::Xnor
    );
    // The gate outline, leaving room on the right for the bubble.
    let shape = if inverted {
        Rect::from_min_max(r.min, pos2(x1 - 2.0 * BUBBLE - 1.0, y1))
    } else {
        r
    };

    match b.kind {
        ComponentKind::And | ComponentKind::Nand => and_shape(painter, shape, stroke),
        ComponentKind::Or | ComponentKind::Nor => or_shape(painter, shape, stroke),
        ComponentKind::Xor | ComponentKind::Xnor => xor_shape(painter, shape, stroke),
        ComponentKind::Not => {
            let points = vec![
                pos2(x0, y0 + 4.0),
                pos2(shape.right(), ym),
                pos2(x0, y1 - 4.0),
            ];
            filled_outline(painter, points, pos2(x0 + 10.0, ym), stroke);
        }
        ComponentKind::Switch => {
            painter.rect_filled(r, 6.0, BODY);
            painter.rect_stroke(r, 6.0, stroke, StrokeKind::Inside);
            let track = Rect::from_center_size(r.center(), vec2(26.0, 14.0));
            painter.rect_filled(
                track,
                7.0,
                if b.value {
                    HIGH.gamma_multiply(0.7)
                } else {
                    LOW
                },
            );
            let knob_x = if b.value {
                track.right() - 7.0
            } else {
                track.left() + 7.0
            };
            painter.circle_filled(pos2(knob_x, track.center().y), 5.5, Color32::WHITE);
            painter.text(
                pos2(r.center().x, r.bottom() - 2.0),
                Align2::CENTER_BOTTOM,
                if b.value { "1" } else { "0" },
                FontId::monospace(9.0),
                OUTLINE,
            );
        }
        ComponentKind::Clock => clock_body(painter, b, stroke),
        ComponentKind::High | ComponentKind::Low => {
            painter.rect_filled(r, 4.0, BODY);
            painter.rect_stroke(r, 4.0, stroke, StrokeKind::Inside);
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                if b.kind == ComponentKind::High {
                    "1"
                } else {
                    "0"
                },
                FontId::monospace(14.0),
                level_color(b.value),
            );
        }
        ComponentKind::Dff | ComponentKind::Jk => {
            painter.rect_filled(r, 2.0, BODY);
            painter.rect_stroke(r, 2.0, stroke, StrokeKind::Inside);
            let font = FontId::monospace(12.0);
            let text = |at: Pos2, align, s: &str| {
                painter.text(at, align, s, font.clone(), OUTLINE);
            };
            // An empty name marks the clock input, drawn as a triangle.
            let names: &[&str] = match b.kind {
                ComponentKind::Jk => &["J", "", "K", "R"],
                _ => &["D", "", "R"],
            };
            for (&(at, _), name) in b.input_pins.iter().zip(names) {
                if name.is_empty() {
                    let tip = pos2(x0 + 8.0, at.y);
                    painter.add(Shape::line(
                        vec![pos2(x0, at.y - 5.0), tip, pos2(x0, at.y + 5.0)],
                        stroke,
                    ));
                } else {
                    text(pos2(x0 + 4.0, at.y), Align2::LEFT_CENTER, name);
                }
            }
            if let [q, qn] = *b.output_pins {
                text(pos2(x1 - 4.0, q.0.y), Align2::RIGHT_CENTER, "Q");
                text(pos2(x1 - 4.0, qn.0.y), Align2::RIGHT_CENTER, "Q'");
            }
        }
        ComponentKind::Chip => {
            painter.rect_filled(r, 4.0, BODY);
            painter.rect_stroke(r, 4.0, stroke, StrokeKind::Inside);
            let font = FontId::monospace(12.0);
            let (inputs, outputs) = b
                .pin_names
                .as_ref()
                .map_or((&[][..], &[][..]), |(i, o)| (&i[..], &o[..]));
            for (&(at, _), name) in b.input_pins.iter().zip(inputs) {
                painter.text(
                    pos2(x0 + 4.0, at.y),
                    Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    OUTLINE,
                );
            }
            for (&(at, _), name) in b.output_pins.iter().zip(outputs) {
                painter.text(
                    pos2(x1 - 4.0, at.y),
                    Align2::RIGHT_CENTER,
                    name,
                    font.clone(),
                    OUTLINE,
                );
            }
        }
        ComponentKind::Lamp => {
            let c = r.center();
            if b.value {
                painter.circle_filled(c, 20.0, LAMP_ON.gamma_multiply(0.25));
            }
            painter.circle_filled(c, 16.0, if b.value { LAMP_ON } else { LAMP_OFF });
            painter.circle_stroke(c, 16.0, stroke);
        }
    }

    if inverted {
        let c = pos2(x1 - BUBBLE, ym);
        painter.circle_filled(c, BUBBLE, BODY);
        painter.circle_stroke(c, BUBBLE, stroke);
    }

    if !b.label.is_empty() {
        painter.text(
            pos2(r.center().x, y0 - 3.0),
            Align2::CENTER_BOTTOM,
            b.label,
            FontId::proportional(13.0),
            OUTLINE,
        );
    }
}

fn clock_body(painter: &Painter, b: &Body<'_>, stroke: Stroke) {
    let r = b.rect;
    painter.rect_filled(r, 6.0, BODY);
    painter.rect_stroke(r, 6.0, stroke, StrokeKind::Inside);

    // A square wave whose last half-period shows the current level.
    let (x0, y_high, y_low) = (r.left() + 8.0, r.top() + 7.0, r.top() + 19.0);
    let w = (r.width() - 16.0) / 4.0;
    let level = |high: bool| if high { y_high } else { y_low };
    let mut points = vec![pos2(x0, y_low)];
    for (i, high) in [true, false, true, false].into_iter().enumerate() {
        let x = x0 + w * i as f32;
        points.push(pos2(x, level(!high)));
        points.push(pos2(x, level(high)));
        points.push(pos2(x + w, level(high)));
    }
    painter.add(Shape::line(points, Stroke::new(1.5, LOW)));
    let marker = pos2(r.right() - 8.0, level(b.value));
    painter.circle_filled(marker, 3.0, level_color(b.value));

    let Some(button) = b.button else {
        return;
    };
    painter.rect_filled(
        button,
        3.0,
        if b.running {
            HIGH.gamma_multiply(0.6)
        } else {
            LOW
        },
    );
    let c = button.center();
    if b.running {
        for dx in [-2.5, 2.5] {
            painter.rect_filled(
                Rect::from_center_size(pos2(c.x + dx, c.y), vec2(2.5, 7.0)),
                0.0,
                Color32::WHITE,
            );
        }
    } else {
        painter.add(Shape::convex_polygon(
            vec![
                pos2(c.x - 3.0, c.y - 4.0),
                pos2(c.x + 4.0, c.y),
                pos2(c.x - 3.0, c.y + 4.0),
            ],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
}

fn and_shape(painter: &Painter, r: Rect, stroke: Stroke) {
    let (x0, x1, y0, y1, ym) = (r.left(), r.right(), r.top(), r.bottom(), r.center().y);
    // A half-ellipse, which is a half-circle for the usual 40 high body and
    // stays that deep when the body grows taller with more inputs.
    let (rx, ry) = (
        (r.height() / 2.0).min(20.0).min(r.width() / 2.0),
        r.height() / 2.0,
    );
    let mut points = vec![pos2(x0, y0)];
    points.extend(arc(pos2(x1 - rx, ym), vec2(rx, ry), -90.0, 90.0));
    points.push(pos2(x0, y1));
    filled_outline(painter, points, pos2(x0 + r.width() * 0.4, ym), stroke);
}

/// An OR outline with a second curve behind it.
fn xor_shape(painter: &Painter, r: Rect, stroke: Stroke) {
    let (x0, y0, y1, ym) = (r.left(), r.top(), r.bottom(), r.center().y);
    or_shape(
        painter,
        Rect::from_min_max(pos2(x0 + 7.0, y0), r.max),
        stroke,
    );
    let back: Vec<Pos2> = (0..=16)
        .map(|i| {
            quad(
                pos2(x0, y0),
                pos2(x0 + 14.0, ym),
                pos2(x0, y1),
                i as f32 / 16.0,
            )
        })
        .collect();
    painter.add(Shape::line(back, stroke));
}

fn or_shape(painter: &Painter, r: Rect, stroke: Stroke) {
    let (x0, x1, y0, y1, ym) = (r.left(), r.right(), r.top(), r.bottom(), r.center().y);
    let tip = pos2(x1, ym);
    let steps = 16;
    let t = |i: usize| i as f32 / steps as f32;
    let mut points = Vec::new();
    points
        .extend((0..steps).map(|i| quad(pos2(x0, y0), pos2(x0 + r.width() * 0.6, y0), tip, t(i))));
    points
        .extend((0..steps).map(|i| quad(tip, pos2(x0 + r.width() * 0.6, y1), pos2(x0, y1), t(i))));
    points.extend((0..steps).map(|i| quad(pos2(x0, y1), pos2(x0 + 14.0, ym), pos2(x0, y0), t(i))));
    filled_outline(painter, points, pos2(x0 + r.width() * 0.45, ym), stroke);
}

/// Fills a polygon that is star-shaped around `center`, then outlines it.
fn filled_outline(painter: &Painter, points: Vec<Pos2>, center: Pos2, stroke: Stroke) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, BODY);
    for &p in &points {
        mesh.colored_vertex(p, BODY);
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::closed_line(points, stroke));
}

fn arc(center: Pos2, radius: Vec2, from_deg: f32, to_deg: f32) -> impl Iterator<Item = Pos2> {
    let steps = 24;
    (0..=steps).map(move |i| {
        let a = (from_deg + (to_deg - from_deg) * i as f32 / steps as f32).to_radians();
        center + vec2(radius.x * a.cos(), radius.y * a.sin())
    })
}

fn quad(a: Pos2, c: Pos2, b: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    pos2(
        u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
        u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
    )
}
