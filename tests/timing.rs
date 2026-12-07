//! The timing diagram under the canvas, driven through the real UI.

mod common;

use common::*;
use egui::pos2;
use egui_kittest::kittest::Queryable;
use logic_sim::circuit::{ComponentId, ComponentKind, OutputPin};
use logic_sim::layout;

fn out(id: ComponentId, index: usize) -> OutputPin {
    OutputPin {
        component: id,
        index,
    }
}

fn levels(h: &H, pin: OutputPin) -> Vec<bool> {
    h.state()
        .timing
        .levels(pin)
        .expect("signal is picked")
        .iter()
        .map(|l| l.expect("level known"))
        .collect()
}

struct ToggleLab {
    clk: ComponentId,
    ff: ComponentId,
}

/// CLK -> D flip-flop whose Q' feeds its own D, so Q toggles on every rising edge.
fn build_toggle_lab(h: &mut H) -> ToggleLab {
    let clk = place(h, ComponentKind::Clock, pos2(100.0, 100.0));
    let ff = place(h, ComponentKind::Dff, pos2(300.0, 140.0));
    drag(
        h,
        output_pin(h, clk),
        input_pin(h, ff, ComponentKind::DFF_CLK),
    );
    let c = h.state().circuit.component(ff).unwrap();
    let qn = h
        .state()
        .to_screen(layout::output_pin_pos(c, ComponentKind::DFF_QN));
    drag(h, qn, input_pin(h, ff, ComponentKind::DFF_D));
    assert_eq!(h.state().circuit.wires().len(), 2);
    ToggleLab { clk, ff }
}

fn clock_body(h: &H, id: ComponentId) -> egui::Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state()
        .to_screen(layout::body_rect(c).center_top() + egui::vec2(0.0, 8.0))
}

#[test]
fn stepping_the_clock_moves_the_diagram_along() {
    let mut h = harness();
    let lab = build_toggle_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.clk, 0));
    h.state_mut()
        .show_in_timing(out(lab.ff, ComponentKind::DFF_Q));
    h.run();
    assert_eq!(levels(&h, out(lab.clk, 0)), [false]);

    let at = clock_body(&h, lab.clk);
    for _ in 0..4 {
        click_at(&mut h, at);
    }
    assert_eq!(
        levels(&h, out(lab.clk, 0)),
        [false, true, false, true, false]
    );
    assert_eq!(
        levels(&h, out(lab.ff, ComponentKind::DFF_Q)),
        [false, true, true, false, false],
        "Q toggles on each rising edge"
    );
    assert_eq!(h.state().timing.steps(), 4);
}

#[test]
fn a_running_clock_adds_a_column_per_edge() {
    let mut h = harness();
    let lab = build_toggle_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.clk, 0));
    h.state_mut()
        .show_in_timing(out(lab.ff, ComponentKind::DFF_Q));
    h.state_mut().set_clock_hz(1.0);
    h.state_mut().set_running(lab.clk, true);

    for _ in 0..4 {
        h.state_mut().advance_clocks(0.51);
    }
    h.run();
    assert_eq!(
        levels(&h, out(lab.clk, 0)),
        [false, true, false, true, false]
    );
    assert_eq!(
        levels(&h, out(lab.ff, ComponentKind::DFF_Q)),
        [false, true, true, false, false]
    );
}

#[test]
fn a_stopped_clock_adds_nothing() {
    let mut h = harness();
    let lab = build_toggle_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.clk, 0));
    h.state_mut().advance_clocks(5.0);
    h.run();
    assert_eq!(levels(&h, out(lab.clk, 0)).len(), 1);
}

#[test]
fn flipping_a_switch_is_a_step_even_if_the_picked_signal_stays_put() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.run();
    let a = body_center(&h, lab.a);
    let b = body_center(&h, lab.b);
    click_at(&mut h, a);
    click_at(&mut h, b);
    click_at(&mut h, a);
    click_at(&mut h, b);
    assert_eq!(
        levels(&h, out(lab.lamp, 0)),
        [false, true, false, true, false],
        "a lamp is drawn as lit or not"
    );
}

