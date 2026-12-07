//! Making a chip from a circuit and wiring two of them together, through the UI.

mod common;

use common::*;
use egui::accesskit::Role;
use egui::{Key, pos2};
use egui_kittest::kittest::{By, NodeT, Queryable};
use logic_sim::circuit::{ComponentId, ComponentKind, OutputPin};
use logic_sim::layout;

fn output_pin_n(h: &H, id: ComponentId, index: usize) -> egui::Pos2 {
    let c = h.state().circuit.component(id).unwrap();
    h.state().to_screen(layout::output_pin_pos(c, index))
}

fn level(h: &H, id: ComponentId, index: usize) -> bool {
    h.state().circuit.output_value(OutputPin {
        component: id,
        index,
    })
}

/// A, B -> XOR -> S and AND -> C, wired by hand; lamps named S and C. With
/// `carry_from_xor` the C lamp is wired to the XOR by mistake.
fn build_half_adder(h: &mut H, carry_from_xor: bool) {
    let a = place(h, ComponentKind::Switch, pos2(100.0, 100.0));
    let b = place(h, ComponentKind::Switch, pos2(100.0, 220.0));
    let xor = place(h, ComponentKind::Xor, pos2(260.0, 100.0));
    let and = place(h, ComponentKind::And, pos2(260.0, 220.0));
    let s = place(h, ComponentKind::Lamp, pos2(420.0, 100.0));
    let c = place(h, ComponentKind::Lamp, pos2(420.0, 220.0));
    for gate in [xor, and] {
        drag(h, output_pin(h, a), input_pin(h, gate, 0));
        drag(h, output_pin(h, b), input_pin(h, gate, 1));
    }
    drag(h, output_pin(h, xor), input_pin(h, s, 0));
    let carry = if carry_from_xor { xor } else { and };
    drag(h, output_pin(h, carry), input_pin(h, c, 0));
    h.state_mut().circuit.rename(s, "S").unwrap();
    h.state_mut().circuit.rename(c, "C").unwrap();
    h.run();
}

fn make_chip_from_menu(h: &mut H, name: &str) {
    h.get_by_label("Chip").click();
    h.run();
    h.get_by_label_contains("Make chip from this circuit")
        .click();
    h.run();
    let input = h.get(By::new().role(Role::TextInput).label("Chip name"));
    input.type_text(name);
    h.run();
    h.get(By::new().role(Role::Button).label("Make chip"))
        .click();
    h.run();
}

struct Rig {
    first: ComponentId,
    second: ComponentId,
    a: ComponentId,
    b: ComponentId,
    cin: ComponentId,
    sum_lamp: ComponentId,
    carry_lamp: ComponentId,
}

/// Makes a chip of the half adder on the canvas, places a second copy and
/// wires them up: A, B into the first, its S and Cin into the second, and a
/// lamp on each output of the second.
fn two_chips_wired(h: &mut H, carry_from_xor: bool) -> Rig {
    build_half_adder(h, carry_from_xor);
    make_chip_from_menu(h, "Half Adder");
    let first = h.state().circuit.components()[0].id;

    // Move the first chip aside, then drop a second from the toolbar.
    let from = body_center(h, first);
    drag(h, from, from + egui::vec2(-100.0, 0.0));
    h.get_by_label("Half Adder").click();
    h.run();
    let screen = h.state().to_screen(pos2(380.0, 160.0));
    click_at(h, screen);
    let second = h.state().circuit.components().last().unwrap().id;

    let cin = place(h, ComponentKind::Switch, pos2(260.0, 320.0));
    let sum_lamp = place(h, ComponentKind::Lamp, pos2(600.0, 120.0));
    let carry_lamp = place(h, ComponentKind::Lamp, pos2(600.0, 220.0));
    drag(h, output_pin_n(h, first, 0), input_pin(h, second, 0));
    drag(h, output_pin(h, cin), input_pin(h, second, 1));
    drag(h, output_pin_n(h, second, 0), input_pin(h, sum_lamp, 0));
    drag(h, output_pin_n(h, second, 1), input_pin(h, carry_lamp, 0));
    let a = place(h, ComponentKind::Switch, pos2(60.0, 60.0));
    let b = place(h, ComponentKind::Switch, pos2(60.0, 360.0));
    drag(h, output_pin(h, a), input_pin(h, first, 0));
    drag(h, output_pin(h, b), input_pin(h, first, 1));
    assert_eq!(h.state().circuit.wires().len(), 6);
    Rig {
        first,
        second,
        a,
        b,
        cin,
        sum_lamp,
        carry_lamp,
    }
}

fn open_inside(h: &mut H, chip: ComponentId) {
    let at = body_center(h, chip);
    double_click_at(h, at);
    h.run();
}

