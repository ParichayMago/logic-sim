//! Saving the timing diagram as a PNG.

mod common;

use common::*;
use egui::pos2;
use egui_kittest::kittest::{By, NodeT, Queryable};
use logic_sim::LogicSimApp;
use logic_sim::circuit::{ComponentId, ComponentKind, OutputPin};
use logic_sim::export;
use logic_sim::layout;

fn out(id: ComponentId, index: usize) -> OutputPin {
    OutputPin {
        component: id,
        index,
    }
}

/// CLK drives a D flip-flop whose Q' feeds its own D, so Q is CLK divided by two.
fn divider(steps: usize) -> (H, ComponentId, ComponentId) {
    divider_in(harness(), steps)
}

fn divider_in(mut h: H, steps: usize) -> (H, ComponentId, ComponentId) {
    let clk = place(&mut h, ComponentKind::Clock, pos2(100.0, 100.0));
    let ff = place(&mut h, ComponentKind::Dff, pos2(300.0, 140.0));
    let (from, to) = (
        output_pin(&h, clk),
        input_pin(&h, ff, ComponentKind::DFF_CLK),
    );
    drag(&mut h, from, to);
    let c = h.state().circuit.component(ff).unwrap();
    let qn = h
        .state()
        .to_screen(layout::output_pin_pos(c, ComponentKind::DFF_QN));
    let d = input_pin(&h, ff, ComponentKind::DFF_D);
    drag(&mut h, qn, d);
    for pin in [out(clk, 0), out(ff, 0), out(ff, 1)] {
        h.state_mut().show_in_timing(pin);
    }
    for _ in 0..steps {
        h.state_mut().circuit.step_clock(clk);
        h.state_mut().timing_step();
    }
    h.run();
    (h, clk, ff)
}

fn decode(path: &std::path::Path) -> (png::OutputInfo, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    (info, buf)
}

#[test]
fn the_png_is_dark_lines_on_white_with_the_waveforms_in_the_right_places() {
    let (mut h, _, _) = divider(12);
    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    let (picture, g) = export::render(&snapshot);

    assert_eq!(picture.pixel(0, 0), 255, "white background");
    assert_eq!(picture.pixel(picture.width - 1, picture.height - 1), 255);
    assert!(picture.pixels.contains(&0), "dark lines");

    // CLK is high in odd steps: low at step 0, high at step 1, and so on.
    let mid = |column: usize| g.column_left(column) + g.column_width / 2.0;
    let dark = |x: f32, y: f32| picture.pixel(x as u32, y as u32) < 80;
    assert!(dark(mid(0), g.low_y(0)));
    assert!(!dark(mid(0), g.high_y(0)));
    assert!(dark(mid(1), g.high_y(0)));
    assert!(!dark(mid(1), g.low_y(0)));
    // Q' is always the opposite of Q.
    for column in 0..13 {
        assert_eq!(
            dark(mid(column), g.high_y(1)),
            dark(mid(column), g.low_y(2)),
            "Q and Q' differ in column {column}"
        );
    }
    // A step the wave rises at has a vertical edge on the column's left side.
    let edge = g.column_left(1);
    let between = (g.high_y(0) + g.low_y(0)) / 2.0;
    assert!(dark(edge, between));
    assert!(!dark(mid(1), between));

    // The names and step numbers are drawn in the margin and the axis.
    let non_white_in = |x0: f32, x1: f32, y0: f32, y1: f32| {
        (y0 as u32..y1 as u32)
            .flat_map(|y| (x0 as u32..x1 as u32).map(move |x| (x, y)))
            .any(|(x, y)| picture.pixel(x, y) < 128)
    };
    for row in 0..3 {
        let top = g.rows_top + row as f32 * g.row_height;
        assert!(
            non_white_in(0.0, g.plot_left - 10.0, top, top + g.row_height),
            "row {row} has its name"
        );
    }
    assert!(non_white_in(
        g.column_left(10),
        g.column_left(11),
        g.rows_top - 36.0,
        g.rows_top - 8.0
    ));
    h.run();
}

