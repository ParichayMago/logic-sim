//! A row that shows several signals as one number, like the count on a lab sheet.

mod common;

use common::*;
use egui_kittest::kittest::Queryable;
use logic_sim::LogicSimApp;
use logic_sim::circuit::{ComponentId, ComponentKind, InputPin, OutputPin, Pin};
use logic_sim::export;
use logic_sim::timing::{BusFormat, value_text};

fn out(id: ComponentId, index: usize) -> OutputPin {
    OutputPin {
        component: id,
        index,
    }
}

struct Counter {
    clk: ComponentId,
    /// Y1 is the lowest bit.
    y: [ComponentId; 3],
}

/// A 3-bit ripple counter: each stage toggles, the next one is clocked by the
/// previous stage's Q', and the lamps Y1, Y2, Y3 show Q of each stage.
fn counter_app() -> (LogicSimApp, Counter) {
    let mut app = LogicSimApp::default();
    let c = &mut app.circuit;
    let clk = c.add(ComponentKind::Clock, egui::pos2(40.0, 40.0));
    let mut ys = Vec::new();
    let mut clock_from = out(clk, 0);
    for stage in 0..3 {
        let x = 160.0 + stage as f32 * 200.0;
        let ff = c.add(ComponentKind::Dff, egui::pos2(x, 100.0));
        let lamp = c.add(ComponentKind::Lamp, egui::pos2(x, 260.0));
        let input = |index| {
            Pin::Input(InputPin {
                component: ff,
                index,
            })
        };
        c.connect(Pin::Output(clock_from), input(ComponentKind::DFF_CLK))
            .unwrap();
        c.connect(
            Pin::Output(out(ff, ComponentKind::DFF_QN)),
            input(ComponentKind::DFF_D),
        )
        .unwrap();
        c.connect(
            Pin::Output(out(ff, ComponentKind::DFF_Q)),
            Pin::Input(InputPin {
                component: lamp,
                index: 0,
            }),
        )
        .unwrap();
        clock_from = out(ff, ComponentKind::DFF_QN);
        ys.push(lamp);
    }
    let y = [ys[0], ys[1], ys[2]];
    (app, Counter { clk, y })
}

fn run(h: &mut H, lab: &Counter, steps: usize) {
    for _ in 0..steps {
        h.state_mut().circuit.step_clock(lab.clk);
        h.state_mut().timing_step();
    }
    h.run();
}

fn bits(lab: &Counter) -> Vec<OutputPin> {
    vec![out(lab.y[2], 0), out(lab.y[1], 0), out(lab.y[0], 0)]
}

#[test]
fn a_bus_row_counts_from_0_to_7_with_the_top_bit_first() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    assert_eq!(label(&h, lab.y[0]), "Y1");
    assert_eq!(label(&h, lab.y[2]), "Y3");
    h.state_mut().show_bus_in_timing(bits(&lab));
    run(&mut h, &lab, 16);

    let values = h.state().timing.bus_values(&bits(&lab)).unwrap();
    let expected: Vec<Option<u32>> = (0..=16u32).map(|step| Some(step.div_ceil(2) % 8)).collect();
    assert_eq!(values, expected);

    // The same bits the other way round read differently, so the order matters.
    let mut reversed = bits(&lab);
    reversed.reverse();
    h.state_mut().show_bus_in_timing(reversed.clone());
    run(&mut h, &lab, 4);
    let values = h.state().timing.bus_values(&reversed).unwrap();
    assert_eq!(&values[17..], [Some(4), Some(4), Some(2), Some(2)]);
}

#[test]
fn a_bus_is_built_in_the_menu_by_ticking_from_the_top_bit() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.get_by_label("Add bus").click();
    h.run();
    for name in ["Y3", "Y2", "Y1"] {
        h.get_by_label(name).click();
        h.run();
    }
    h.get_by_label("Add row").click();
    h.run();
    assert_eq!(h.state().timing.buses(), [bits(&lab)]);
    assert!(h.state().timing.signals().is_empty());

    run(&mut h, &lab, 6);
    assert_eq!(
        h.state().timing.value_at(0, 6),
        Some(3),
        "step 6 is the third rising edge"
    );
}