#[test]
fn a_signal_added_later_starts_from_that_step() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let a = body_center(&h, lab.a);
    click_at(&mut h, a);
    click_at(&mut h, a);
    h.state_mut().show_in_timing(out(lab.a, 0));
    click_at(&mut h, a);
    h.run();
    let kept = h.state().timing.levels(out(lab.a, 0)).unwrap().to_vec();
    assert_eq!(kept, [None, None, Some(false), Some(true)]);
}

#[test]
fn rewiring_corrects_the_newest_column_instead_of_adding_one() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    let a = body_center(&h, lab.a);
    click_at(&mut h, a);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.run();
    assert_eq!(
        h.state().timing.levels(out(lab.lamp, 0)).unwrap(),
        [None, Some(true)]
    );

    let steps = h.state().timing.steps();
    h.state_mut().undo();
    h.run();
    assert_eq!(
        h.state().timing.levels(out(lab.lamp, 0)).unwrap(),
        [None, Some(false)]
    );
    assert_eq!(h.state().timing.steps(), steps);
}

#[test]
fn rewiring_is_a_step_of_its_own_and_keeps_the_column_before_it() {
    use logic_sim::circuit::InputPin;
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.run();
    let a = body_center(&h, lab.a);
    click_at(&mut h, a);
    assert_eq!(h.state().timing.steps(), 1);
    h.run();
    assert_eq!(
        h.state().timing.steps(),
        1,
        "nothing changed, so no new step"
    );

    // Cut the wire from A into the XOR without touching a clock or switch.
    h.state_mut().circuit.disconnect(InputPin {
        component: lab.gate,
        index: 0,
    });
    h.run();
    assert_eq!(h.state().timing.steps(), 2);
    assert_eq!(
        levels(&h, out(lab.lamp, 0)),
        [false, true, false],
        "the lamp was lit before the edit and is dark after it"
    );
    let before = h.state().timing.explanation_lines(0, 1).unwrap().join("\n");
    assert!(
        before.contains("input 1: wire from A carries 1"),
        "{before}"
    );
    let after = h.state().timing.explanation_lines(0, 2).unwrap().join("\n");
    assert!(after.contains("input 1: nothing wired here"), "{after}");
    h.run();
    assert_eq!(h.state().timing.steps(), 2);
    assert_eq!(h.state().timing.edit_at(1), None);
    assert_eq!(
        h.state().timing.edit_at(2),
        Some("Cut the wire from A into XOR 1 input 1")
    );

    // The edit column carries a mark in the axis that says so when hovered.
    h.get_by_label("Fit").click();
    h.run();
    let r = diagram_rect(&h);
    let t = &h.state().timing;
    let on_axis = pos2(
        r.left() + 150.0 + (2.0 - t.first_visible_step()) * t.column_width(),
        r.top() + 9.0,
    );
    h.hover_at(on_axis);
    for _ in 0..40 {
        h.step();
    }
    h.get_by_label_contains("Step 2: Cut the wire from A into XOR 1 input 1")
        .hover();
    let off_axis = pos2(on_axis.x + 40.0, on_axis.y);
    h.hover_at(off_axis);
    h.run();
    assert!(
        h.query_by_label_contains("Step 2: Cut the wire").is_none(),
        "only the edit's own mark explains it"
    );
    let at = cell_point(&h, 0, 2);
    right_click(&mut h, at);
    h.get_by_label_contains("This step was an edit: Cut the wire from A")
        .hover();

    // Undoing the cut is a rewiring too.
    h.state_mut().undo();
    h.run();
    assert_eq!(h.state().timing.steps(), 3);
    assert_eq!(levels(&h, out(lab.lamp, 0)), [false, true, false, true]);
}