#[test]
fn every_step_is_numbered_when_it_fits_and_thinned_out_when_it_does_not() {
    let (h, _, _) = divider(20);
    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    assert_eq!(export::render(&snapshot).1.label_every, 1);

    let (h, _, _) = divider(300);
    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    let (picture, g) = export::render(&snapshot);
    assert!(g.label_every > 1);
    assert!(picture.width < 4000, "stays a printable size");
}

#[test]
fn markers_are_drawn_with_their_steps() {
    let (mut h, _, _) = divider(30);
    let plain = export::render(&h.state().timing.snapshot(&h.state().circuit).unwrap()).0;
    h.state_mut().timing.click_step(11);
    h.state_mut().timing.click_step(18);
    let marked = export::render(&h.state().timing.snapshot(&h.state().circuit).unwrap()).0;
    assert!(marked.height > plain.height, "room for the marker labels");
}

#[test]
fn export_writes_a_grayscale_png_and_adds_the_extension() {
    let (mut h, _, _) = divider(12);
    let dir = tempfile::tempdir().unwrap();
    assert!(h.state_mut().export_png(dir.path().join("lab")));
    let (info, pixels) = decode(&dir.path().join("lab.png"));
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    assert!(info.width > 400 && info.height > 150);
    assert_eq!(pixels[0], 255);
}

#[test]
fn nothing_to_export_without_signals() {
    let mut h = harness();
    let dir = tempfile::tempdir().unwrap();
    assert!(!h.state_mut().export_png(dir.path().join("empty.png")));
    assert!(h.state().error().is_some());
    assert!(!dir.path().join("empty.png").exists());
}

#[test]
fn an_unwritable_path_reports_an_error() {
    let (mut h, _, _) = divider(3);
    let dir = tempfile::tempdir().unwrap();
    assert!(
        !h.state_mut()
            .export_png(dir.path().join("missing/dir/x.png"))
    );
    assert!(h.state().error().unwrap().contains("Couldn't save"));
}

#[test]
fn export_png_asks_for_a_file_and_suggests_a_name_from_the_circuit() {
    let dir = tempfile::tempdir().unwrap();
    let app = LogicSimApp::open_file(dir.path().join("counter.json"));
    let (mut h, _, _) = divider_in(harness_with_file_dialog(app), 8);

    h.get_by_label("Export PNG\u{2026}").click();
    h.run();
    h.get(
        By::new()
            .role(egui::accesskit::Role::TextInput)
            .value("counter-timing.png"),
    )
    .set_text_value_accesskit("report");
    h.run();
    h.get(
        By::new()
            .role(egui::accesskit::Role::Button)
            .label_contains("Save"),
    )
    .click();
    h.run();

    assert_eq!(h.state().error(), None);
    let (info, _) = decode(&dir.path().join("report.png"));
    assert_eq!(info.color_type, png::ColorType::Grayscale);
}