#[test]
fn a_bus_needs_two_bits_and_goes_away_with_a_part() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.state_mut().show_bus_in_timing(vec![out(lab.y[0], 0)]);
    assert_eq!(h.state().timing.rows(), 0);
    h.state_mut().show_bus_in_timing(bits(&lab));
    h.state_mut().show_bus_in_timing(bits(&lab));
    assert_eq!(h.state().timing.rows(), 1, "the same bus isn't added twice");
    h.state_mut().circuit.remove(lab.y[1]);
    h.run();
    assert_eq!(h.state().timing.rows(), 0);
}

#[test]
fn clear_keeps_the_bus_and_markers_read_it_as_a_number() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.state_mut().show_bus_in_timing(bits(&lab));
    run(&mut h, &lab, 8);
    h.state_mut().timing.click_step(7);
    h.run();
    h.get_by_label_contains("A at step 7: Y3 Y2 Y1=4").hover();
    h.get_by_label("Clear").click();
    h.run();
    assert_eq!(h.state().timing.buses(), [bits(&lab)]);
    assert_eq!(h.state().timing.value_at(0, 0), Some(4));
}

#[test]
fn the_png_has_a_bus_row_with_the_count_written_in_it() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.state_mut().show_bus_in_timing(bits(&lab));
    for pin in bits(&lab).into_iter().rev() {
        h.state_mut().show_in_timing(pin);
    }
    run(&mut h, &lab, 16);
    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    assert_eq!(snapshot.rows[0].name, "Y3 Y2 Y1");
    assert_eq!(snapshot.rows[0].bits, 3);
    let (picture, g) = export::render(&snapshot);

    let dark = |x: f32, y: f32| picture.pixel(x as u32, y as u32) < 80;
    let column_dark = |column: usize, row: usize, y: f32| {
        let _ = row;
        dark(g.column_left(column) + g.column_width / 2.0, y)
    };
    // The shape's top and bottom edges run through the middle of each value;
    // a signal row has just one of the two.
    for column in [1, 4, 9] {
        assert!(column_dark(column, 0, g.high_y(0)), "top edge at {column}");
        assert!(
            column_dark(column, 0, g.low_y(0)),
            "bottom edge at {column}"
        );
    }
    // Digits are written between the edges.
    let ink_between = (g.high_y(0) as u32 + 6..g.low_y(0) as u32 - 6).any(|y| {
        (g.column_left(3) as u32 + 4..g.column_left(5) as u32 - 4)
            .any(|x| picture.pixel(x, y) < 128)
    });
    assert!(ink_between, "the number is written in the row");
}

#[test]
fn binary_text_keeps_every_leading_zero() {
    assert_eq!(value_text(3, BusFormat::Binary, Some(1)), "001");
    assert_eq!(value_text(3, BusFormat::Binary, Some(0)), "000");
    assert_eq!(value_text(3, BusFormat::Binary, Some(5)), "101");
    assert_eq!(value_text(4, BusFormat::Binary, Some(2)), "0010");
    assert_eq!(value_text(3, BusFormat::Decimal, Some(1)), "1");
    assert_eq!(value_text(1, BusFormat::Binary, Some(1)), "1");
    assert_eq!(value_text(3, BusFormat::Binary, None), "\u{2013}");
}

#[test]
fn a_bus_switches_format_and_keeps_the_choice() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.state_mut().show_bus_in_timing(bits(&lab));
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Decimal));
    run(&mut h, &lab, 8);
    h.state_mut().timing.click_step(7);
    h.run();
    h.get_by_label_contains("Y3 Y2 Y1=4").hover();

    h.get_by_label("dec").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Binary));
    h.get_by_label_contains("Y3 Y2 Y1=100").hover();
    h.get_by_label("Clear").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Binary));

    // A third click goes on to hex (4 is 4 there too) and a fourth comes back round.
    h.get_by_label("bin").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Hex));
    h.state_mut().timing.click_step(0);
    h.run();
    h.get_by_label_contains("A at step 0: Y3 Y2 Y1=4").hover();
    h.get_by_label("hex").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Decimal));
}