#[test]
fn deleting_a_part_removes_its_row() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.state_mut().show_in_timing(out(lab.gate, 0));
    h.run();
    h.state_mut().circuit.remove(lab.gate);
    h.run();
    assert_eq!(h.state().timing.signals(), [out(lab.lamp, 0)]);
}

#[test]
fn signals_are_picked_from_the_menu_and_cleared_with_clear() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.get_by_label("Signals").click();
    h.run();
    h.get_by_label("A").click();
    h.run();
    assert_eq!(h.state().timing.signals(), [out(lab.a, 0)]);

    let a = body_center(&h, lab.a);
    click_at(&mut h, a);
    click_at(&mut h, a);
    assert_eq!(levels(&h, out(lab.a, 0)).len(), 3);

    h.get_by_label("Clear").click();
    h.run();
    assert_eq!(levels(&h, out(lab.a, 0)), [false]);
    assert_eq!(h.state().timing.signals(), [out(lab.a, 0)]);
}

#[test]
fn a_new_circuit_starts_with_an_empty_diagram() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.a, 0));
    h.run();
    h.state_mut().circuit.clear();
    h.run();
    assert!(h.state().timing.signals().is_empty());
}

/// A lab with the clock and Q picked and `steps` clock steps recorded.
fn long_run(steps: usize) -> (H, ToggleLab) {
    let mut h = harness();
    let lab = build_toggle_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.clk, 0));
    h.state_mut()
        .show_in_timing(out(lab.ff, ComponentKind::DFF_Q));
    for _ in 0..steps {
        h.state_mut().circuit.step_clock(lab.clk);
        h.state_mut().timing_step();
    }
    h.run();
    (h, lab)
}

fn diagram_rect(h: &H) -> egui::Rect {
    h.get_by_role_and_label(egui::accesskit::Role::Canvas, "Timing diagram")
        .rect()
}

fn plot_point(h: &H) -> egui::Pos2 {
    let r = diagram_rect(h);
    pos2(r.right() - 100.0, r.top() + 30.0)
}

fn scroll(h: &mut H, at: egui::Pos2, delta: egui::Vec2, modifiers: egui::Modifiers) {
    h.hover_at(at);
    h.run();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        modifiers,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    // egui spreads a wheel turn over many frames.
    h.run_steps(60);
}

#[test]
fn the_diagram_follows_the_newest_step_until_you_scroll_back() {
    let (mut h, lab) = long_run(110);
    assert!(h.state().timing.following());
    let latest = h.state().timing.first_visible_step();
    assert!(latest > 60.0, "a long run scrolls off the left: {latest}");

    let at = plot_point(&h);
    for _ in 0..5 {
        scroll(&mut h, at, egui::vec2(0.0, 500.0), Default::default());
    }
    assert!(!h.state().timing.following());
    assert_eq!(
        h.state().timing.first_visible_step(),
        0.0,
        "the start of the run is reachable"
    );

    let at = clock_body(&h, lab.clk);
    click_at(&mut h, at);
    assert_eq!(
        h.state().timing.first_visible_step(),
        0.0,
        "new steps don't drag the view away"
    );

    h.get_by_label("Latest").click();
    h.run();
    assert!(h.state().timing.following());
    assert!(h.state().timing.first_visible_step() > 60.0);
}

#[test]
fn dragging_the_diagram_moves_through_time() {
    let (mut h, _) = long_run(110);
    let at = plot_point(&h);
    let before = h.state().timing.first_visible_step();
    drag(&mut h, at, at + egui::vec2(120.0, 0.0));
    let after = h.state().timing.first_visible_step();
    assert!(!h.state().timing.following());
    assert!(
        (before - after - 120.0 / h.state().timing.column_width()).abs() < 1.0,
        "dragging right by 120 points shows earlier steps: {before} -> {after}"
    );
}