fn back_to_circuit(h: &mut H) {
    h.get(By::new().role(Role::Button).label("Back to circuit"))
        .click();
    h.run();
}

fn flip(h: &mut H, switch: ComponentId) {
    let at = body_center(h, switch);
    click_at(h, at);
}

/// The inside of the half adder: (xor, and, S lamp, C lamp).
fn inner_parts(h: &H) -> (ComponentId, ComponentId, ComponentId, ComponentId) {
    let circuit = &h.state().circuit;
    let find = |kind| {
        circuit
            .components()
            .iter()
            .find(|c| c.kind == kind)
            .unwrap()
            .id
    };
    let lamp = |name: &str| {
        circuit
            .components()
            .iter()
            .find(|c| c.kind == ComponentKind::Lamp && c.label == name)
            .unwrap()
            .id
    };
    (
        find(ComponentKind::Xor),
        find(ComponentKind::And),
        lamp("S"),
        lamp("C"),
    )
}

#[test]
fn two_half_adder_chips_wired_together_show_their_outputs() {
    let h = &mut harness();
    let rig = two_chips_wired(h, false);
    let Rig {
        first,
        second,
        a,
        b,
        cin,
        sum_lamp: a_lamp,
        carry_lamp: c_lamp,
    } = rig;
    {
        let chip = h.state().circuit.component(first).unwrap();
        let def = chip.chip().unwrap();
        assert_eq!(def.input_names(), ["A", "B"]);
        assert_eq!(def.output_names(), ["S", "C"]);
    }
    assert_ne!(first, second);
    assert_eq!(
        h.state().circuit.chips().len(),
        1,
        "both come from one definition"
    );

    let signal = OutputPin {
        component: second,
        index: 0,
    };
    assert_eq!(
        logic_sim::timing::signal_name(&h.state().circuit, signal).as_deref(),
        Some("Half Adder 2 S")
    );
    h.state_mut().show_in_timing(signal);
    let lamp = |h: &H, id| lit(h, id);
    assert!(!lamp(h, a_lamp) && !lamp(h, c_lamp));

    // Cin alone: second adds 0 + 1.
    click_at(h, body_center(h, cin));
    assert_eq!((lamp(h, a_lamp), lamp(h, c_lamp)), (true, false));
    // A alone makes first.S high, so second adds 1 + 1.
    click_at(h, body_center(h, a));
    assert_eq!((lamp(h, a_lamp), lamp(h, c_lamp)), (false, true));
    assert!(level(h, first, 0) && !level(h, first, 1));
    // A and B: first.S is low again and first.C is high.
    click_at(h, body_center(h, b));
    assert!(!level(h, first, 0) && level(h, first, 1));
    assert_eq!((lamp(h, a_lamp), lamp(h, c_lamp)), (true, false));
}

#[test]
fn making_a_chip_can_be_undone_and_rejects_bad_names() {
    let h = &mut harness();
    build_half_adder(h, false);
    let parts = h.state().circuit.components().len();

    h.state_mut().ask_chip_name();
    h.run();
    h.get(By::new().role(Role::TextInput).label("Chip name"))
        .type_text("  ");
    h.run();
    h.get(By::new().role(Role::Button).label("Make chip"))
        .click();
    h.run();
    let _ = h.get_by_label_contains("Give the chip a name");
    assert_eq!(h.state().circuit.chips().len(), 0);
    h.key_press(Key::Escape);
    h.get_by_label("Cancel").click();
    h.run();

    make_chip_from_menu(h, "Half Adder");
    assert_eq!(h.state().circuit.components().len(), 1);
    h.state_mut().undo();
    h.run();
    assert_eq!(h.state().circuit.components().len(), parts);
    assert!(
        h.state().circuit.chips().is_empty(),
        "undo takes the definition back too"
    );
    h.state_mut().redo();
    h.run();
    assert_eq!(h.state().circuit.components().len(), 1);
    assert_eq!(h.state().circuit.chips().len(), 1);
}

