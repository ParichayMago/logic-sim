//! Clocks and flip-flops, driven through the real UI.

mod common;

use common::*;
use egui::pos2;
use egui_kittest::kittest::Queryable;
use logic_sim::circuit::{ComponentId, ComponentKind};
use logic_sim::layout;

struct ClockLab {
    clk: ComponentId,
    d: ComponentId,
    ff: ComponentId,
    q: ComponentId,
}

/// CLK and switch A -> D flip-flop -> lamp Y1, built through the UI.
fn build_clock_lab(h: &mut H) -> ClockLab {
    let clk = place(h, ComponentKind::Clock, pos2(100.0, 100.0));
    let d = place(h, ComponentKind::Switch, pos2(100.0, 240.0));
    let ff = place(h, ComponentKind::Dff, pos2(300.0, 160.0));
    let q = place(h, ComponentKind::Lamp, pos2(480.0, 160.0));
    drag(h, output_pin(h, d), input_pin(h, ff, ComponentKind::DFF_D));
    drag(
        h,
        output_pin(h, clk),
        input_pin(h, ff, ComponentKind::DFF_CLK),
    );
    drag(h, output_pin(h, ff), input_pin(h, q, 0));
    assert_eq!(h.state().circuit.wires().len(), 3);
    ClockLab { clk, d, ff, q }
}

fn run_button(h: &H, id: ComponentId) -> egui::Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state()
        .to_screen(layout::clock_button_rect(c).unwrap().center())
}

/// A point on the clock's body that isn't its run button.
fn clock_body(h: &H, id: ComponentId) -> egui::Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state()
        .to_screen(layout::body_rect(c).center_top() + egui::vec2(0.0, 8.0))
}

#[test]
fn clicking_a_clock_steps_one_edge_and_the_flip_flop_takes_d() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    assert_eq!(label(&h, lab.clk), "CLK");

    let at = body_center(&h, lab.d);
    click_at(&mut h, at);
    assert!(!lit(&h, lab.q), "D alone doesn't reach Q");

    let at = clock_body(&h, lab.clk);
    click_at(&mut h, at);
    assert!(lit(&h, lab.clk));
    assert!(lit(&h, lab.q), "rising edge");

    let at = body_center(&h, lab.d);
    click_at(&mut h, at);
    let at = clock_body(&h, lab.clk);
    click_at(&mut h, at);
    assert!(!lit(&h, lab.clk));
    assert!(lit(&h, lab.q), "falling edge keeps Q");
    click_at(&mut h, at);
    assert!(!lit(&h, lab.q), "next rising edge takes D = 0");
    assert!(!h.state().is_running(lab.clk), "stepping doesn't start it");
}

#[test]
fn stepping_a_clock_can_be_undone_like_a_switch_flip() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    let at = clock_body(&h, lab.clk);
    click_at(&mut h, at);
    assert!(h.state().has_unsaved_changes());
    h.state_mut().undo();
    h.run();
    assert!(!lit(&h, lab.clk));
}

#[test]
fn run_button_starts_and_stops_a_clock() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    let at = body_center(&h, lab.d);
    click_at(&mut h, at);
    h.state_mut().set_clock_hz(1.0);

    let at = run_button(&h, lab.clk);
    click_at(&mut h, at);
    assert!(h.state().is_running(lab.clk));
    assert!(!lit(&h, lab.clk), "the click itself isn't an edge");

    h.state_mut().advance_clocks(0.6);
    assert!(lit(&h, lab.clk));
    assert!(lit(&h, lab.q), "the flip-flop follows the running clock");
    h.state_mut().advance_clocks(0.5);
    assert!(!lit(&h, lab.clk));

    click_at(&mut h, at);
    assert!(!h.state().is_running(lab.clk));
    let level = lit(&h, lab.clk);
    h.state_mut().advance_clocks(5.0);
    assert_eq!(lit(&h, lab.clk), level, "a stopped clock stays put");
}

#[test]
fn a_running_clock_is_not_an_edit() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    h.state_mut().set_running(lab.clk, true);
    let can_undo = h.state().can_undo();
    let before = h.state().circuit.revision();
    h.state_mut().set_clock_hz(1.0);
    h.state_mut().advance_clocks(0.6);
    h.run();
    assert!(lit(&h, lab.clk));
    assert_eq!(h.state().circuit.revision(), before);
    assert_eq!(h.state().can_undo(), can_undo);
}

