//! Saving and opening circuits through the File menu, the file dialog and the
//! command line.

mod common;

use std::path::Path;

use common::*;
use egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId, accesskit::Role};
use egui_kittest::kittest::{By, Queryable};
use logic_sim::LogicSimApp;
use logic_sim::circuit::ComponentKind;

fn menu(h: &mut H, item: &str) {
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains(item).click();
    h.run();
}

fn commands_after_step(h: &mut H) -> Vec<ViewportCommand> {
    h.step();
    h.output()
        .viewport_output
        .get(&ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
}

fn request_close(h: &mut H) -> Vec<ViewportCommand> {
    h.input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .events
        .push(ViewportEvent::Close);
    commands_after_step(h)
}

fn summary(app: &LogicSimApp) -> Vec<(ComponentKind, String, bool, bool)> {
    app.circuit
        .components()
        .iter()
        .map(|c| (c.kind, c.label.clone(), c.switch_on, c.value()))
        .collect()
}

#[test]
fn save_as_through_the_dialog_then_start_with_that_file() {
    let dir = tempfile::tempdir().unwrap();
    // Starting on a file that doesn't exist yet points the dialog at `dir`.
    let mut h = harness_with_file_dialog(LogicSimApp::open_file(dir.path().join("lab.json")));
    assert_eq!(h.state().title(), "lab.json \u{2014} Logic Sim");
    let lab = build_xor_lab(&mut h);
    let at = body_center(&h, lab.a);
    click_at(&mut h, at);
    assert!(lit(&h, lab.lamp));
    assert_eq!(h.state().title(), "*lab.json \u{2014} Logic Sim");

    menu(&mut h, "Save As");
    h.get(By::new().role(Role::TextInput).value("lab.json"))
        .set_text_value_accesskit("half-adder");
    h.run();
    h.get(By::new().role(Role::Button).label_contains("Save"))
        .click();
    h.run();

    let saved = dir.path().join("half-adder.json");
    assert_eq!(h.state().path(), Some(saved.as_path()));
    assert!(!h.state().has_unsaved_changes());
    assert_eq!(h.state().title(), "half-adder.json \u{2014} Logic Sim");
    assert!(!dir.path().join("lab.json").exists());

    let reopened = LogicSimApp::open_file(&saved);
    assert_eq!(reopened.error(), None);
    assert_eq!(summary(&reopened), summary(h.state()));
    assert_eq!(reopened.circuit.wires().len(), 3);
    assert!(!reopened.has_unsaved_changes());
}

#[test]
fn open_through_the_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = harness();
    build_xor_lab(&mut source);
    let mut app = source.into_state();
    assert!(app.save_as(dir.path().join("xor.json")));

    let mut h = harness_with_file_dialog(LogicSimApp::open_file(dir.path().join("new.json")));
    menu(&mut h, "Open");
    h.get_by_label_contains("xor.json").click();
    h.run();
    h.get(By::new().role(Role::Button).label_contains("Open"))
        .click();
    h.run();

    assert_eq!(
        h.state().path(),
        Some(dir.path().join("xor.json").as_path())
    );
    assert_eq!(summary(h.state()), summary(&app));
    assert!(!h.state().has_unsaved_changes());
}

#[test]
fn ctrl_s_saves_to_the_current_file_without_asking() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lab.json");
    let mut h = harness_for(LogicSimApp::open_file(&path));
    place(&mut h, ComponentKind::Switch, egui::pos2(100.0, 100.0));
    assert!(h.state().has_unsaved_changes());

    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    assert!(path.exists());
    assert!(!h.state().has_unsaved_changes());
    assert_eq!(LogicSimApp::open_file(&path).circuit.components().len(), 1);
}

#[test]
fn new_asks_before_throwing_away_changes() {
    let mut h = harness();
    place(&mut h, ComponentKind::Lamp, egui::pos2(100.0, 100.0));

    menu(&mut h, "New");
    h.get_by_label("Save changes?");
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.query_by_label("Save changes?").is_none());
    assert_eq!(h.state().circuit.components().len(), 1);

    menu(&mut h, "New");
    h.get_by_label("Don't save").click();
    h.run();
    assert!(h.state().circuit.components().is_empty());
    assert!(!h.state().has_unsaved_changes());
    assert_eq!(h.state().title(), "Untitled \u{2014} Logic Sim");

    // A clean canvas doesn't ask.
    menu(&mut h, "New");
    assert!(h.query_by_label("Save changes?").is_none());
}

#[test]
fn save_in_the_prompt_saves_then_carries_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lab.json");
    let mut h = harness_for(LogicSimApp::open_file(&path));
    place(&mut h, ComponentKind::Lamp, egui::pos2(100.0, 100.0));

    menu(&mut h, "New");
    h.get(By::new().role(Role::Button).label("Save")).click();
    h.run();
    assert_eq!(LogicSimApp::open_file(&path).circuit.components().len(), 1);
    assert!(h.state().circuit.components().is_empty());
    assert_eq!(h.state().path(), None);
}

