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