#[test]
fn signals_have_no_format_and_the_button_is_only_on_buses() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.state_mut().show_in_timing(out(lab.y[0], 0));
    h.run();
    assert_eq!(h.state().timing.bus_format(0), None);
    assert!(h.query_by_label("dec").is_none());
}

#[test]
fn the_png_writes_binary_with_all_its_digits() {
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    h.state_mut().show_bus_in_timing(bits(&lab));
    run(&mut h, &lab, 16);
    let ink_in_first_value = |h: &H| {
        let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
        let (picture, g) = export::render(&snapshot);
        let (high, low) = (g.high_y(0) as u32 + 6, g.low_y(0) as u32 - 6);
        let (x0, x1) = (g.column_left(0) as u32 + 8, g.column_left(1) as u32 - 8);
        (high..low)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| picture.pixel(x, y) < 128)
            .count()
    };
    let decimal = ink_in_first_value(&h);
    h.state_mut().timing.set_bus_format(0, BusFormat::Binary);
    let binary = ink_in_first_value(&h);
    assert!(decimal > 0);
    assert!(
        binary > decimal * 2,
        "000 has about three times the ink of 0: {binary} vs {decimal}"
    );
}

/// `PREVIEW_PNG=/tmp/bus.png cargo test --test bus preview` writes a picture to look at.
#[test]
fn preview() {
    let Ok(path) = std::env::var("PREVIEW_PNG") else {
        return;
    };
    let (app, lab) = counter_app();
    let mut h = harness_for(app);
    for pin in [out(lab.clk, 0)]
        .into_iter()
        .chain(bits(&lab).into_iter().rev())
    {
        h.state_mut().show_in_timing(pin);
    }
    h.state_mut().show_bus_in_timing(bits(&lab));
    run(
        &mut h,
        &lab,
        std::env::var("PREVIEW_STEPS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(24),
    );
    if std::env::var("PREVIEW_BINARY").is_ok() {
        let bus_row = h.state().timing.rows() - 1;
        h.state_mut()
            .timing
            .set_bus_format(bus_row, BusFormat::Binary);
    }
    h.state_mut().timing.click_step(5);
    h.state_mut().timing.click_step(12);
    assert!(h.state_mut().export_png(path.into()));
}

/// Sixteen switches A (lowest bit) to P (top bit) and a bus over them, top bit first.
fn wide_bus() -> (H, Vec<ComponentId>, Vec<OutputPin>) {
    let mut app = LogicSimApp::default();
    let switches: Vec<ComponentId> = (0..16)
        .map(|i| {
            app.circuit.add(
                ComponentKind::Switch,
                egui::pos2(40.0 + 30.0 * i as f32, 60.0),
            )
        })
        .collect();
    let bits: Vec<OutputPin> = switches.iter().rev().map(|&s| out(s, 0)).collect();
    let mut h = harness_for(app);
    h.state_mut().show_bus_in_timing(bits.clone());
    (h, switches, bits)
}

fn flip(h: &mut H, switch: ComponentId) {
    h.state_mut().circuit.toggle_switch(switch);
    h.state_mut().timing_step();
}

#[test]
fn hex_text_keeps_a_digit_for_every_four_bits() {
    let hex = |bits, v| value_text(bits, BusFormat::Hex, Some(v));
    assert_eq!(hex(16, 3), "0003");
    assert_eq!(hex(16, 0), "0000");
    assert_eq!(hex(16, 0xA5), "00A5");
    assert_eq!(hex(16, 0xBEEF), "BEEF");
    assert_eq!(hex(8, 0x0F), "0F");
    assert_eq!(hex(3, 5), "5");
    assert_eq!(hex(5, 0x1F), "1F", "five bits need two digits");
    assert_eq!(hex(5, 1), "01");
    assert_eq!(value_text(16, BusFormat::Hex, None), "\u{2013}");
}

#[test]
fn the_format_button_goes_decimal_binary_hex_and_round_again() {
    let (mut h, switches, bits) = wide_bus();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Decimal));
    flip(&mut h, switches[0]);
    flip(&mut h, switches[1]);
    h.state_mut().timing.click_step(2);
    h.run();
    h.get_by_label_contains("A at step 2: P O N M L K J I H G F E D C B A=3")
        .hover();

    h.get_by_label("dec").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Binary));
    h.get_by_label_contains("=0000000000000011").hover();

    h.get_by_label("bin").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Hex));
    h.get_by_label_contains("=0003").hover();
    assert_eq!(h.state().timing.buses(), [bits]);

    h.get_by_label("Clear").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Hex));

    h.get_by_label("hex").click();
    h.run();
    assert_eq!(h.state().timing.bus_format(0), Some(BusFormat::Decimal));
}