#[test]
fn fixing_the_wiring_inside_one_copy_fixes_both_and_leaves_outside_wires_alone() {
    let h = &mut harness();
    let rig = two_chips_wired(h, true);
    let wires_before = h.state().circuit.wires().to_vec();

    // With the carry wired to the XOR by mistake, A alone shows a carry.
    flip(h, rig.a);
    assert!(level(h, rig.first, 0) && level(h, rig.first, 1), "the bug");
    flip(h, rig.a);

    open_inside(h, rig.second);
    assert_eq!(h.state().inside_chip(), Some("Half Adder"));
    assert_eq!(
        h.state().circuit.components().len(),
        6,
        "the canvas now shows the half adder's own parts"
    );
    let (_, and, _, carry) = inner_parts(h);
    drag(h, output_pin(h, and), input_pin(h, carry, 0));
    back_to_circuit(h);

    assert_eq!(h.state().inside_chip(), None);
    assert_eq!(h.state().circuit.components().len(), 7);
    assert_eq!(
        h.state().circuit.wires(),
        wires_before,
        "wires outside stay where they were"
    );

    // The copy that was never opened is fixed too.
    flip(h, rig.a);
    assert!(level(h, rig.first, 0) && !level(h, rig.first, 1));
    flip(h, rig.cin);
    // second adds 1 + 1: sum 0, carry 1.
    assert!(!lit(h, rig.sum_lamp) && lit(h, rig.carry_lamp));
    flip(h, rig.b);
    assert!(!level(h, rig.first, 0) && level(h, rig.first, 1));
    assert!(lit(h, rig.sum_lamp) && !lit(h, rig.carry_lamp));
}

#[test]
fn leaving_a_chip_is_one_undo_step_outside() {
    let h = &mut harness();
    let rig = two_chips_wired(h, true);
    open_inside(h, rig.first);
    let (_, and, _, carry) = inner_parts(h);
    drag(h, output_pin(h, and), input_pin(h, carry, 0));
    back_to_circuit(h);
    flip(h, rig.a);
    assert!(!level(h, rig.first, 1), "fixed");
    flip(h, rig.a);

    // Undo the flips first, then the edit inside.
    h.state_mut().undo();
    h.run();
    h.state_mut().undo();
    h.run();
    flip(h, rig.a);
    assert!(
        level(h, rig.first, 1),
        "the old wiring is back in every copy"
    );
}

#[test]
fn saving_while_inside_saves_the_edit_and_a_chip_without_pins_cannot_be_left() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("adders.json");
    let h = &mut harness();
    let rig = two_chips_wired(h, true);
    open_inside(h, rig.first);
    assert!(h.state().title().contains("inside Half Adder"));

    let (_, and, _, carry) = inner_parts(h);
    drag(h, output_pin(h, and), input_pin(h, carry, 0));
    assert!(h.state().has_unsaved_changes());
    assert!(h.state_mut().save_as(path.clone()));
    assert!(!h.state().has_unsaved_changes());
    let saved = logic_sim::file::load(&path).unwrap();
    assert_eq!(saved.chips().len(), 1);
    assert_eq!(saved.components().len(), 7, "the circuit around the chip");

    // Delete the last lamp that makes C an output and S too: no outputs left.
    let (_, _, sum, carry) = inner_parts(h);
    for lamp in [sum, carry] {
        h.state_mut().circuit.remove(lamp);
    }
    h.run();
    back_to_circuit(h);
    assert_eq!(h.state().inside_chip(), Some("Half Adder"), "still inside");
    assert!(
        h.query_all_by_label_contains("at least one lamp").count() >= 2,
        "the reason is on the banner and in the message"
    );
}

struct Adders {
    full: ComponentId,
    half: ComponentId,
    full_in: Vec<ComponentId>,
    half_in: Vec<ComponentId>,
    full_out: Vec<ComponentId>,
    half_out: Vec<ComponentId>,
}

