//! Helpers shared by the UI tests.
#![allow(dead_code)]

use egui::{Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use logic_sim::LogicSimApp;
use logic_sim::app::Tool;
use logic_sim::circuit::{ComponentId, ComponentKind};
use logic_sim::layout;

pub type H = Harness<'static, LogicSimApp>;

/// A realistic frame time, so two clicks a couple of frames apart count as a
/// double-click.
const STEP_DT: f32 = 1.0 / 60.0;

pub fn harness() -> H {
    harness_for(LogicSimApp::default())
}

pub fn harness_for(app: LogicSimApp) -> H {
    let mut h = Harness::builder()
        .with_size([900.0, 600.0])
        .with_step_dt(STEP_DT)
        .build_ui_state(|ui, app: &mut LogicSimApp| app.show(ui), app);
    h.run();
    h
}

/// The file dialog comes from egui-file-dialog, whose text fields have no
/// accessible names, so harnesses that open it skip that check.
pub fn harness_with_file_dialog(app: LogicSimApp) -> H {
    let mut h = Harness::builder()
        .with_size([900.0, 600.0])
        .with_step_dt(STEP_DT)
        .with_accessibility_check(false)
        .build_ui_state(|ui, app: &mut LogicSimApp| app.show(ui), app);
    h.run();
    h
}

pub fn click_at(h: &mut H, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

pub fn drag(h: &mut H, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    for i in 1..=4 {
        h.hover_at(from + (to - from) * (i as f32 / 4.0));
        h.run();
    }
    h.drop_at(to);
    h.run();
}

/// Places a part from the toolbar with its body centred on canvas point `at`.
pub fn place(h: &mut H, kind: ComponentKind, at: Pos2) -> ComponentId {
    h.get_by_label(kind.name()).click();
    h.run();
    assert_eq!(h.state().tool, Tool::Place(kind));
    let screen = h.state().to_screen(at);
    click_at(h, screen);
    assert_eq!(h.state().tool, Tool::Select, "placing returns to Select");
    h.state().circuit.components().last().unwrap().id
}

pub fn output_pin(h: &H, id: ComponentId) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::output_pin_pos(c, 0))
}

pub fn input_pin(h: &H, id: ComponentId, index: usize) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::input_pin_pos(c, index))
}

pub fn body_center(h: &H, id: ComponentId) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::body_rect(c).center())
}

pub fn lit(h: &H, id: ComponentId) -> bool {
    h.state().circuit.component(id).unwrap().value()
}

pub struct XorLab {
    pub a: ComponentId,
    pub b: ComponentId,
    pub gate: ComponentId,
    pub lamp: ComponentId,
}

/// Builds A, B -> XOR -> Y1 entirely through the UI.
pub fn build_xor_lab(h: &mut H) -> XorLab {
    let a = place(h, ComponentKind::Switch, pos2(100.0, 100.0));
    let b = place(h, ComponentKind::Switch, pos2(100.0, 220.0));
    let gate = place(h, ComponentKind::Xor, pos2(280.0, 160.0));
    let lamp = place(h, ComponentKind::Lamp, pos2(440.0, 160.0));

    drag(h, output_pin(h, a), input_pin(h, gate, 0));
    // Wires can be drawn starting from either end.
    drag(h, input_pin(h, gate, 1), output_pin(h, b));
    drag(h, output_pin(h, gate), input_pin(h, lamp, 0));
    assert_eq!(h.state().circuit.wires().len(), 3);
    XorLab { a, b, gate, lamp }
}

pub fn label_center(h: &H, id: ComponentId) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::label_rect(c).unwrap().center())
}

pub fn label(h: &H, id: ComponentId) -> String {
    h.state().circuit.component(id).unwrap().label.clone()
}

pub fn double_click_at(h: &mut H, p: Pos2) {
    h.hover_at(p);
    h.run();
    for _ in 0..2 {
        h.drag_at(p);
        h.step();
        h.event(egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
        h.step();
    }
    h.run();
}

/// Switches S and R, and lamps showing Q and Q'.
pub struct NorLatch {
    pub s: ComponentId,
    pub r: ComponentId,
    pub q: ComponentId,
    pub qn: ComponentId,
}

/// Builds an SR latch from two NOR gates through the UI.
pub fn build_nor_latch(h: &mut H) -> NorLatch {
    let s = place(h, ComponentKind::Switch, pos2(100.0, 100.0));
    let r = place(h, ComponentKind::Switch, pos2(100.0, 280.0));
    let nor_q = place(h, ComponentKind::Nor, pos2(300.0, 120.0));
    let nor_qn = place(h, ComponentKind::Nor, pos2(300.0, 260.0));
    let q = place(h, ComponentKind::Lamp, pos2(480.0, 120.0));
    let qn = place(h, ComponentKind::Lamp, pos2(480.0, 260.0));

    // Q = NOR(R, Q'), Q' = NOR(S, Q), with the outputs fed back crosswise.
    let wires = [
        (output_pin(h, r), input_pin(h, nor_q, 0)),
        (output_pin(h, nor_qn), input_pin(h, nor_q, 1)),
        (output_pin(h, s), input_pin(h, nor_qn, 0)),
        (output_pin(h, nor_q), input_pin(h, nor_qn, 1)),
        (output_pin(h, nor_q), input_pin(h, q, 0)),
        (output_pin(h, nor_qn), input_pin(h, qn, 0)),
    ];
    for (from, to) in wires {
        drag(h, from, to);
    }
    NorLatch { s, r, q, qn }
}