#[test]
fn clock_speed_sets_the_edge_rate() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    h.state_mut().set_running(lab.clk, true);

    h.state_mut().set_clock_hz(2.0);
    let mut levels = Vec::new();
    for _ in 0..4 {
        h.state_mut().advance_clocks(0.26);
        levels.push(lit(&h, lab.clk));
    }
    assert_eq!(levels, [true, false, true, false], "an edge every 0.25 s");

    h.state_mut().set_clock_hz(1000.0);
    assert!(h.state().clock_hz() <= 10.0, "speed is capped");
    h.state_mut().set_clock_hz(0.0);
    assert!(h.state().clock_hz() >= 0.25, "and has a floor");
}

#[test]
fn only_clocks_can_run_and_deleted_clocks_stop() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    h.state_mut().set_running(lab.d, true);
    h.state_mut().set_running(lab.ff, true);
    assert!(!h.state().is_running(lab.d));
    assert!(!h.state().is_running(lab.ff));

    h.state_mut().set_running(lab.clk, true);
    h.state_mut().circuit.remove(lab.clk);
    h.state_mut().advance_clocks(10.0);
    assert!(!h.state().is_running(lab.clk));
}

#[test]
fn new_circuit_starts_with_clocks_stopped() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    h.state_mut().set_running(lab.clk, true);
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains("New").click();
    h.run();
    // Unsaved changes are asked about first.
    h.get_by_label("Don't save").click();
    h.run();
    assert!(!h.state().is_running(lab.clk));
    assert!(h.state().circuit.components().is_empty());
}

#[test]
fn clocks_can_be_renamed_like_switches() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    h.state_mut().start_rename(lab.clk);
    h.run();
    assert_eq!(h.state().renaming(), Some(lab.clk));
}

enum Pin {
    Input(usize),
    Output(usize),
}

fn pin_at(h: &H, id: ComponentId, pin: Pin) -> egui::Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(match pin {
        Pin::Output(i) => layout::output_pin_pos(c, i),
        Pin::Input(i) => layout::input_pin_pos(c, i),
    })
}

#[test]
fn flip_flop_has_q_q_bar_and_reset_pins_that_can_be_wired() {
    let mut h = harness();
    let lab = build_clock_lab(&mut h);
    let clear = place(&mut h, ComponentKind::Switch, pos2(300.0, 320.0));
    let q_bar = place(&mut h, ComponentKind::Lamp, pos2(480.0, 280.0));
    let (from, to) = (
        output_pin(&h, clear),
        pin_at(&h, lab.ff, Pin::Input(ComponentKind::DFF_RESET)),
    );
    drag(&mut h, from, to);
    let (from, to) = (
        pin_at(&h, lab.ff, Pin::Output(ComponentKind::DFF_QN)),
        input_pin(&h, q_bar, 0),
    );
    drag(&mut h, from, to);
    assert_eq!(h.state().circuit.wires().len(), 5);
    assert!(lit(&h, q_bar), "Q' is high while Q is low");

    let at = body_center(&h, lab.d);
    click_at(&mut h, at);
    let at = clock_body(&h, lab.clk);
    click_at(&mut h, at);
    assert!(lit(&h, lab.q));
    assert!(!lit(&h, q_bar));

    let at = body_center(&h, clear);
    click_at(&mut h, at);
    assert!(!lit(&h, lab.q), "reset clears Q without a clock edge");
    assert!(lit(&h, q_bar));
}

#[test]
fn a_wire_from_q_bar_back_to_d_is_drawn_around_the_part_and_can_be_selected() {
    use logic_sim::app::Selection;
    use logic_sim::circuit::InputPin;

    let mut h = harness();
    let ff = place(&mut h, ComponentKind::Dff, pos2(300.0, 200.0));
    let (from, to) = (
        pin_at(&h, ff, Pin::Output(ComponentKind::DFF_QN)),
        pin_at(&h, ff, Pin::Input(ComponentKind::DFF_D)),
    );
    drag(&mut h, from, to);
    assert_eq!(h.state().circuit.wires().len(), 1);

    let circuit = &h.state().circuit;
    let wire = circuit.wires()[0];
    let part = circuit.component(ff).unwrap();
    let path = logic_sim::route::wire_path(
        layout::output_pin_pos(part, wire.from.index),
        layout::input_pin_pos(part, wire.to.index),
        &logic_sim::route::obstacles(circuit.components()),
    );
    let body = layout::body_rect(part);
    assert!(
        path.windows(2).all(|s| {
            let mid = s[0].lerp(s[1], 0.5);
            !body.contains(mid)
        }),
        "no part of the wire is hidden behind the flip-flop"
    );

    // Click the middle of the longest straight run of the drawn wire.
    let run = path
        .windows(2)
        .max_by(|a, b| (a[1] - a[0]).length().total_cmp(&(b[1] - b[0]).length()))
        .unwrap();
    let at = h.state().to_screen(run[0].lerp(run[1], 0.5));
    click_at(&mut h, at);
    assert_eq!(
        h.state().selection,
        Some(Selection::Wire(InputPin {
            component: ff,
            index: ComponentKind::DFF_D
        }))
    );
}