/// A project with a Half Adder chip, a Full Adder chip made of two Half
/// Adders and an OR, and on the canvas one of each wired to switches and lamps.
fn adders_app() -> (logic_sim::LogicSimApp, Adders) {
    use logic_sim::circuit::{Circuit, InputPin, Pin};
    let out = |component, index| Pin::Output(OutputPin { component, index });
    let inp = |component, index| Pin::Input(InputPin { component, index });

    let mut half = Circuit::new();
    let a = half.add(ComponentKind::Switch, pos2(60.0, 60.0));
    let b = half.add(ComponentKind::Switch, pos2(60.0, 160.0));
    let xor = half.add(ComponentKind::Xor, pos2(200.0, 60.0));
    let and = half.add(ComponentKind::And, pos2(200.0, 160.0));
    let s = half.add(ComponentKind::Lamp, pos2(340.0, 60.0));
    let c = half.add(ComponentKind::Lamp, pos2(340.0, 160.0));
    half.rename(s, "S").unwrap();
    half.rename(c, "C").unwrap();
    for gate in [xor, and] {
        half.connect(out(a, 0), inp(gate, 0)).unwrap();
        half.connect(out(b, 0), inp(gate, 1)).unwrap();
    }
    half.connect(out(xor, 0), inp(s, 0)).unwrap();
    half.connect(out(and, 0), inp(c, 0)).unwrap();
    half.define_chip("Half Adder").unwrap();

    let mut full = half.empty_with_chips();
    let a = full.add(ComponentKind::Switch, pos2(60.0, 60.0));
    let b = full.add(ComponentKind::Switch, pos2(60.0, 160.0));
    let cin = full.add(ComponentKind::Switch, pos2(60.0, 300.0));
    full.rename(cin, "Cin").unwrap();
    let h1 = full.add_chip(0, pos2(180.0, 60.0)).unwrap();
    let h2 = full.add_chip(0, pos2(320.0, 160.0)).unwrap();
    let or = full.add(ComponentKind::Or, pos2(460.0, 240.0));
    let sum = full.add(ComponentKind::Lamp, pos2(560.0, 160.0));
    let cout = full.add(ComponentKind::Lamp, pos2(560.0, 300.0));
    full.rename(sum, "Sum").unwrap();
    full.rename(cout, "Cout").unwrap();
    full.connect(out(a, 0), inp(h1, 0)).unwrap();
    full.connect(out(b, 0), inp(h1, 1)).unwrap();
    full.connect(out(h1, 0), inp(h2, 0)).unwrap();
    full.connect(out(cin, 0), inp(h2, 1)).unwrap();
    full.connect(out(h1, 1), inp(or, 0)).unwrap();
    full.connect(out(h2, 1), inp(or, 1)).unwrap();
    full.connect(out(h2, 0), inp(sum, 0)).unwrap();
    full.connect(out(or, 0), inp(cout, 0)).unwrap();
    full.replace_with_chip("Full Adder").unwrap();

    let mut root = full.empty_with_chips();
    let full_chip = root.add_chip(1, pos2(200.0, 60.0)).unwrap();
    let half_chip = root.add_chip(0, pos2(200.0, 320.0)).unwrap();
    let wire = |chip, n: usize, m: usize, y: f32, root: &mut Circuit| {
        let ins: Vec<_> = (0..n)
            .map(|i| {
                let sw = root.add(ComponentKind::Switch, pos2(60.0, y + 60.0 * i as f32));
                root.connect(out(sw, 0), inp(chip, i)).unwrap();
                sw
            })
            .collect();
        let outs: Vec<_> = (0..m)
            .map(|i| {
                let lamp = root.add(ComponentKind::Lamp, pos2(380.0, y + 60.0 * i as f32));
                root.connect(out(chip, i), inp(lamp, 0)).unwrap();
                lamp
            })
            .collect();
        (ins, outs)
    };
    let (full_in, full_out) = wire(full_chip, 3, 2, 40.0, &mut root);
    let (half_in, half_out) = wire(half_chip, 2, 2, 320.0, &mut root);
    let mut app = logic_sim::LogicSimApp::default();
    app.circuit = root;
    (
        app,
        Adders {
            full: full_chip,
            half: half_chip,
            full_in,
            half_in,
            full_out,
            half_out,
        },
    )
}

fn depth_names(h: &H) -> Vec<String> {
    h.state()
        .inside_path()
        .iter()
        .map(|n| (*n).to_owned())
        .collect()
}

fn chip_ids(h: &H) -> Vec<ComponentId> {
    h.state()
        .circuit
        .components()
        .iter()
        .filter(|c| c.kind == ComponentKind::Chip)
        .map(|c| c.id)
        .collect()
}

fn buttons_called(h: &H, name: &str) -> usize {
    h.query_all(By::new().role(Role::Button).label(name))
        .count()
}

