use egui::{Color32, CursorIcon, Key, Painter, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::circuit::{Circuit, ComponentId, ComponentKind, InputPin, Pin};
use crate::draw;
use crate::layout::{self, GRID, PIN_HIT_RADIUS};

const WIRE_HIT_DISTANCE: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Place(ComponentKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Component(ComponentId),
    /// A wire, identified by the input it drives.
    Wire(InputPin),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Pin(Pin),
    Body(ComponentId),
    Wire(InputPin),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    Moving { id: ComponentId, grab: Vec2 },
    Wiring { from: Pin },
    Panning,
}

pub struct LogicSimApp {
    pub circuit: Circuit,
    pub tool: Tool,
    pub selection: Option<Selection>,
    pan: Vec2,
    drag: Drag,
    /// What was under the pointer when the context menu was opened, and where.
    context: Option<(Option<Hit>, Pos2)>,
    canvas_rect: Rect,
}

impl Default for LogicSimApp {
    fn default() -> Self {
        Self {
            circuit: Circuit::new(),
            tool: Tool::Select,
            selection: None,
            pan: Vec2::ZERO,
            drag: Drag::None,
            context: None,
            canvas_rect: Rect::NOTHING,
        }
    }
}

impl eframe::App for LogicSimApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl LogicSimApp {
    pub fn show(&mut self, ui: &mut Ui) {
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
    }

    /// Screen position of a canvas point, as of the last frame drawn.
    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        p + self.origin()
    }

    fn origin(&self) -> Vec2 {
        self.canvas_rect.min.to_vec2() + self.pan
    }

    fn to_canvas(&self, p: Pos2) -> Pos2 {
        p - self.origin()
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let select = ui
                .add(egui::Button::selectable(
                    self.tool == Tool::Select,
                    "Select",
                ))
                .on_hover_text("Move parts, draw wires and flip switches (Esc)");
            if select.clicked() {
                self.tool = Tool::Select;
            }
            ui.separator();
            for kind in ComponentKind::ALL {
                let active = self.tool == Tool::Place(kind);
                let button = ui
                    .add(egui::Button::selectable(active, kind.name()))
                    .on_hover_text(format!(
                        "Click on the canvas to place a {}. Hold Shift to place several.",
                        kind.name()
                    ));
                if button.clicked() {
                    self.tool = if active {
                        Tool::Select
                    } else {
                        Tool::Place(kind)
                    };
                }
            }
            ui.separator();
            let delete = ui.add_enabled(self.selection.is_some(), egui::Button::new("Delete"));
            if delete
                .on_hover_text("Delete the selected part or wire (Del)")
                .clicked()
            {
                self.delete_selection();
            }
            ui.menu_button("Canvas", |ui| {
                if ui.button("Clear everything").clicked() {
                    self.circuit.clear();
                    self.selection = None;
                    self.pan = Vec2::ZERO;
                }
            });
        });
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let hint = match (self.tool, self.drag) {
                (Tool::Place(kind), _) => format!(
                    "Click to place a {}. Shift-click to place several, Esc to stop.",
                    kind.name()
                ),
                (_, Drag::Wiring { .. }) => "Release on another pin to connect.".to_owned(),
                _ => "Drag pin to pin to wire · Click a switch to flip it · \
                      Drag a part to move it, empty space to pan · Right-click or Del to delete"
                    .to_owned(),
            };
            ui.label(hint);
            if !self.circuit.is_stable() {
                ui.separator();
                ui.colored_label(
                    Color32::from_rgb(255, 170, 60),
                    "⚠ A feedback loop keeps oscillating; values shown are not settled.",
                );
            }
        });
    }

    fn delete_selection(&mut self) {
        match self.selection.take() {
            Some(Selection::Component(id)) => self.circuit.remove(id),
            Some(Selection::Wire(to)) => self.circuit.disconnect(to),
            None => {}
        }
    }

    fn delete(&mut self, hit: Hit) {
        match hit {
            Hit::Body(id) => self.circuit.remove(id),
            Hit::Pin(pin) => self.circuit.remove(pin.component()),
            Hit::Wire(to) => self.circuit.disconnect(to),
        }
        if self.selection.is_some_and(|s| !self.selection_exists(s)) {
            self.selection = None;
        }
    }

    fn selection_exists(&self, s: Selection) -> bool {
        match s {
            Selection::Component(id) => self.circuit.component(id).is_some(),
            Selection::Wire(to) => self.circuit.wire_into(to).is_some(),
        }
    }

    fn hit_pin(&self, p: Pos2) -> Option<Pin> {
        self.circuit
            .components()
            .iter()
            .flat_map(layout::pins)
            .map(|(pin, at)| (pin, at.distance(p)))
            .filter(|&(_, d)| d <= PIN_HIT_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(pin, _)| pin)
    }

    fn hit(&self, p: Pos2) -> Option<Hit> {
        if let Some(pin) = self.hit_pin(p) {
            return Some(Hit::Pin(pin));
        }
        // Later components are drawn on top, so they win.
        if let Some(c) = self
            .circuit
            .components()
            .iter()
            .rev()
            .find(|c| layout::body_rect(c).expand(2.0).contains(p))
        {
            return Some(Hit::Body(c.id));
        }
        self.circuit
            .wires()
            .iter()
            .rev()
            .find(|w| {
                let (from, to) = self.wire_ends(w.from.component, w.to);
                layout::distance_to_polyline(p, &layout::wire_polyline(from, to))
                    <= WIRE_HIT_DISTANCE
            })
            .map(|w| Hit::Wire(w.to))
    }

    fn wire_ends(&self, from: ComponentId, to: InputPin) -> (Pos2, Pos2) {
        let src = self.circuit.component(from).expect("wire source exists");
        let dst = self
            .circuit
            .component(to.component)
            .expect("wire target exists");
        (
            layout::output_pin_pos(src, 0),
            layout::input_pin_pos(dst, to.index),
        )
    }

    fn pin_pos(&self, pin: Pin) -> Option<Pos2> {
        let c = self.circuit.component(pin.component())?;
        Some(match pin {
            Pin::Input(p) => layout::input_pin_pos(c, p.index),
            Pin::Output(p) => layout::output_pin_pos(c, p.index),
        })
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Circuit"));
        self.canvas_rect = response.rect;
        let pointer = response.hover_pos().map(|p| self.to_canvas(p));
        let hovered = pointer.and_then(|p| self.hit(p));

        self.handle_keys(ui);
        self.handle_pointer(ui, &response, hovered);

        // Wiring target: a pin of the opposite kind under the pointer.
        let target = match self.drag {
            Drag::Wiring { from } => pointer.and_then(|p| self.hit_pin(p)).filter(|to| {
                matches!(
                    (from, to),
                    (Pin::Input(_), Pin::Output(_)) | (Pin::Output(_), Pin::Input(_))
                )
            }),
            _ => None,
        };
        let highlighted_pin = match (self.drag, hovered) {
            (Drag::Wiring { .. }, _) => target,
            (Drag::None, Some(Hit::Pin(pin))) if self.tool == Tool::Select => Some(pin),
            _ => None,
        };

        self.set_cursor(ui, hovered);
        self.paint(&painter, pointer, highlighted_pin);

        response.context_menu(|ui| self.context_menu(ui));
    }

    fn handle_keys(&mut self, ui: &Ui) {
        let (escape, delete) = ui.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
            )
        });
        if escape {
            self.tool = Tool::Select;
            self.drag = Drag::None;
            self.selection = None;
        }
        if delete && ui.memory(|m| m.focused().is_none()) {
            self.delete_selection();
        }
    }

    fn handle_pointer(&mut self, ui: &Ui, response: &egui::Response, hovered: Option<Hit>) {
        if response.drag_started_by(PointerButton::Primary) {
            let start = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| self.to_canvas(p));
            self.drag = match start.and_then(|p| Some((p, self.hit(p)?))) {
                Some((_, Hit::Pin(from))) if self.tool == Tool::Select => Drag::Wiring { from },
                Some((p, Hit::Body(id))) => {
                    let pos = self.circuit.component(id).map_or(p, |c| c.pos);
                    self.selection = Some(Selection::Component(id));
                    Drag::Moving { id, grab: p - pos }
                }
                _ => Drag::Panning,
            };
        }

        if response.dragged_by(PointerButton::Primary) {
            match self.drag {
                Drag::Moving { id, grab } => {
                    if let Some(p) = response.interact_pointer_pos() {
                        let pos = layout::snap(self.to_canvas(p) - grab);
                        self.circuit.move_to(id, pos);
                    }
                }
                Drag::Panning => self.pan += response.drag_delta(),
                Drag::Wiring { .. } | Drag::None => {}
            }
        }

        if response.drag_stopped() {
            if let Drag::Wiring { from } = self.drag {
                let end = response.interact_pointer_pos().map(|p| self.to_canvas(p));
                if let Some(to) = end.and_then(|p| self.hit_pin(p)) {
                    // Mismatched pins (two inputs, two outputs) just don't connect.
                    if let Ok(wire) = self.circuit.connect(from, to) {
                        self.selection = Some(Selection::Wire(wire.to));
                    }
                }
            }
            self.drag = Drag::None;
        }

        if response.clicked() {
            let Some(p) = response.interact_pointer_pos().map(|p| self.to_canvas(p)) else {
                return;
            };
            match self.tool {
                Tool::Place(kind) => {
                    let id = self
                        .circuit
                        .add(kind, layout::placement_for_center(kind, p));
                    self.selection = Some(Selection::Component(id));
                    if !ui.input(|i| i.modifiers.shift) {
                        self.tool = Tool::Select;
                    }
                }
                Tool::Select => {
                    self.selection = match hovered {
                        Some(Hit::Body(id)) => {
                            self.circuit.toggle_switch(id);
                            Some(Selection::Component(id))
                        }
                        Some(Hit::Pin(pin)) => Some(Selection::Component(pin.component())),
                        Some(Hit::Wire(to)) => Some(Selection::Wire(to)),
                        None => None,
                    };
                }
            }
        }

        if response.secondary_clicked()
            && let Some(p) = response.interact_pointer_pos().map(|p| self.to_canvas(p))
        {
            self.context = Some((self.hit(p), p));
        }
    }

    fn context_menu(&mut self, ui: &mut Ui) {
        let Some((hit, at)) = self.context else {
            ui.close();
            return;
        };
        match hit {
            Some(hit) => {
                let what = match hit {
                    Hit::Wire(_) => "Delete wire",
                    Hit::Body(_) | Hit::Pin(_) => "Delete part",
                };
                if ui.button(what).clicked() {
                    self.delete(hit);
                    self.context = None;
                }
            }
            None => {
                ui.label("Place here");
                for kind in ComponentKind::ALL {
                    if ui.button(kind.name()).clicked() {
                        let id = self
                            .circuit
                            .add(kind, layout::placement_for_center(kind, at));
                        self.selection = Some(Selection::Component(id));
                        self.context = None;
                    }
                }
            }
        }
    }

    fn set_cursor(&self, ui: &Ui, hovered: Option<Hit>) {
        let icon = match (self.drag, self.tool, hovered) {
            (Drag::Moving { .. } | Drag::Panning, _, _) => CursorIcon::Grabbing,
            (Drag::Wiring { .. }, _, _) | (_, Tool::Select, Some(Hit::Pin(_))) => {
                CursorIcon::Crosshair
            }
            (_, Tool::Place(_), _) => CursorIcon::Copy,
            (_, _, Some(Hit::Body(id)))
                if self
                    .circuit
                    .component(id)
                    .is_some_and(|c| c.kind == ComponentKind::Switch) =>
            {
                CursorIcon::PointingHand
            }
            (_, _, Some(Hit::Body(_))) => CursorIcon::Grab,
            (_, _, Some(Hit::Wire(_))) => CursorIcon::PointingHand,
            _ => return,
        };
        ui.ctx().set_cursor_icon(icon);
    }

    fn paint(&self, painter: &Painter, pointer: Option<Pos2>, highlighted_pin: Option<Pin>) {
        let origin = self.origin();
        let rect = self.canvas_rect;
        painter.rect_filled(rect, 0.0, Color32::from_gray(24));

        let step = GRID * 2.0;
        let first = |min: f32, offset: f32| min + (offset - min).rem_euclid(step);
        let mut y = first(rect.top(), origin.y);
        while y < rect.bottom() {
            let mut x = first(rect.left(), origin.x);
            while x < rect.right() {
                painter.circle_filled(Pos2::new(x, y), 1.0, Color32::from_gray(55));
                x += step;
            }
            y += step;
        }

        for w in self.circuit.wires() {
            let (from, to) = self.wire_ends(w.from.component, w.to);
            let curve = layout::wire_curve(from + origin, to + origin);
            let selected = self.selection == Some(Selection::Wire(w.to));
            draw::wire(painter, curve, self.circuit.output_value(w.from), selected);
        }

        if let (Drag::Wiring { from }, Some(p)) = (self.drag, pointer)
            && let Some(at) = self.pin_pos(from)
        {
            let (a, b) = match from {
                Pin::Output(_) => (at, p),
                Pin::Input(_) => (p, at),
            };
            let curve = layout::wire_curve(a + origin, b + origin);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                curve,
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.0, draw::SELECTED),
            ));
        }

        for c in self.circuit.components() {
            let inputs: Vec<(Pos2, bool)> = (0..c.kind.input_count())
                .map(|index| {
                    let pin = InputPin {
                        component: c.id,
                        index,
                    };
                    (
                        layout::input_pin_pos(c, index) + origin,
                        self.circuit.input_value(pin),
                    )
                })
                .collect();
            let output = (c.kind.output_count() > 0).then(|| layout::output_pin_pos(c, 0) + origin);
            draw::body(
                painter,
                &draw::Body {
                    kind: c.kind,
                    rect: layout::body_rect(c).translate(origin),
                    label: &c.label,
                    value: c.value(),
                    input_pins: &inputs,
                    output_pin: output,
                    selected: self.selection == Some(Selection::Component(c.id)),
                },
            );
            for (pin, at) in layout::pins(c) {
                let high = match pin {
                    Pin::Input(p) => self.circuit.input_value(p),
                    Pin::Output(_) => c.value(),
                };
                draw::pin(painter, at + origin, high, highlighted_pin == Some(pin));
            }
        }

        if let (Tool::Place(kind), Some(p)) = (self.tool, pointer) {
            let ghost = Rect::from_min_size(
                layout::placement_for_center(kind, p) + origin,
                layout::body_size(kind),
            );
            painter.rect_stroke(
                ghost,
                4.0,
                Stroke::new(1.0, draw::SELECTED.gamma_multiply(0.7)),
                egui::StrokeKind::Inside,
            );
        }
    }
}