#[test]
fn zooming_out_fits_more_steps_across() {
    let (mut h, _) = long_run(110);
    let width = h.state().timing.column_width();
    h.get_by_label("\u{2212}").click();
    h.run();
    assert!(h.state().timing.column_width() < width);

    let at = plot_point(&h);
    scroll(&mut h, at, egui::vec2(0.0, 100.0), egui::Modifiers::COMMAND);
    h.run();
    h.get_by_label("Fit").click();
    h.run();
    assert_eq!(h.state().timing.first_visible_step(), 0.0);
    assert!(h.state().timing.following());
    let plot = diagram_rect(&h).width() - 150.0 - 8.0;
    assert!(
        h.state().timing.column_width() * 111.0 <= plot + 0.5,
        "all 111 columns fit in {plot} points"
    );
}

/// Screen point in the middle of a step's column, after Fit or any other view.
fn step_point(h: &H, step: usize) -> egui::Pos2 {
    let r = diagram_rect(h);
    let t = &h.state().timing;
    let x = r.left() + 150.0 + (step as f32 - t.first_visible_step() + 0.5) * t.column_width();
    pos2(x, r.top() + 30.0)
}

#[test]
fn two_markers_show_their_steps_levels_and_the_distance() {
    let (mut h, lab) = long_run(30);
    h.get_by_label("Fit").click();
    h.run();

    let at = step_point(&h, 11);
    click_at(&mut h, at);
    assert_eq!(h.state().timing.markers(), [Some(11), None]);
    h.get_by_label_contains("A at step 11").hover();
    let clk = out(lab.clk, 0);
    assert_eq!(h.state().timing.level_at(clk, 11), Some(true));
    assert_eq!(h.state().timing.level_at(clk, 12), Some(false));

    let at = step_point(&h, 18);
    click_at(&mut h, at);
    assert_eq!(h.state().timing.markers(), [Some(11), Some(18)]);
    h.get_by_label_contains("7 steps apart").hover();
    h.get_by_label_contains("B at step 18").hover();
}

#[test]
fn markers_stay_on_their_steps_when_the_view_moves() {
    let (mut h, _) = long_run(110);
    h.get_by_label("Fit").click();
    h.run();
    let at = step_point(&h, 15);
    click_at(&mut h, at);
    h.get_by_label("+").click();
    h.run();
    let at = plot_point(&h);
    drag(&mut h, at, at + egui::vec2(200.0, 0.0));
    assert_eq!(h.state().timing.markers(), [Some(15), None]);
}

#[test]
fn clicking_a_marker_again_removes_it_and_a_third_click_starts_over() {
    let (mut h, _) = long_run(30);
    h.get_by_label("Fit").click();
    h.run();
    let at = step_point(&h, 5);
    click_at(&mut h, at);
    click_at(&mut h, at);
    assert_eq!(h.state().timing.markers(), [None, None]);

    for step in [5, 9, 20] {
        let at = step_point(&h, step);
        click_at(&mut h, at);
    }
    assert_eq!(h.state().timing.markers(), [Some(20), None]);

    h.get_by_label("Clear markers").click();
    h.run();
    assert_eq!(h.state().timing.markers(), [None, None]);
}

#[test]
fn clearing_the_diagram_removes_the_markers() {
    let (mut h, _) = long_run(10);
    h.get_by_label("Fit").click();
    h.run();
    let at = step_point(&h, 3);
    click_at(&mut h, at);
    h.get_by_label("Clear").click();
    h.run();
    assert_eq!(h.state().timing.markers(), [None, None]);
}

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

fn cell_point(h: &H, row: usize, step: usize) -> egui::Pos2 {
    let p = step_point(h, step);
    pos2(p.x, p.y + row as f32 * 34.0)
}