/// Writes a sample picture for looking at by eye: `PREVIEW_PNG=/tmp/x.png cargo test preview`.
#[test]
fn preview() {
    let Ok(path) = std::env::var("PREVIEW_PNG") else {
        return;
    };
    let steps = std::env::var("PREVIEW_STEPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let (mut h, _, _) = divider(steps);
    h.state_mut().timing.click_step(11);
    h.state_mut().timing.click_step(18);
    assert!(h.state_mut().export_png(path.into()));
}

#[test]
fn wiring_edits_are_tagged_on_the_trace_and_listed_in_a_key() {
    use logic_sim::circuit::InputPin;

    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.state_mut().show_in_timing(out(lab.a, 0));
    h.run();
    let a = body_center(&h, lab.a);
    click_at(&mut h, a);
    // One edit that cuts both wires into the XOR, then an undo that restores them.
    for index in 0..2 {
        h.state_mut().circuit.disconnect(InputPin {
            component: lab.gate,
            index,
        });
    }
    h.run();
    h.state_mut().undo();
    h.run();
    assert_eq!(h.state().timing.steps(), 3);

    let mut snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    let (with, g) = export::render(&snapshot);
    assert_eq!(
        g.key_lines,
        [
            "Wiring edits",
            "E1  Step 2: Cut the wire from A into XOR 1 input 1",
            "            Cut the wire from B into XOR 1 input 2",
            "E2  Step 3: Added a wire from A into XOR 1 input 1",
            "            Added a wire from B into XOR 1 input 2",
        ]
    );
    let key_chars = g.key_lines.iter().map(|l| l.chars().count()).max().unwrap();
    assert!(
        with.width as f32 >= key_chars as f32 * 8.0 + 48.0,
        "the picture is wide enough for the key"
    );

    snapshot.edits.iter_mut().for_each(|e| *e = None);
    let (without, g0) = export::render(&snapshot);
    assert!(g0.key_lines.is_empty());
    assert!(with.height > without.height + 4 * 28, "room for the key");
    assert!(g.rows_top > g0.rows_top, "a strip for the tags");

    // Between the rows' own lines, the edit's dashed line is the only thing
    // at the edit's column edge.
    let ink_at = |p: &export::Picture, g: &export::Geometry, column: usize| {
        let x = g.column_left(column) as u32;
        let y0 = (g.rows_top + g.row_height + 2.0) as u32;
        let y1 = (g.high_y(1) - 4.0) as u32;
        (y0..y1).filter(|&y| p.pixel(x, y) < 120).count()
    };
    assert!(ink_at(&with, &g, 2) > 0, "dashed line at the first edit");
    assert!(ink_at(&with, &g, 3) > 0, "dashed line at the second edit");
    assert_eq!(ink_at(&with, &g, 1), 0, "none at a plain step");
    assert_eq!(ink_at(&without, &g0, 2), 0);

    // The key itself is ink under the rows.
    let key_top = (g.rows_top + 2.0 * g.row_height) as u32 + 10;
    let key_ink = (key_top..with.height)
        .flat_map(|y| (0..with.width).map(move |x| (x, y)))
        .filter(|&(x, y)| with.pixel(x, y) < 80)
        .count();
    assert!(
        key_ink > 500,
        "the key is written out: {key_ink} dark pixels"
    );
}

/// Like `preview`, with wiring edits among the steps:
/// `PREVIEW_EDITS_PNG=/tmp/e.png cargo test preview_edits`.
#[test]
fn preview_edits() {
    use logic_sim::circuit::InputPin;
    let Ok(path) = std::env::var("PREVIEW_EDITS_PNG") else {
        return;
    };
    let mut h = harness();
    let lab = build_xor_lab(&mut h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.state_mut().show_in_timing(out(lab.a, 0));
    h.state_mut().show_in_timing(out(lab.b, 0));
    h.run();
    let (a, b) = (body_center(&h, lab.a), body_center(&h, lab.b));
    click_at(&mut h, a);
    click_at(&mut h, b);
    h.state_mut().circuit.disconnect(InputPin {
        component: lab.gate,
        index: 0,
    });
    h.run();
    click_at(&mut h, a);
    click_at(&mut h, b);
    h.state_mut().undo();
    h.run();
    click_at(&mut h, a);
    assert!(h.state_mut().export_png(path.into()));
}

/// A, B -> XOR -> Y1 with two wiring edits among the clicks: A's wire is cut at
/// step 3 and put back at step 5.
fn lab_with_two_edits(h: &mut H) {
    use logic_sim::circuit::{InputPin, Pin};
    let lab = build_xor_lab(h);
    h.state_mut().show_in_timing(out(lab.lamp, 0));
    h.state_mut().show_in_timing(out(lab.a, 0));
    h.run();
    let (a, b) = (body_center(h, lab.a), body_center(h, lab.b));
    click_at(h, a);
    click_at(h, b);
    let pin = InputPin {
        component: lab.gate,
        index: 0,
    };
    h.state_mut().circuit.disconnect(pin);
    h.run();
    click_at(h, a);
    h.state_mut()
        .circuit
        .connect(Pin::Output(out(lab.a, 0)), Pin::Input(pin))
        .unwrap();
    h.run();
    click_at(h, b);
    click_at(h, a);
    assert_eq!(h.state().timing.steps(), 7);
}

#[test]
fn the_interval_between_the_markers_keeps_its_step_numbers_and_only_its_edits() {
    let mut h = harness();
    lab_with_two_edits(&mut h);
    let whole = h.state().timing.snapshot(&h.state().circuit).unwrap();
    assert_eq!(whole.first_step, 0);
    assert_eq!(whole.rows[0].values.len(), 8);

    // B before A makes no difference; both ends are included.
    h.state_mut().timing.click_step(6);
    h.state_mut().timing.click_step(4);
    let snapshot = h
        .state()
        .timing
        .snapshot_between_markers(&h.state().circuit)
        .unwrap();
    assert_eq!(snapshot.first_step, 4);
    assert_eq!(snapshot.markers, [Some(6), Some(4)]);
    for (row, all) in snapshot.rows.iter().zip(&whole.rows) {
        assert_eq!(row.values, all.values[4..=6]);
    }
    assert_eq!(
        snapshot.edits,
        [
            None,
            Some("Added a wire from A into XOR 1 input 1".to_owned()),
            None
        ]
    );
    let (picture, g) = export::render(&snapshot);
    assert_eq!(
        g.key_lines,
        [
            "Wiring edits",
            "E1  Step 5: Added a wire from A into XOR 1 input 1"
        ],
        "the cut at step 3 is outside the interval"
    );
    assert!(picture.pixels.contains(&0));

    // An interval with no edit has no key at all.
    h.state_mut().timing.click_step(6);
    h.state_mut().timing.click_step(4);
    h.state_mut().timing.click_step(1);
    h.state_mut().timing.click_step(2);
    let quiet = h
        .state()
        .timing
        .snapshot_between_markers(&h.state().circuit)
        .unwrap();
    assert_eq!(quiet.first_step, 1);
    assert!(export::render(&quiet).1.key_lines.is_empty());

    // Both markers are needed.
    h.get_by_label("Clear markers").click();
    h.run();
    h.state_mut().timing.click_step(3);
    assert!(
        h.state()
            .timing
            .snapshot_between_markers(&h.state().circuit)
            .is_none()
    );
}

#[test]
fn export_a_b_asks_for_a_file_named_for_the_steps_and_writes_only_the_interval() {
    let dir = tempfile::tempdir().unwrap();
    let app = LogicSimApp::open_file(dir.path().join("lab.json"));
    let mut h = harness_with_file_dialog(app);
    lab_with_two_edits(&mut h);

    assert!(
        h.get_by_label("Export A-B PNG\u{2026}")
            .accesskit_node()
            .is_disabled(),
        "needs both markers"
    );
    h.state_mut().timing.click_step(3);
    h.run();
    assert!(
        h.get_by_label("Export A-B PNG\u{2026}")
            .accesskit_node()
            .is_disabled()
    );
    h.state_mut().timing.click_step(6);
    h.run();

    h.get_by_label("Export A-B PNG\u{2026}").click();
    h.run();
    h.get(
        By::new()
            .role(egui::accesskit::Role::TextInput)
            .value("lab-timing-steps-3-6.png"),
    )
    .set_text_value_accesskit("interval");
    h.run();
    h.get(
        By::new()
            .role(egui::accesskit::Role::Button)
            .label_contains("Save"),
    )
    .click();
    h.run();
    assert_eq!(h.state().error(), None);

    let (info, _) = decode(&dir.path().join("interval.png"));
    let whole = h.state().timing.snapshot(&h.state().circuit).unwrap();
    let (whole_picture, _) = export::render(&whole);
    assert!(
        info.width < whole_picture.width,
        "{} columns fewer than the whole diagram",
        whole.rows[0].values.len() - 4
    );
}