#[test]
fn drill_into_a_half_adder_inside_a_full_adder_and_come_back_a_level_at_a_time() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    let origin = h.state().to_screen(pos2(0.0, 0.0));

    open_inside(h, rig.full);
    assert_eq!(depth_names(h), ["Full Adder"]);
    assert_eq!(h.state().circuit.components().len(), 8);
    // A Full Adder can't be put in itself, a Half Adder can go in it.
    assert_eq!(buttons_called(h, "Full Adder"), 0);
    assert_eq!(buttons_called(h, "Half Adder"), 1);

    // A change made at this level, so there is something of mine to come back to.
    let (switch_a, h1) = {
        let c = &h.state().circuit;
        let a = c.components().iter().find(|c| c.label == "A").unwrap().id;
        (a, chip_ids(h)[0])
    };
    let before = h.state().circuit.component(switch_a).unwrap().pos;
    let from = body_center(h, switch_a);
    drag(h, from, from + egui::vec2(0.0, -30.0));
    let moved = h.state().circuit.component(switch_a).unwrap().pos;
    assert_ne!(moved, before);

    open_inside(h, h1);
    assert_eq!(depth_names(h), ["Full Adder", "Half Adder"]);
    assert_eq!(h.state().circuit.components().len(), 6);
    // Neither the Half Adder itself nor a Full Adder, which holds one, fits in a Half Adder.
    assert_eq!(buttons_called(h, "Half Adder"), 0);
    assert_eq!(buttons_called(h, "Full Adder"), 0);
    assert!(h.state().title().contains("Full Adder > Half Adder"));

    // Fix: the carry lamp reads the XOR (a deliberate change of behaviour).
    let (xor, _, _, carry) = inner_parts(h);
    drag(h, output_pin(h, xor), input_pin(h, carry, 0));

    back_to_circuit_named(h, "Back to Full Adder");
    assert_eq!(depth_names(h), ["Full Adder"]);
    assert_eq!(
        h.state().selection,
        Some(logic_sim::app::Selection::Component(h1)),
        "the chip I came from is still selected"
    );
    assert_eq!(h.state().circuit.components().len(), 8);
    assert_eq!(h.state().circuit.component(switch_a).unwrap().pos, moved);

    // Undo at this level takes back my move, not the change inside the chip.
    h.state_mut().undo();
    h.run();
    assert_eq!(h.state().circuit.component(switch_a).unwrap().pos, before);

    back_to_circuit(h);
    assert!(depth_names(h).is_empty());
    assert_eq!(
        h.state().to_screen(pos2(0.0, 0.0)),
        origin,
        "the view is where I left it"
    );

    // The change reached the Full Adder on the canvas and the bare Half Adder:
    // the carry of a Half Adder is now A xor B.
    h.state_mut().circuit.set_switch(rig.half_in[0], true);
    h.run();
    assert!(lit(h, rig.half_out[1]), "the lone Half Adder changed too");
    // A alone: the first Half Adder carries 1, so the Full Adder carries out.
    h.state_mut().circuit.set_switch(rig.full_in[0], true);
    h.run();
    assert!(lit(h, rig.full_out[1]));
    assert!(lit(h, rig.full_out[0]), "sum is still A xor B xor Cin");
}

fn back_to_circuit_named(h: &mut H, label: &str) {
    h.get(By::new().role(Role::Button).label(label)).click();
    h.run();
}

#[test]
fn undoing_in_the_circuit_after_a_visit_takes_the_whole_visit_back() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    open_inside(h, rig.full);
    let h1 = chip_ids(h)[0];
    open_inside(h, h1);
    let (xor, _, _, carry) = inner_parts(h);
    drag(h, output_pin(h, xor), input_pin(h, carry, 0));
    back_to_circuit_named(h, "Back to Full Adder");
    back_to_circuit(h);

    h.state_mut().undo();
    h.run();
    h.state_mut().circuit.set_switch(rig.half_in[0], true);
    h.run();
    assert!(
        !lit(h, rig.half_out[1]),
        "the old Half Adder is back everywhere"
    );
}

#[test]
fn quitting_to_a_new_circuit_from_two_levels_down_leaves_everything() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    open_inside(h, rig.full);
    let h1 = chip_ids(h)[0];
    open_inside(h, h1);
    assert_eq!(depth_names(h).len(), 2);
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains("New").click();
    h.run();
    // The project has not been saved, so New asks first.
    h.get_by_label("Don't save").click();
    h.run();
    assert!(depth_names(h).is_empty());
    assert!(h.state().circuit.components().is_empty());
}

fn pin(component: ComponentId, index: usize) -> OutputPin {
    OutputPin { component, index }
}

/// The Half Adder on the canvas with rows for its S and C, and the history
/// of flipping A, then B: S, C = 0 0, then 1 0, then 0 1.
fn watched_half_adder() -> (H, Adders) {
    let (app, rig) = adders_app();
    let mut h = harness_for(app);
    h.state_mut().show_in_timing(pin(rig.half, 0));
    h.state_mut().show_in_timing(pin(rig.half, 1));
    h.run();
    for switch in [rig.half_in[0], rig.half_in[1]] {
        let at = body_center(&h, switch);
        click_at(&mut h, at);
    }
    (h, rig)
}

fn levels_of(h: &H, name: &str) -> Vec<Option<u32>> {
    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    snapshot
        .rows
        .into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no row called {name}"))
        .values
}

