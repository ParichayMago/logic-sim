//! Undo and redo through the keyboard and the Edit menu.

mod common;

use common::*;
use egui::accesskit::Role;
use egui::{Key, Modifiers, pos2, vec2};
use egui_kittest::kittest::{By, Queryable};
use logic_sim::LogicSimApp;
use logic_sim::app::Selection;
use logic_sim::circuit::{Circuit, ComponentKind};

fn undo(h: &mut H) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
}

fn redo(h: &mut H) {
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
}

/// Everything about the circuit that matters to the user, ids included.
fn snapshot(c: &Circuit) -> String {
    let parts: Vec<_> = c
        .components()
        .iter()
        .map(|c| {
            format!(
                "{:?} {:?} {} {} {}",
                c.id,
                c.pos,
                c.label,
                c.switch_on,
                c.value()
            )
        })
        .collect();
    format!("{parts:?} {:?}", c.wires())
}

#[test]
fn undo_brings_back_a_deleted_gate_with_its_wires() {
    let mut h = harness();
    let latch = build_nor_latch(&mut h);
    // Reset, so the latch holds Q = 0.
    for _ in 0..2 {
        let at = body_center(&h, latch.r);
        click_at(&mut h, at);
    }
    let before = snapshot(&h.state().circuit);
    let lower_nor = h.state().circuit.components()[3].id;

    let at = body_center(&h, lower_nor);
    click_at(&mut h, at);
    h.key_press(Key::Delete);
    h.run();
    assert!(h.state().circuit.component(lower_nor).is_none());
    assert_eq!(h.state().circuit.wires().len(), 2);

    undo(&mut h);
    assert_eq!(
        snapshot(&h.state().circuit),
        before,
        "same parts, wires and latch state"
    );
    assert!(!lit(&h, latch.q) && lit(&h, latch.qn));

    redo(&mut h);
    assert!(h.state().circuit.component(lower_nor).is_none());
    undo(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run();
    assert!(
        h.state().circuit.component(lower_nor).is_none(),
        "Ctrl+Y redoes too"
    );
}

#[test]
fn every_kind_of_edit_undoes_in_order() {
    let mut h = harness();
    let mut states = vec![snapshot(&h.state().circuit)];
    let mut keep = |h: &H| states.push(snapshot(&h.state().circuit));

    let a = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    keep(&h);
    let y = place(&mut h, ComponentKind::Lamp, pos2(300.0, 100.0));
    keep(&h);
    let (from, to) = (output_pin(&h, a), input_pin(&h, y, 0));
    drag(&mut h, from, to);
    keep(&h);
    // A drag is one step however many frames it takes.
    let from = body_center(&h, y);
    drag(&mut h, from, from + vec2(60.0, 40.0));
    keep(&h);
    let at = body_center(&h, a);
    click_at(&mut h, at);
    keep(&h);
    let at = label_center(&h, y);
    double_click_at(&mut h, at);
    h.get(By::new().role(Role::TextInput).label("Name"))
        .type_text("Q");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    keep(&h);
    // Select the switch by its name, which doesn't flip it.
    let at = label_center(&h, a);
    click_at(&mut h, at);
    h.key_press(Key::Delete);
    h.run();
    keep(&h);

    let mut states = states.into_iter().rev();
    assert_eq!(snapshot(&h.state().circuit), states.next().unwrap());
    for (step, want) in states.enumerate() {
        undo(&mut h);
        assert_eq!(snapshot(&h.state().circuit), want, "undo {}", step + 1);
    }
    assert!(!h.state().can_undo());
}

#[test]
fn switch_flips_in_a_row_undo_together() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    for switch in [lab.a, lab.b, lab.a] {
        let at = body_center(&h, switch);
        click_at(&mut h, at);
    }
    assert!(h.state().circuit.component(lab.b).unwrap().switch_on);
    undo(&mut h);
    let switches_on = h
        .state()
        .circuit
        .components()
        .iter()
        .filter(|c| c.switch_on)
        .count();
    assert_eq!(switches_on, 0);
    assert_eq!(
        h.state().circuit.wires().len(),
        3,
        "the wiring is still there"
    );
}

#[test]
fn undoing_back_to_the_saved_state_is_clean_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness_for(LogicSimApp::open_file(dir.path().join("lab.json")));
    place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    assert!(!h.state().has_unsaved_changes());

    place(&mut h, ComponentKind::Lamp, pos2(300.0, 100.0));
    assert!(h.state().has_unsaved_changes());
    undo(&mut h);
    assert!(!h.state().has_unsaved_changes());
    redo(&mut h);
    assert!(h.state().has_unsaved_changes());

    // A different edit made after undoing is a change, not the saved state.
    undo(&mut h);
    place(&mut h, ComponentKind::Not, pos2(300.0, 200.0));
    assert!(h.state().has_unsaved_changes());
    assert!(!h.state().can_redo(), "a new edit drops the redo history");
}

#[test]
fn edit_menu_items() {
    let mut h = harness();
    let id = place(&mut h, ComponentKind::Lamp, pos2(100.0, 100.0));
    let at = body_center(&h, id);
    click_at(&mut h, at);
    assert_eq!(h.state().selection, Some(Selection::Component(id)));

    h.get_by_label("Edit").click();
    h.run();
    h.get_by_label_contains("Undo").click();
    h.run();
    assert!(h.state().circuit.components().is_empty());
    assert_eq!(
        h.state().selection,
        None,
        "selection of a part that's gone is dropped"
    );

    h.get_by_label("Edit").click();
    h.run();
    h.get_by_label_contains("Redo").click();
    h.run();
    assert_eq!(h.state().circuit.components().len(), 1);
}

#[test]
fn ctrl_z_in_the_name_box_edits_the_text_not_the_circuit() {
    let mut h = harness();
    let y = place(&mut h, ComponentKind::Lamp, pos2(200.0, 100.0));
    let at = label_center(&h, y);
    double_click_at(&mut h, at);
    h.get(By::new().role(Role::TextInput).label("Name"))
        .type_text("Q");
    h.run();
    undo(&mut h);
    assert_eq!(h.state().circuit.components().len(), 1);
    assert_eq!(h.state().renaming(), Some(y));
}

#[test]
fn new_and_open_start_a_fresh_history() {
    let mut h = harness();
    place(&mut h, ComponentKind::Lamp, pos2(100.0, 100.0));
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains("New").click();
    h.run();
    h.get_by_label("Don't save").click();
    h.run();
    assert!(!h.state().can_undo());
    undo(&mut h);
    assert!(h.state().circuit.components().is_empty());

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.json");
    let mut other = harness();
    place(&mut other, ComponentKind::Switch, pos2(100.0, 100.0));
    assert!(other.state_mut().save_as(path.clone()));
    let mut h = harness_for(LogicSimApp::open_file(&path));
    assert!(!h.state().can_undo());
    undo(&mut h);
    assert_eq!(h.state().circuit.components().len(), 1);
}