#[test]
fn jk_flip_flop_is_wired_and_clocked_through_the_ui() {
    let mut h = harness();
    let clk = place(&mut h, ComponentKind::Clock, pos2(100.0, 100.0));
    let j = place(&mut h, ComponentKind::Switch, pos2(100.0, 220.0));
    let k = place(&mut h, ComponentKind::Switch, pos2(100.0, 320.0));
    let ff = place(&mut h, ComponentKind::Jk, pos2(300.0, 200.0));
    let q = place(&mut h, ComponentKind::Lamp, pos2(480.0, 180.0));
    let qn = place(&mut h, ComponentKind::Lamp, pos2(480.0, 280.0));

    let wires = [
        (
            output_pin(&h, j),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_J)),
        ),
        (
            output_pin(&h, k),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_K)),
        ),
        (
            output_pin(&h, clk),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_CLK)),
        ),
        (
            pin_at(&h, ff, Pin::Output(ComponentKind::JK_Q)),
            input_pin(&h, q, 0),
        ),
        (
            pin_at(&h, ff, Pin::Output(ComponentKind::JK_QN)),
            input_pin(&h, qn, 0),
        ),
    ];
    for (from, to) in wires {
        drag(&mut h, from, to);
    }
    assert_eq!(h.state().circuit.wires().len(), 5);
    assert!(!lit(&h, q) && lit(&h, qn));

    let step = clock_body(&h, clk);
    let at = body_center(&h, j);
    click_at(&mut h, at);
    click_at(&mut h, step);
    assert!(
        lit(&h, q) && !lit(&h, qn),
        "J = 1 sets Q on the rising edge"
    );

    let at = body_center(&h, k);
    click_at(&mut h, at);
    click_at(&mut h, step);
    click_at(&mut h, step);
    assert!(!lit(&h, q), "J = K = 1 toggles Q on the next rising edge");
}

#[test]
fn constant_one_feeds_j_and_k_of_a_toggle_stage() {
    let mut h = harness();
    let clk = place(&mut h, ComponentKind::Clock, pos2(100.0, 100.0));
    let one = place(&mut h, ComponentKind::High, pos2(100.0, 240.0));
    let zero = place(&mut h, ComponentKind::Low, pos2(100.0, 340.0));
    let ff = place(&mut h, ComponentKind::Jk, pos2(300.0, 200.0));
    let q = place(&mut h, ComponentKind::Lamp, pos2(480.0, 180.0));
    assert!(lit(&h, one) && !lit(&h, zero));

    let wires = [
        (
            output_pin(&h, one),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_J)),
        ),
        (
            output_pin(&h, one),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_K)),
        ),
        (
            output_pin(&h, zero),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_RESET)),
        ),
        (
            output_pin(&h, clk),
            pin_at(&h, ff, Pin::Input(ComponentKind::JK_CLK)),
        ),
        (
            pin_at(&h, ff, Pin::Output(ComponentKind::JK_Q)),
            input_pin(&h, q, 0),
        ),
    ];
    for (from, to) in wires {
        drag(&mut h, from, to);
    }
    assert_eq!(h.state().circuit.wires().len(), 5);

    let step = clock_body(&h, clk);
    let mut seen = Vec::new();
    for _ in 0..4 {
        click_at(&mut h, step);
        click_at(&mut h, step);
        seen.push(lit(&h, q));
    }
    assert_eq!(seen, [true, false, true, false]);

    let at = body_center(&h, one);
    click_at(&mut h, at);
    assert!(lit(&h, one), "clicking a constant doesn't change it");
}