#[test]
fn closing_the_window_with_unsaved_changes_asks_first() {
    let mut h = harness();
    assert!(!request_close(&mut h).contains(&ViewportCommand::CancelClose));

    place(&mut h, ComponentKind::Switch, egui::pos2(100.0, 100.0));
    assert!(request_close(&mut h).contains(&ViewportCommand::CancelClose));
    h.run();
    h.get_by_label_contains("Save them before quitting?");

    h.get_by_label("Don't save").click();
    assert!(commands_after_step(&mut h).contains(&ViewportCommand::Close));
    assert!(!request_close(&mut h).contains(&ViewportCommand::CancelClose));
}

#[test]
fn starting_with_a_damaged_file_explains_and_keeps_it_safe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.json");
    std::fs::write(&path, "{\"shopping\": [\"milk\"]}").unwrap();

    let mut h = harness_for(LogicSimApp::open_file(&path));
    let message = h.state().error().unwrap().to_owned();
    assert!(message.contains("notes.json"), "{message}");
    assert!(
        message.contains("not a Logic Sim circuit file"),
        "{message}"
    );
    assert_eq!(h.state().path(), None, "Save mustn't overwrite the file");
    h.get_by_label(&message);

    h.get_by_label("OK").click();
    h.run();
    assert_eq!(h.state().error(), None);
    assert_eq!(h.state().title(), "Untitled \u{2014} Logic Sim");
}

#[test]
fn failed_save_reports_and_stays_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness();
    place(&mut h, ComponentKind::Switch, egui::pos2(100.0, 100.0));
    let target = dir.path().join("missing-folder").join("lab.json");
    assert!(!h.state_mut().save_as(target));
    h.run();
    let message = h.state().error().unwrap().to_owned();
    assert!(message.starts_with("Couldn't save"), "{message}");
    assert!(h.state().has_unsaved_changes());
    assert_eq!(h.state().path(), None);
}

#[test]
fn relative_start_path_is_made_absolute() {
    let app = LogicSimApp::open_file("surely-not-here.json");
    let path = app.path().unwrap();
    assert!(path.is_absolute());
    assert_eq!(
        path.file_name(),
        Some(Path::new("surely-not-here.json").as_os_str())
    );
    assert_eq!(app.error(), None);
}

#[test]
fn ctrl_s_while_renaming_saves_the_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("latch.json");
    let mut h = harness_for(LogicSimApp::open_file(&path));
    let s = place(&mut h, ComponentKind::Switch, egui::pos2(100.0, 100.0));
    let at = label_center(&h, s);
    double_click_at(&mut h, at);
    h.get(By::new().role(Role::TextInput).label("Name"))
        .type_text("S");
    h.run();

    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    let saved = LogicSimApp::open_file(&path);
    assert_eq!(saved.circuit.components()[0].label, "S");
    assert!(!h.state().has_unsaved_changes());
}

#[test]
fn a_latch_reopens_with_the_bit_it_was_saved_with() {
    let dir = tempfile::tempdir().unwrap();
    // Q off after a reset, and Q on after a set, both with S = R = 0.
    for (name, last_pulse, want) in [("reset", "r", (false, true)), ("set", "s", (true, false))] {
        let mut h = harness();
        let latch = build_nor_latch(&mut h);
        let order = if last_pulse == "r" {
            [latch.s, latch.r]
        } else {
            [latch.r, latch.s]
        };
        for switch in order {
            for _ in 0..2 {
                let at = body_center(&h, switch);
                click_at(&mut h, at);
            }
        }
        let shown = (lit(&h, latch.q), lit(&h, latch.qn));
        assert_eq!(shown, want, "{name}: before saving");

        let path = dir.path().join(format!("{name}.json"));
        assert!(h.state_mut().save_as(path.clone()));
        let reopened = harness_for(LogicSimApp::open_file(&path));
        let switches_off = reopened
            .state()
            .circuit
            .components()
            .iter()
            .filter(|c| c.kind == ComponentKind::Switch)
            .all(|c| !c.switch_on);
        assert!(switches_off);
        let shown = (lit(&reopened, latch.q), lit(&reopened, latch.qn));
        assert_eq!(shown, want, "{name}: after reopening");
    }
}

#[test]
fn saving_with_a_refused_name_in_the_box_keeps_the_old_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lab.json");
    let mut h = harness_for(LogicSimApp::open_file(&path));
    place(&mut h, ComponentKind::Switch, egui::pos2(100.0, 100.0));
    let b = place(&mut h, ComponentKind::Switch, egui::pos2(100.0, 220.0));
    let at = label_center(&h, b);
    double_click_at(&mut h, at);
    h.get(By::new().role(Role::TextInput).label("Name"))
        .type_text("A");
    h.run();

    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    let labels: Vec<_> = LogicSimApp::open_file(&path)
        .circuit
        .components()
        .iter()
        .map(|c| c.label.clone())
        .collect();
    assert_eq!(labels, ["A", "B"]);
}
