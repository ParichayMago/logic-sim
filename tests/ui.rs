//! Drives the real UI with pointer and keyboard events.

use egui::{Key, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use logic_sim::LogicSimApp;
use logic_sim::app::{Selection, Tool};
use logic_sim::circuit::{ComponentId, ComponentKind, InputPin, OutputPin};
use logic_sim::layout;

fn harness() -> Harness<'static, LogicSimApp> {
    let mut h = Harness::builder().with_size([900.0, 600.0]).build_ui_state(
        |ui, app: &mut LogicSimApp| app.show(ui),
        LogicSimApp::default(),
    );
    h.run();
    h
}

fn click_at(h: &mut Harness<'_, LogicSimApp>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

fn drag(h: &mut Harness<'_, LogicSimApp>, from: Pos2, to: Pos2) {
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
fn place(h: &mut Harness<'_, LogicSimApp>, kind: ComponentKind, at: Pos2) -> ComponentId {
    h.get_by_label(kind.name()).click();
    h.run();
    assert_eq!(h.state().tool, Tool::Place(kind));
    let screen = h.state().to_screen(at);
    click_at(h, screen);
    assert_eq!(h.state().tool, Tool::Select, "placing returns to Select");
    h.state().circuit.components().last().unwrap().id
}

fn output_pin(h: &Harness<'_, LogicSimApp>, id: ComponentId) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::output_pin_pos(c, 0))
}

fn input_pin(h: &Harness<'_, LogicSimApp>, id: ComponentId, index: usize) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::input_pin_pos(c, index))
}

fn body_center(h: &Harness<'_, LogicSimApp>, id: ComponentId) -> Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::body_rect(c).center())
}

fn lit(h: &Harness<'_, LogicSimApp>, id: ComponentId) -> bool {
    h.state().circuit.component(id).unwrap().value()
}

struct XorLab {
    a: ComponentId,
    b: ComponentId,
    gate: ComponentId,
    lamp: ComponentId,
}

/// Builds A, B -> XOR -> Y1 entirely through the UI.
fn build_xor_lab(h: &mut Harness<'_, LogicSimApp>) -> XorLab {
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

#[test]
fn build_a_circuit_and_flip_switches() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    assert!(!lit(&h, lab.lamp));

    let mut seen = Vec::new();
    for switch in [lab.a, lab.b, lab.a] {
        let at = body_center(&h, switch);
        click_at(&mut h, at);
        seen.push(lit(&h, lab.lamp));
    }
    // A=1,B=0 -> 1; A=1,B=1 -> 0; A=0,B=1 -> 1
    assert_eq!(seen, [true, false, true]);
    let labels: Vec<_> = h
        .state()
        .circuit
        .components()
        .iter()
        .map(|c| c.label.clone())
        .collect();
    assert_eq!(labels, ["A", "B", "", "Y1"]);
    let _ = lab.gate;
}

#[test]
fn dragging_a_part_moves_it_on_the_grid_without_toggling() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let before = h.state().circuit.component(lab.a).unwrap().pos;

    let from = body_center(&h, lab.a);
    drag(&mut h, from, from + egui::vec2(33.0, 47.0));

    let a = h.state().circuit.component(lab.a).unwrap();
    assert_eq!(a.pos, before + egui::vec2(30.0, 50.0));
    assert!(!a.switch_on, "a drag is not a click");
    assert_eq!(h.state().circuit.wires().len(), 3, "wires follow the part");
}

#[test]
fn rewiring_an_input_replaces_its_wire() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let (from, to) = (output_pin(&h, lab.b), input_pin(&h, lab.gate, 0));
    drag(&mut h, from, to);
    let circuit = &h.state().circuit;
    assert_eq!(circuit.wires().len(), 3);
    let into = circuit
        .wire_into(InputPin {
            component: lab.gate,
            index: 0,
        })
        .unwrap();
    assert_eq!(
        into.from,
        OutputPin {
            component: lab.b,
            index: 0
        }
    );
}

#[test]
fn dropping_on_a_pin_of_the_same_kind_does_nothing() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let (from, to) = (output_pin(&h, lab.a), output_pin(&h, lab.b));
    drag(&mut h, from, to);
    let (from, to) = (input_pin(&h, lab.gate, 0), input_pin(&h, lab.lamp, 0));
    drag(&mut h, from, to);
    assert_eq!(h.state().circuit.wires().len(), 3);
}

#[test]
fn delete_key_removes_the_selected_part_and_its_wires() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let at = body_center(&h, lab.gate);
    click_at(&mut h, at);
    assert_eq!(h.state().selection, Some(Selection::Component(lab.gate)));

    h.key_press(Key::Delete);
    h.run();
    let circuit = &h.state().circuit;
    assert!(circuit.component(lab.gate).is_none());
    assert!(circuit.wires().is_empty());
    assert_eq!(h.state().selection, None);
}

#[test]
fn clicking_a_wire_selects_it_for_deletion() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let (from, to) = (output_pin(&h, lab.gate), input_pin(&h, lab.lamp, 0));
    click_at(&mut h, from + (to - from) / 2.0);
    let wire = InputPin {
        component: lab.lamp,
        index: 0,
    };
    assert_eq!(h.state().selection, Some(Selection::Wire(wire)));

    h.get_by_label("Delete").click();
    h.run();
    assert!(h.state().circuit.wire_into(wire).is_none());
    assert_eq!(h.state().circuit.wires().len(), 2);
}

#[test]
fn right_click_deletes_a_part() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let at = body_center(&h, lab.lamp);
    h.hover_at(at);
    h.run();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: Default::default(),
    });
    h.run();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: Default::default(),
    });
    h.run();
    h.get_by_label("Delete part").click();
    h.run();
    assert!(h.state().circuit.component(lab.lamp).is_none());
    assert_eq!(h.state().circuit.wires().len(), 2);
}

#[test]
fn dragging_empty_space_pans_the_view() {
    let mut h = harness();
    let a = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let before = body_center(&h, a);
    let empty = h.state().to_screen(pos2(400.0, 400.0));
    drag(&mut h, empty, empty + egui::vec2(60.0, -20.0));
    assert_eq!(body_center(&h, a), before + egui::vec2(60.0, -20.0));
    assert_eq!(
        h.state().circuit.component(a).unwrap().pos,
        pos2(80.0, 80.0),
        "parts stay put"
    );
}