#[test]
fn a_timing_row_stays_on_its_signal_when_the_chips_pins_change_places() {
    let (h, rig) = watched_half_adder();
    let h = &mut { h };
    let carry_before = levels_of(h, "Half Adder C");
    let sum_before = levels_of(h, "Half Adder S");
    assert_eq!(carry_before, [Some(0), Some(0), Some(1)]);
    assert_eq!(sum_before, [Some(0), Some(1), Some(0)]);
    let steps = h.state().timing.steps();

    // Move the C lamp above S inside the chip: Carry becomes output 0.
    open_inside(h, rig.half);
    let (_, _, _, carry) = inner_parts(h);
    h.state_mut().circuit.move_to(carry, pos2(340.0, 0.0));
    h.run();
    back_to_circuit(h);
    assert_eq!(
        h.state()
            .circuit
            .component(rig.half)
            .unwrap()
            .chip()
            .unwrap()
            .output_names(),
        ["C", "S"]
    );
    assert_eq!(
        h.state().timing.steps(),
        steps,
        "moving pins is not an edit of the wiring"
    );

    // The row called Carry still has Carry's history, and so has Sum's.
    assert_eq!(levels_of(h, "Half Adder C"), carry_before);
    assert_eq!(levels_of(h, "Half Adder S"), sum_before);
    assert_eq!(
        h.state().timing.signals(),
        [pin(rig.half, 1), pin(rig.half, 0)],
        "the rows now read the pins they moved to"
    );

    // It goes on following Carry: B off makes S=1, C=0.
    let at = body_center(h, rig.half_in[1]);
    click_at(h, at);
    assert_eq!(
        levels_of(h, "Half Adder C"),
        [Some(0), Some(0), Some(1), Some(0)]
    );
    assert_eq!(
        levels_of(h, "Half Adder S"),
        [Some(0), Some(1), Some(0), Some(1)]
    );

    // Asking why an old step was as it was still talks about the same signal.
    let carry_row = h
        .state()
        .timing
        .signals()
        .iter()
        .position(|p| *p == pin(rig.half, 0))
        .unwrap();
    let lines = h.state().timing.explanation_lines(carry_row, 2).unwrap();
    assert!(lines[0].starts_with("Half Adder C is high"), "{lines:?}");
}

#[test]
fn deleting_a_pin_leaves_its_row_marked_removed_instead_of_showing_another_signal() {
    let (h, rig) = watched_half_adder();
    let h = &mut { h };
    let carry_before = levels_of(h, "Half Adder C");
    let sum_before = levels_of(h, "Half Adder S");
    let steps = h.state().timing.steps();

    // Delete S, the first pin, so that C moves up into its place.
    open_inside(h, rig.half);
    let (_, _, sum, _) = inner_parts(h);
    h.state_mut().circuit.remove(sum);
    h.run();
    back_to_circuit(h);
    assert_eq!(
        h.state()
            .circuit
            .component(rig.half)
            .unwrap()
            .chip()
            .unwrap()
            .output_names(),
        ["C"]
    );

    // The Carry row is still Carry, and picks up the Carry history rather than Sum's.
    let carry_now = levels_of(h, "Half Adder C");
    assert_eq!(&carry_now[..carry_before.len()], &carry_before[..]);
    // The Sum row says it was removed, keeps what it had, and shows nothing after.
    let sum_now = levels_of(h, "Half Adder S (removed)");
    assert_eq!(&sum_now[..sum_before.len()], &sum_before[..]);
    assert!(
        sum_now[sum_before.len()..].iter().all(|v| v.is_none()),
        "{sum_now:?}"
    );
    assert_eq!(
        h.state().timing.steps(),
        steps + 1,
        "the removal is a step of its own"
    );
    let edit = h.state().timing.edit_at(steps + 1).unwrap().to_owned();
    assert!(edit.contains("Removed output S of Half Adder"), "{edit}");
    assert_eq!(
        h.state().timing.signals(),
        [pin(rig.half, 0)],
        "only Carry is live"
    );
    assert!(!h.state().timing.contains(pin(rig.half, 1)));

    // Flipping on: Carry keeps being recorded, the removed row stays empty.
    let at = body_center(h, rig.half_in[1]);
    click_at(h, at);
    let carry_after = levels_of(h, "Half Adder C");
    assert_eq!(carry_after.last(), Some(&Some(0)), "A=1, B=0: no carry");
    let sum_after = levels_of(h, "Half Adder S (removed)");
    assert_eq!(sum_after.last(), Some(&None));
    assert_eq!(sum_after.len(), carry_after.len());
}

#[test]
fn undoing_the_removal_brings_the_row_back() {
    let (h, rig) = watched_half_adder();
    let h = &mut { h };
    open_inside(h, rig.half);
    let (_, _, sum, _) = inner_parts(h);
    h.state_mut().circuit.remove(sum);
    h.run();
    back_to_circuit(h);
    assert!(h.state().timing.signals().len() == 1);
    h.state_mut().undo();
    h.run();
    let names: Vec<_> = h
        .state()
        .timing
        .snapshot(&h.state().circuit)
        .unwrap()
        .rows
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, ["Half Adder S", "Half Adder C"]);
    assert_eq!(
        h.state().timing.signals(),
        [pin(rig.half, 0), pin(rig.half, 1)]
    );
}