#[test]
fn the_png_writes_a_wide_bus_in_hex_with_its_leading_zeros() {
    let (mut h, switches, _) = wide_bus();
    // 0, then 1, then 3 and 7: the first stretch is the one to look at.
    flip(&mut h, switches[0]);
    flip(&mut h, switches[1]);
    flip(&mut h, switches[2]);
    h.run();
    let ink_in_run = |h: &H, column: usize| {
        let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
        let (picture, g) = export::render(&snapshot);
        let (high, low) = (g.high_y(0) as u32 + 6, g.low_y(0) as u32 - 6);
        let (x0, x1) = (
            g.column_left(column) as u32 + 10,
            g.column_left(column + 1) as u32 - 10,
        );
        (high..low)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| picture.pixel(x, y) < 128)
            .count()
    };
    let decimal = ink_in_run(&h, 0);
    h.state_mut().timing.set_bus_format(0, BusFormat::Hex);
    let hex = ink_in_run(&h, 0);
    assert!(decimal > 0);
    assert!(
        hex > decimal * 2,
        "0000 has about four times the ink of 0: {hex} vs {decimal}"
    );

    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    assert_eq!(snapshot.rows[0].format, BusFormat::Hex);
    assert_eq!(snapshot.rows[0].bits, 16);
    let values: Vec<_> = logic_sim::timing::runs(&snapshot.rows[0].values)
        .iter()
        .map(|run| value_text(16, BusFormat::Hex, Some(run.value)))
        .collect();
    assert_eq!(values, ["0000", "0001", "0003", "0007"]);
}

#[test]
fn a_wide_bus_exports_without_dropping_its_numbers() {
    let (mut h, switches, _) = wide_bus();
    h.state_mut().timing.set_bus_format(0, BusFormat::Hex);
    for step in 0..40 {
        flip(&mut h, switches[step % 16]);
    }
    h.run();
    let snapshot = h.state().timing.snapshot(&h.state().circuit).unwrap();
    let (picture, _) = export::render(&snapshot);
    assert!(
        picture.width < 4000,
        "stays a printable size: {}",
        picture.width
    );
    let dir = tempfile::tempdir().unwrap();
    assert!(h.state_mut().export_png(dir.path().join("wide.png")));
}

/// `PREVIEW_PNG=/tmp/wide.png cargo test --test bus preview_wide` writes a 16-bit hex picture.
#[test]
fn preview_wide() {
    let Ok(path) = std::env::var("PREVIEW_PNG") else {
        return;
    };
    let (mut h, switches, _) = wide_bus();
    h.state_mut().show_in_timing(out(switches[0], 0));
    h.state_mut().show_in_timing(out(switches[1], 0));
    h.state_mut().timing.set_bus_format(0, BusFormat::Hex);
    for step in [0, 1, 2, 3, 0, 15, 14, 8, 4, 12, 13] {
        flip(&mut h, switches[step]);
    }
    h.run();
    assert!(h.state_mut().export_png(path.into()));
}
