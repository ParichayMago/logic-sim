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