/// The adders project plus an early test chip nobody uses.
fn adders_with_a_test_chip() -> (logic_sim::LogicSimApp, Adders) {
    let (mut app, rig) = adders_app();
    let mut scratch = app.circuit.empty_with_chips();
    scratch.add(ComponentKind::Switch, pos2(0.0, 0.0));
    scratch.add(ComponentKind::Lamp, pos2(100.0, 0.0));
    app.circuit
        .add_chip_definition("Test chip", &scratch)
        .unwrap();
    (app, rig)
}

fn open_chip_details(h: &mut H, name: &str) {
    h.get_by_label("Chip").click();
    h.run();
    h.get(
        By::new()
            .role(Role::Button)
            .label(&format!("{name}\u{2026}")),
    )
    .click();
    h.run();
}

fn links_called(h: &H, name: &str) -> usize {
    h.query_all(By::new().role(Role::Link).label(name)).count()
}

fn chip_names(h: &H) -> Vec<String> {
    h.state()
        .circuit
        .chips()
        .iter()
        .map(|d| d.name().to_owned())
        .collect()
}

#[test]
fn an_unused_chip_can_be_removed_and_the_toolbar_loses_it() {
    let (app, _) = adders_with_a_test_chip();
    let h = &mut harness_for(app);
    assert_eq!(buttons_called(h, "Test chip"), 1);

    open_chip_details(h, "Test chip");
    let _ = h.get_by_label_contains("It isn't used anywhere");
    let _ = h.get_by_label_contains("Inputs: A. Outputs: Y1.");
    h.get(By::new().role(Role::Button).label("Remove chip"))
        .click();
    h.run();

    assert_eq!(chip_names(h), ["Half Adder", "Full Adder"]);
    assert_eq!(buttons_called(h, "Test chip"), 0, "off the toolbar");
    // It's an edit like any other.
    assert!(h.state().has_unsaved_changes());
    h.state_mut().undo();
    h.run();
    assert_eq!(chip_names(h), ["Half Adder", "Full Adder", "Test chip"]);
}

#[test]
fn a_chip_in_use_shows_where_before_anything_can_go() {
    let (app, rig) = adders_with_a_test_chip();
    let h = &mut harness_for(app);
    let parts = h.state().circuit.components().len();

    open_chip_details(h, "Half Adder");
    let _ = h.get_by_label("On the canvas:");
    let _ = h.get_by_label("Inside Full Adder:");
    assert_eq!(
        links_called(h, "Half Adder"),
        2,
        "the canvas copy and the first inside"
    );
    assert_eq!(links_called(h, "Half Adder 2"), 1);
    let remove = h.get(By::new().role(Role::Button).label("Remove chip"));
    assert!(remove.accesskit_node().is_disabled());
    // Even asking directly changes nothing.
    let places = h
        .state_mut()
        .remove_chip_definition("Half Adder")
        .unwrap_err();
    assert_eq!(places.len(), 2);
    assert_eq!(chip_names(h), ["Half Adder", "Full Adder", "Test chip"]);
    assert_eq!(h.state().circuit.components().len(), parts);
    h.get(By::new().role(Role::Button).label("Close")).click();
    h.run();

    // The Full Adder is on the canvas too.
    open_chip_details(h, "Full Adder");
    let _ = h.get_by_label("On the canvas:");
    assert_eq!(links_called(h, "Full Adder"), 1);
    h.get(By::new().role(Role::Button).label("Close")).click();
    h.run();

    // Take the Full Adder off the canvas: the Half Adder inside it is then
    // used only by a chip that isn't used itself, and the box says so.
    h.state_mut().circuit.remove(rig.full);
    h.run();
    open_chip_details(h, "Half Adder");
    let _ = h.get_by_label_contains("Full Adder is not used anywhere");
    h.get(By::new().role(Role::Button).label("Close")).click();
    h.run();
}

#[test]
fn removing_in_the_right_order_takes_a_chip_and_what_it_held() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    h.state_mut().circuit.remove(rig.full);
    h.state_mut().circuit.remove(rig.half);
    h.run();
    for name in ["Full Adder", "Half Adder"] {
        open_chip_details(h, name);
        h.get(By::new().role(Role::Button).label("Remove chip"))
            .click();
        h.run();
    }
    assert!(chip_names(h).is_empty());
    assert_eq!(buttons_called(h, "Full Adder"), 0);
    assert_eq!(buttons_called(h, "Half Adder"), 0);

    // And the saved file no longer mentions them.
    let json = logic_sim::file::to_json(&h.state().circuit);
    assert!(
        !json.contains("Half Adder") && !json.contains("\"chips\""),
        "{json}"
    );
}