#[test]
fn clicking_a_high_step_says_which_gate_and_inputs_made_it_high() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.run();
    let p = body_center(&h, lab.a);
    click_at(&mut h, p);
    let p = body_center(&h, lab.b);
    click_at(&mut h, p);
    let p = body_center(&h, lab.a);
    click_at(&mut h, p);
    let p = body_center(&h, lab.b);
    click_at(&mut h, p);
    let p = body_center(&h, lab.a);
    click_at(&mut h, p);
    assert_eq!(
        levels(&h, out(lab.lamp, 0)),
        [false, true, false, true, false, true]
    );
    h.get_by_label("Fit").click();
    h.run();

    let at = cell_point(&h, 0, 1);
    right_click(&mut h, at);
    assert_eq!(h.state().timing.inspected(), Some((0, 1)));
    let lines = h.state().timing.explanation_lines(0, 1).unwrap().join("\n");
    assert!(
        lines.contains("Y1 is lit because its input is high."),
        "{lines}"
    );
    assert!(
        lines.contains("XOR 1 is high because 1 of its 2 inputs are high, which is odd."),
        "{lines}"
    );
    assert!(lines.contains("input 1: wire from A carries 1"), "{lines}");
    assert!(lines.contains("input 2: wire from B carries 0"), "{lines}");
    h.get_by_label_contains("Why Y1 = 1 at step 1").hover();

    let later = h.state().timing.explanation_lines(0, 3).unwrap().join("\n");
    assert!(later.contains("input 1: wire from A carries 0"), "{later}");
    assert!(later.contains("input 2: wire from B carries 1"), "{later}");
    let now = h.state().timing.explanation_lines(0, 5).unwrap().join("\n");
    assert!(now.contains("input 1: wire from A carries 1"), "{now}");
    assert!(now.contains("input 2: wire from B carries 0"), "{now}");
    assert_eq!(
        h.state().timing.explanation_lines(0, 2).unwrap()[..2],
        ["Y1 is dark because its input is low.", "Inputs:",]
    );
}

#[test]
fn a_step_keeps_its_explanation_after_the_circuit_runs_on() {
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.run();
    let p = body_center(&h, lab.a);
    click_at(&mut h, p);
    let before = h.state().timing.explanation_lines(0, 1).unwrap();
    for _ in 0..4 {
        let p = body_center(&h, lab.b);
        click_at(&mut h, p);
    }
    let p = body_center(&h, lab.a);
    click_at(&mut h, p);
    assert_eq!(h.state().timing.explanation_lines(0, 1).unwrap(), before);
    assert!(before.join("\n").contains("input 2: wire from B carries 0"));
}

#[test]
fn a_flip_flop_explains_which_edge_and_inputs_set_it() {
    let (mut h, lab) = long_run(6);
    h.get_by_label("Fit").click();
    h.run();
    let q = out(lab.ff, ComponentKind::DFF_Q);
    // Rising clock edges are steps 1, 3 and 5; Q toggles on each.
    assert_eq!(
        h.state().timing.level_at(q, 3),
        Some(false),
        "the second edge clears Q"
    );
    let at = cell_point(&h, 1, 5);
    right_click(&mut h, at);
    let lines = h.state().timing.explanation_lines(1, 5).unwrap();
    let text = lines.join("\n");
    assert!(
        text.contains("at its last rising clock edge D was 1, so Q took that value"),
        "{text}"
    );
    assert!(text.contains("Inputs at that clock edge:"), "{text}");
    assert!(text.contains("clock: wire from"), "{text}");
    assert_eq!(lines.last().unwrap(), "That clock edge came at step 5.");
    // Steps 5 and 6 are the same edge; the later column still points at step 5.
    let held = h.state().timing.explanation_lines(1, 6).unwrap();
    assert_eq!(held.last().unwrap(), "That clock edge came at step 5.");
}

