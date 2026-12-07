//! Gates with three or four inputs, driven through the real UI.

mod common;

use common::*;
use egui::pos2;
use egui_kittest::kittest::Queryable;
use logic_sim::circuit::ComponentKind;
use logic_sim::layout;

fn right_click(h: &mut H, at: egui::Pos2) {
    h.hover_at(at);
    h.run();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        });
        h.run();
    }
}

#[test]
fn a_gate_gets_more_inputs_from_its_context_menu_and_they_can_be_wired() {
    let mut h = harness();
    let gate = place(&mut h, ComponentKind::And, pos2(300.0, 200.0));
    assert_eq!(h.state().circuit.component(gate).unwrap().input_count(), 2);

    let at = body_center(&h, gate);
    right_click(&mut h, at);
    h.get_by_label("3 inputs").click();
    h.run();
    let part = h.state().circuit.component(gate).unwrap();
    assert_eq!(part.input_count(), 3);
    assert_eq!(layout::body_rect(part).height(), 60.0, "20 per input");

    let switches: Vec<_> = (0..3)
        .map(|i| {
            place(
                &mut h,
                ComponentKind::Switch,
                pos2(100.0, 100.0 + 100.0 * i as f32),
            )
        })
        .collect();
    let lamp = place(&mut h, ComponentKind::Lamp, pos2(500.0, 200.0));
    for (i, &s) in switches.iter().enumerate() {
        let (from, to) = (output_pin(&h, s), input_pin(&h, gate, i));
        drag(&mut h, from, to);
    }
    let (from, to) = (output_pin(&h, gate), input_pin(&h, lamp, 0));
    drag(&mut h, from, to);
    assert_eq!(h.state().circuit.wires().len(), 4);

    for (flipped, want) in [(0, false), (1, false), (2, true)] {
        let at = body_center(&h, switches[flipped]);
        click_at(&mut h, at);
        assert_eq!(lit(&h, lamp), want, "after flipping switch {flipped}");
    }
}

#[test]
fn going_back_to_fewer_inputs_drops_wires_and_can_be_undone() {
    let mut h = harness();
    let gate = place(&mut h, ComponentKind::Or, pos2(300.0, 200.0));
    h.state_mut().circuit.set_input_count(gate, 4);
    let s = place(&mut h, ComponentKind::Switch, pos2(100.0, 200.0));
    let (from, to) = (output_pin(&h, s), input_pin(&h, gate, 3));
    drag(&mut h, from, to);
    assert_eq!(h.state().circuit.wires().len(), 1);

    let at = body_center(&h, gate);
    right_click(&mut h, at);
    h.get_by_label("2 inputs").click();
    h.run();
    assert_eq!(h.state().circuit.component(gate).unwrap().input_count(), 2);
    assert!(h.state().circuit.wires().is_empty());

    h.state_mut().undo();
    h.run();
    assert_eq!(h.state().circuit.component(gate).unwrap().input_count(), 4);
    assert_eq!(h.state().circuit.wires().len(), 1);
}

#[test]
fn gates_without_a_choice_have_no_inputs_menu() {
    let mut h = harness();
    let not = place(&mut h, ComponentKind::Not, pos2(300.0, 200.0));
    let at = body_center(&h, not);
    right_click(&mut h, at);
    assert!(h.query_by_label("3 inputs").is_none());
    assert!(h.query_by_label("Delete part").is_some());
}