#[test]
fn chip_details_are_not_offered_while_a_chip_is_open() {
    let (app, rig) = adders_with_a_test_chip();
    let h = &mut harness_for(app);
    open_inside(h, rig.half);
    h.get_by_label("Chip").click();
    h.run();
    let entry = h.get(By::new().role(Role::Button).label("Test chip\u{2026}"));
    assert!(entry.accesskit_node().is_disabled());
    assert!(h.state_mut().remove_chip_definition("Test chip").is_err());
}

fn selected_label(h: &H) -> Option<String> {
    match h.state().selection {
        Some(logic_sim::app::Selection::Component(id)) => {
            h.state().circuit.component(id).map(|c| c.label.clone())
        }
        _ => None,
    }
}

fn is_chip_of(h: &H, id: ComponentId, name: &str) -> bool {
    h.state()
        .circuit
        .component(id)
        .and_then(|c| c.chip())
        .is_some_and(|d| d.name() == name)
}

#[test]
fn choosing_the_second_half_adder_inside_the_full_adder_takes_me_there_with_it_selected() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    open_chip_details(h, "Half Adder");
    h.get(By::new().role(Role::Link).label("Half Adder 2"))
        .click();
    h.run();

    assert_eq!(h.state().inside_path(), ["Full Adder"]);
    assert_eq!(selected_label(h).as_deref(), Some("Half Adder 2"));
    let Some(logic_sim::app::Selection::Component(id)) = h.state().selection else {
        panic!("nothing selected");
    };
    assert!(is_chip_of(h, id, "Half Adder"));
    assert_eq!(
        Some(id),
        chip_ids(h).get(1).copied(),
        "not the first Half Adder in the Full Adder, the second"
    );
    // The dialog is gone and the copy is on screen.
    assert_eq!(buttons_called(h, "Remove chip"), 0);
    let at = body_center(h, id);
    assert!(h.ctx.content_rect().contains(at), "{at:?} is in view");

    // Back to where I was.
    back_to_circuit(h);
    assert!(h.state().inside_path().is_empty());
    assert!(h.state().circuit.component(rig.half).is_some());
}

#[test]
fn choosing_the_copy_on_the_canvas_selects_it_there() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    open_chip_details(h, "Half Adder");
    let links: Vec<_> = h
        .query_all(By::new().role(Role::Link).label("Half Adder"))
        .collect();
    // The canvas comes first in the list.
    links[0].click();
    h.run();
    assert!(h.state().inside_path().is_empty());
    assert_eq!(
        h.state().selection,
        Some(logic_sim::app::Selection::Component(rig.half))
    );
}

#[test]
fn a_copy_inside_a_chip_nobody_placed_can_still_be_reached() {
    let (app, rig) = adders_app();
    let h = &mut harness_for(app);
    h.state_mut().circuit.remove(rig.full);
    h.run();
    open_chip_details(h, "Half Adder");
    let _ = h.get_by_label_contains("Full Adder is not used anywhere");
    h.get(By::new().role(Role::Link).label("Half Adder 2"))
        .click();
    h.run();
    assert_eq!(h.state().inside_path(), ["Full Adder"]);
    assert_eq!(selected_label(h).as_deref(), Some("Half Adder 2"));
}

#[test]
fn going_to_a_copy_works_on_a_circuit_that_was_saved_and_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("adders.json");
    let (app, _) = adders_app();
    let mut app = app;
    assert!(app.save_as(path.clone()));
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("\"version\": 2"));

    // The file reads back and writes out exactly the same.
    let loaded = logic_sim::file::load(&path).unwrap();
    assert_eq!(logic_sim::file::to_json(&loaded), saved);
    assert_eq!(loaded.chips().len(), 2);

    // Open it in a fresh window and follow a link to the second Half Adder.
    let h = &mut harness_for(logic_sim::LogicSimApp::open_file(path.clone()));
    assert_eq!(h.state().path(), Some(path.as_path()));
    assert!(!h.state().has_unsaved_changes());
    open_chip_details(h, "Half Adder");
    h.get(By::new().role(Role::Link).label("Half Adder 2"))
        .click();
    h.run();
    assert_eq!(h.state().inside_path(), ["Full Adder"]);
    assert_eq!(selected_label(h).as_deref(), Some("Half Adder 2"));
    let Some(logic_sim::app::Selection::Component(id)) = h.state().selection else {
        panic!("nothing selected");
    };
    assert!(is_chip_of(h, id, "Half Adder"));
    assert!(!h.state().has_unsaved_changes(), "looking is not an edit");

    // Dive one level further, come all the way back, and the file is as it was.
    open_inside(h, id);
    assert_eq!(h.state().inside_path(), ["Full Adder", "Half Adder"]);
    back_to_circuit_named(h, "Back to Full Adder");
    back_to_circuit(h);
    assert!(!h.state().has_unsaved_changes(), "visiting changed nothing");
    assert!(h.state_mut().save_as(path.clone()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
}