/// A, B -> AND -> OR (with a third switch C) -> lamp, so there is a gate behind a gate.
fn build_two_gate_lab(h: &mut H) -> (ComponentId, ComponentId, ComponentId, ComponentId) {
    let a = place(h, ComponentKind::Switch, pos2(100.0, 100.0));
    let b = place(h, ComponentKind::Switch, pos2(100.0, 220.0));
    let c = place(h, ComponentKind::Switch, pos2(100.0, 340.0));
    let and = place(h, ComponentKind::And, pos2(280.0, 160.0));
    let or = place(h, ComponentKind::Or, pos2(440.0, 220.0));
    let lamp = place(h, ComponentKind::Lamp, pos2(600.0, 220.0));
    drag(h, output_pin(h, a), input_pin(h, and, 0));
    drag(h, output_pin(h, b), input_pin(h, and, 1));
    drag(h, output_pin(h, and), input_pin(h, or, 0));
    drag(h, output_pin(h, c), input_pin(h, or, 1));
    drag(h, output_pin(h, or), input_pin(h, lamp, 0));
    assert_eq!(h.state().circuit.wires().len(), 5);
    (a, b, and, lamp)
}

#[test]
fn right_click_asks_why_and_leaves_the_markers_alone() {
    let (mut h, _) = long_run(30);
    h.get_by_label("Fit").click();
    h.run();
    let at = step_point(&h, 11);
    click_at(&mut h, at);
    let at = step_point(&h, 18);
    click_at(&mut h, at);
    assert_eq!(h.state().timing.markers(), [Some(11), Some(18)]);

    let at = cell_point(&h, 1, 14);
    right_click(&mut h, at);
    assert_eq!(h.state().timing.inspected(), Some((1, 14)));
    assert_eq!(h.state().timing.markers(), [Some(11), Some(18)]);
    h.get_by_label_contains("Why").hover();

    let at = step_point(&h, 20);
    click_at(&mut h, at);
    assert_eq!(
        h.state().timing.markers(),
        [Some(20), None],
        "a left click is still only a marker"
    );
    assert_eq!(h.state().timing.inspected(), Some((1, 14)));
}

#[test]
fn an_input_can_be_followed_back_to_the_gate_behind_it_at_that_step() {
    let mut h = harness();
    let (a, b, and, lamp) = build_two_gate_lab(&mut h);
    h.state_mut().show_in_timing(out(lamp, 0));
    h.run();
    let p = body_center(&h, a);
    click_at(&mut h, p);
    let p = body_center(&h, b);
    click_at(&mut h, p);
    // Step 2: A and B on, so AND and the lamp are high. Then both go off again.
    let p = body_center(&h, a);
    click_at(&mut h, p);
    let p = body_center(&h, b);
    click_at(&mut h, p);
    assert_eq!(levels(&h, out(lamp, 0)), [false, false, true, false, false]);
    h.get_by_label("Fit").click();
    h.run();

    let at = cell_point(&h, 0, 2);
    right_click(&mut h, at);
    assert_eq!(h.state().timing.trail(), []);
    h.get_by_label_contains("input 1: wire from AND 1 carries 1")
        .click();
    h.run();
    assert_eq!(h.state().timing.trail(), [out(and, 0)]);
    h.get_by_label_contains("Followed back").hover();
    h.get_by_label_contains("AND 1 is high because all its inputs are high")
        .hover();
    h.get_by_label_contains("input 1: wire from A carries 1")
        .click();
    h.run();
    h.get_by_label_contains("A is high because the switch is on")
        .hover();
    assert_eq!(h.state().timing.trail().len(), 2);

    // The circuit has moved on, but the trail still reads step 2.
    assert_eq!(h.state().timing.inspected(), Some((0, 2)));
    assert!(!h.state().circuit.component(and).unwrap().value());

    h.get_by_label("AND 1").click();
    h.run();
    assert_eq!(h.state().timing.trail(), [out(and, 0)]);
    assert_eq!(h.state().timing.markers(), [None, None]);
}

