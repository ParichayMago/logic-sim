//! Drives the real UI with pointer and keyboard events.

mod common;

use common::*;
use egui::accesskit::Role;
use egui::{Key, pos2};
use egui_kittest::kittest::{By, Queryable};
use logic_sim::app::Selection;
use logic_sim::circuit::{ComponentKind, InputPin, OutputPin};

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

#[test]
fn sr_latch_from_two_nor_gates() {
    let mut h = harness();
    let NorLatch { s, r, q, qn } = build_nor_latch(&mut h);
    assert_eq!(h.state().circuit.wires().len(), 6);

    let flip = |h: &mut H, switch| {
        let at = body_center(h, switch);
        click_at(h, at);
        (lit(h, q), lit(h, qn))
    };
    assert_eq!(flip(&mut h, s), (true, false), "S on: set");
    assert_eq!(flip(&mut h, s), (true, false), "S off: Q holds");
    assert_eq!(flip(&mut h, r), (false, true), "R on: reset");
    assert_eq!(flip(&mut h, r), (false, true), "R off: Q holds");
    assert!(h.state().circuit.is_stable());
}

fn name_box(h: &H) -> egui_kittest::Node<'_> {
    h.get(By::new().role(Role::TextInput).label("Name"))
}

#[test]
fn double_click_a_name_to_rename_it() {
    let mut h = harness();
    let s = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let saved = h.state().circuit.revision();
    let at = label_center(&h, s);
    double_click_at(&mut h, at);
    assert_eq!(h.state().renaming(), Some(s));
    assert_eq!(name_box(&h).value().as_deref(), Some("A"));

    // The old name starts selected, so typing replaces it.
    name_box(&h).type_text("S");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().renaming(), None);
    assert_eq!(label(&h, s), "S");
    assert!(h.state().circuit.revision() > saved);
    assert!(
        !h.state().circuit.component(s).unwrap().switch_on,
        "clicking a name doesn't flip the switch"
    );
}

#[test]
fn escape_or_a_blank_name_keeps_the_old_name() {
    let mut h = harness();
    let y = place(&mut h, ComponentKind::Lamp, pos2(200.0, 100.0));
    let at = label_center(&h, y);

    double_click_at(&mut h, at);
    name_box(&h).type_text("Q");
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().renaming(), None);
    assert_eq!(label(&h, y), "Y1");
    assert_eq!(
        h.state().selection,
        Some(Selection::Component(y)),
        "Esc only closed the box"
    );

    double_click_at(&mut h, at);
    name_box(&h).set_text_value_accesskit("   ");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(label(&h, y), "Y1");
}

#[test]
fn clicking_away_keeps_the_new_name() {
    let mut h = harness();
    let y = place(&mut h, ComponentKind::Lamp, pos2(200.0, 100.0));
    let at = label_center(&h, y);
    double_click_at(&mut h, at);
    name_box(&h).type_text("Q'");
    h.run();
    let empty = h.state().to_screen(pos2(400.0, 400.0));
    click_at(&mut h, empty);
    assert_eq!(h.state().renaming(), None);
    assert_eq!(label(&h, y), "Q'");
}

#[test]
fn rename_from_the_context_menu_and_with_f2() {
    let mut h = harness();
    let r = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let q = place(&mut h, ComponentKind::Lamp, pos2(300.0, 100.0));
    let gate = place(&mut h, ComponentKind::Nor, pos2(200.0, 250.0));

    let at = body_center(&h, r);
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
    h.get_by_label("Rename\u{2026}").click();
    h.run();
    name_box(&h).type_text("R");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(label(&h, r), "R");

    let at = body_center(&h, q);
    click_at(&mut h, at);
    h.key_press(Key::F2);
    h.run();
    name_box(&h).type_text("Q");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(label(&h, q), "Q");

    // Gates have no name to edit.
    let at = body_center(&h, gate);
    click_at(&mut h, at);
    h.key_press(Key::F2);
    h.run();
    assert_eq!(h.state().renaming(), None);
}

#[test]
fn dragging_a_name_moves_its_part() {
    let mut h = harness();
    let s = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let before = h.state().circuit.component(s).unwrap().pos;
    let from = label_center(&h, s);
    drag(&mut h, from, from + egui::vec2(40.0, 20.0));
    assert_eq!(
        h.state().circuit.component(s).unwrap().pos,
        before + egui::vec2(40.0, 20.0)
    );
    assert_eq!(h.state().renaming(), None);
}

#[test]
fn double_click_right_after_another_click_still_renames() {
    let mut h = harness();
    let y = place(&mut h, ComponentKind::Lamp, pos2(200.0, 100.0));
    let at = label_center(&h, y);
    // egui reports this as a triple-click.
    h.drag_at(at);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    });
    h.step();
    double_click_at(&mut h, at);
    assert_eq!(h.state().renaming(), Some(y));
}

const TAKEN_A: &str = "Another part is already called \u{201c}A\u{201d}.";

#[test]
fn a_name_already_in_use_is_refused() {
    let mut h = harness();
    let a = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let b = place(&mut h, ComponentKind::Switch, pos2(100.0, 220.0));
    let at = label_center(&h, b);
    double_click_at(&mut h, at);
    assert!(
        h.query_by_label(TAKEN_A).is_none(),
        "no warning for the current name"
    );

    name_box(&h).type_text("A");
    h.run();
    h.get_by_label(TAKEN_A);
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().renaming(), Some(b), "the box stays open");
    assert!(name_box(&h).is_focused());
    assert_eq!(label(&h, b), "B");

    // Clicking away doesn't sneak it through either.
    let empty = h.state().to_screen(pos2(400.0, 400.0));
    click_at(&mut h, empty);
    assert_eq!(h.state().renaming(), Some(b));
    assert_eq!(label(&h, b), "B");

    name_box(&h).set_text_value_accesskit("R");
    h.run();
    assert!(h.query_by_label(TAKEN_A).is_none());
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(h.state().renaming(), None);
    assert_eq!(
        (label(&h, a), label(&h, b)),
        ("A".to_owned(), "R".to_owned())
    );
}

#[test]
fn escape_gets_out_of_a_refused_name() {
    let mut h = harness();
    place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let y = place(&mut h, ComponentKind::Lamp, pos2(300.0, 100.0));
    let at = label_center(&h, y);
    double_click_at(&mut h, at);
    name_box(&h).type_text("A");
    h.run();
    h.get_by_label(TAKEN_A);
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().renaming(), None);
    assert!(h.query_by_label(TAKEN_A).is_none());
    assert_eq!(label(&h, y), "Y1");
}