#[test]
fn an_empty_input_is_told_apart_from_a_wire_carrying_zero() {
    use logic_sim::circuit::InputPin;
    let mut h = harness();
    let a = place(&mut h, ComponentKind::Switch, pos2(100.0, 100.0));
    let b = place(&mut h, ComponentKind::Switch, pos2(100.0, 220.0));
    let and = place(&mut h, ComponentKind::And, pos2(280.0, 160.0));
    let lamp = place(&mut h, ComponentKind::Lamp, pos2(440.0, 160.0));
    let p = (output_pin(&h, a), input_pin(&h, and, 0));
    drag(&mut h, p.0, p.1);
    let p = (output_pin(&h, and), input_pin(&h, lamp, 0));
    drag(&mut h, p.0, p.1);
    h.state_mut().show_in_timing(out(lamp, 0));
    h.run();

    // Step 1: A is on but AND's second input has nothing wired to it.
    let p = body_center(&h, a);
    click_at(&mut h, p);
    h.get_by_label("Fit").click();
    h.run();
    let at = cell_point(&h, 0, 1);
    right_click(&mut h, at);
    let empty = InputPin {
        component: and,
        index: 1,
    };
    let text = h.state().timing.explanation_lines(0, 1).unwrap().join("\n");
    assert!(text.contains("input 1: wire from A carries 1"), "{text}");
    assert!(
        text.contains("input 2: nothing wired here, so it reads 0"),
        "{text}"
    );
    assert!(
        text.contains("AND 1 is low because input 2 is low."),
        "{text}"
    );
    assert_eq!(h.state().timing.empty_inputs(&h.state().circuit), [empty]);
    h.get_by_label_contains("input 2: nothing wired here")
        .hover();

    // Wire switch B (off) into it. Step 1 still says nothing was wired and the
    // pin is no longer marked; the later steps say the wire carries 0.
    let q = (output_pin(&h, b), input_pin(&h, and, 1));
    drag(&mut h, q.0, q.1);
    let p = body_center(&h, a);
    click_at(&mut h, p);
    click_at(&mut h, p);
    let steps = h.state().timing.steps();
    let at = cell_point(&h, 0, 1);
    right_click(&mut h, at);
    assert!(h.state().timing.empty_inputs(&h.state().circuit).is_empty());
    let old = h.state().timing.explanation_lines(0, 1).unwrap().join("\n");
    assert!(old.contains("input 2: nothing wired here"), "{old}");
    let new = h
        .state()
        .timing
        .explanation_lines(0, steps - 1)
        .unwrap()
        .join("\n");
    assert!(new.contains("input 2: wire from B carries 0"), "{new}");
    assert!(!new.contains("nothing wired"), "{new}");
}

#[test]
fn edits_are_described_in_words() {
    use logic_sim::circuit::{Circuit, InputPin, OutputPin, Pin};
    use logic_sim::explain::describe_edit;

    let mut c = Circuit::new();
    let a = c.add(ComponentKind::Switch, pos2(0.0, 0.0));
    let b = c.add(ComponentKind::Switch, pos2(0.0, 100.0));
    let and = c.add(ComponentKind::And, pos2(100.0, 0.0));
    let wire = |c: &mut Circuit, from: ComponentId, to: ComponentId, index: usize| {
        c.connect(
            Pin::Output(OutputPin {
                component: from,
                index: 0,
            }),
            Pin::Input(InputPin {
                component: to,
                index,
            }),
        )
        .unwrap();
    };
    wire(&mut c, a, and, 0);
    let before = c.clone();
    assert_eq!(describe_edit(&before, &c), None);

    wire(&mut c, b, and, 1);
    assert_eq!(
        describe_edit(&before, &c).as_deref(),
        Some("Added a wire from B into AND 1 input 2")
    );
    let wired = c.clone();

    wire(&mut c, b, and, 0);
    assert_eq!(
        describe_edit(&wired, &c).as_deref(),
        Some("Rewired AND 1 input 1 from A to B")
    );

    let mut cut = wired.clone();
    cut.disconnect(InputPin {
        component: and,
        index: 1,
    });
    assert_eq!(
        describe_edit(&wired, &cut).as_deref(),
        Some("Cut the wire from B into AND 1 input 2")
    );

    let mut deleted = wired.clone();
    deleted.remove(b);
    assert_eq!(
        describe_edit(&wired, &deleted).as_deref(),
        Some("Deleted B and its wires")
    );
}
