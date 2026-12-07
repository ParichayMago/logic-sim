//! Reading and writing circuits as JSON files.
//!
//! ```json
//! {
//!   "format": "logic-sim",
//!   "version": 1,
//!   "components": [
//!     { "id": 0, "kind": "switch", "x": 60.0, "y": 80.0, "label": "A", "on": true },
//!     { "id": 1, "kind": "not", "x": 140.0, "y": 80.0 },
//!     { "id": 2, "kind": "not", "x": 220.0, "y": 80.0, "output": true },
//!     { "id": 3, "kind": "lamp", "x": 300.0, "y": 80.0, "label": "Y1" }
//!   ],
//!   "wires": [
//!     { "from": 0, "to": 1, "input": 0 },
//!     { "from": 1, "to": 2, "input": 0 },
//!     { "from": 2, "to": 3, "input": 0 }
//!   ]
//! }
//! ```
//!
//! A `clock` is saved at the level it is at (`on`), and a `dff` (D flip-flop)
//! keeps the bit it holds, Q, in `output`. Whether a clock is running by
//! itself is not saved; clocks open stopped.
//!
//! Positions are the top-left corner of a part on the canvas. Wire `from` and
//! `to` are component ids in the file; `input` is which input of `to`. A wire
//! leaves output 0 of `from` unless it has an `output` number: a `dff` has Q
//! as output 0 and Q' as output 1, and its inputs are D, clock and reset. A `jk` has
//! the same outputs and inputs J, clock, K and reset.
//!
//! A gate (`and`, `nand`, `or`, `nor`, `xor`, `xnor`) has two inputs unless it has
//! an `inputs` number, 3 or 4. A `xor` or `xnor` with more than two is high (or,
//! for `xnor`, low) when an odd number of its inputs are.
//!
//! `output` is a gate's output when it was saved. For most gates it follows
//! from the inputs, but in a feedback loop such as a latch it is the stored
//! bit, so loading starts from it rather than working it out afresh. Missing
//! `label`, `on` and `output` fields mean no label, off and 0.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;

use egui::pos2;
use serde::{Deserialize, Serialize};

use crate::circuit::{Circuit, ComponentId, ComponentKind, InputPin, OutputPin, Pin};

const FORMAT: &str = "logic-sim";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct CircuitFile {
    format: String,
    version: u32,
    components: Vec<ComponentRecord>,
    wires: Vec<WireRecord>,
}

#[derive(Serialize, Deserialize)]
struct ComponentRecord {
    id: u64,
    kind: ComponentKind,
    x: f32,
    y: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inputs: Option<usize>,
    #[serde(default, skip_serializing_if = "is_false")]
    on: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    output: bool,
}

#[derive(Serialize, Deserialize)]
struct WireRecord {
    from: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    output: usize,
    to: u64,
    input: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    Syntax(serde_json::Error),
    NotACircuit,
    NewerVersion(u32),
    Invalid(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "{e}"),
            LoadError::Syntax(e) => write!(f, "it is not a valid circuit file ({e})"),
            LoadError::NotACircuit => write!(f, "it is not a Logic Sim circuit file"),
            LoadError::NewerVersion(v) => write!(
                f,
                "it was saved by a newer version of Logic Sim (file format {v}, this version reads up to {VERSION})"
            ),
            LoadError::Invalid(why) => write!(f, "the file is damaged: {why}"),
        }
    }
}

impl std::error::Error for LoadError {}

pub fn to_json(circuit: &Circuit) -> String {
    let ids: HashMap<ComponentId, u64> = circuit
        .components()
        .iter()
        .zip(0..)
        .map(|(c, n)| (c.id, n))
        .collect();
    let file = CircuitFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        components: circuit
            .components()
            .iter()
            .map(|c| ComponentRecord {
                id: ids[&c.id],
                kind: c.kind,
                x: c.pos.x,
                y: c.pos.y,
                label: (!c.label.is_empty()).then(|| c.label.clone()),
                inputs: (c.input_count() != c.kind.input_count()).then(|| c.input_count()),
                on: c.switch_on,
                output: c.kind.is_gate() && c.value(),
            })
            .collect(),
        wires: circuit
            .wires()
            .iter()
            .map(|w| WireRecord {
                from: ids[&w.from.component],
                output: w.from.index,
                to: ids[&w.to.component],
                input: w.to.index,
            })
            .collect(),
    };
    let mut json = serde_json::to_string_pretty(&file).expect("circuit serializes");
    json.push('\n');
    json
}

pub fn from_json(json: &str) -> Result<Circuit, LoadError> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(LoadError::Syntax)?;
    // Check the header before the body, so that a newer file gets a clear
    // message rather than a complaint about some field it added.
    if value.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(LoadError::NotACircuit);
    }
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(v) if v > u64::from(VERSION) => {
            return Err(LoadError::NewerVersion(
                u32::try_from(v).unwrap_or(u32::MAX),
            ));
        }
        _ => {}
    }
    let file: CircuitFile = serde_json::from_value(value).map_err(LoadError::Syntax)?;

    let mut circuit = Circuit::new();
    let mut ids = HashMap::new();
    let mut outputs = Vec::new();
    for record in &file.components {
        if !(record.x.is_finite() && record.y.is_finite()) {
            return Err(LoadError::Invalid(format!(
                "part {} has no valid position",
                record.id
            )));
        }
        let id = circuit.add(record.kind, pos2(record.x, record.y));
        if let Some(n) = record.inputs {
            if !record.kind.input_range().contains(&n) {
                return Err(LoadError::Invalid(format!(
                    "part {} can't have {n} inputs",
                    record.id
                )));
            }
            circuit.set_input_count(id, n);
        }
        if let Some(label) = &record.label {
            circuit.set_label(id, label.clone());
        }
        circuit.set_switch(id, record.on);
        outputs.push((id, record.output));
        if ids.insert(record.id, id).is_some() {
            return Err(LoadError::Invalid(format!(
                "two parts have id {}",
                record.id
            )));
        }
    }

    let mut driven = HashSet::new();
    for w in &file.wires {
        let lookup = |n: u64| {
            ids.get(&n).copied().ok_or_else(|| {
                LoadError::Invalid(format!("a wire connects to part {n}, which doesn't exist"))
            })
        };
        let from = OutputPin {
            component: lookup(w.from)?,
            index: w.output,
        };
        let to = InputPin {
            component: lookup(w.to)?,
            index: w.input,
        };
        if !driven.insert(to) {
            return Err(LoadError::Invalid(format!(
                "input {} of part {} has more than one wire",
                w.input, w.to
            )));
        }
        circuit
            .connect(Pin::Output(from), Pin::Input(to))
            .map_err(|_| {
                LoadError::Invalid(format!(
                    "a wire from part {} to input {} of part {} doesn't fit those parts",
                    w.from, w.input, w.to
                ))
            })?;
    }
    circuit.restore_outputs(outputs);
    Ok(circuit)
}

pub fn load(path: &Path) -> Result<Circuit, LoadError> {
    let json = std::fs::read_to_string(path).map_err(LoadError::Io)?;
    from_json(&json)
}

/// Writes to a temporary file next to `path` and renames it into place, so a
/// failed save never leaves a half-written circuit behind.
pub fn save(circuit: &Circuit, path: &Path) -> std::io::Result<()> {
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name given")
    })?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    std::fs::write(&tmp, to_json(circuit))?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    fn half_adder() -> Circuit {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, pos2(60.0, 60.0));
        let b = c.add(ComponentKind::Switch, pos2(60.0, 160.0));
        let xor = c.add(ComponentKind::Xor, pos2(200.0, 60.0));
        let and = c.add(ComponentKind::And, pos2(200.0, 160.0));
        let sum = c.add(ComponentKind::Lamp, pos2(340.0, 60.0));
        let carry = c.add(ComponentKind::Lamp, pos2(340.0, 160.0));
        c.set_label(sum, "S");
        c.set_label(carry, "C");
        let out = |component| {
            Pin::Output(OutputPin {
                component,
                index: 0,
            })
        };
        let inp = |component, index| Pin::Input(InputPin { component, index });
        for (from, to, i) in [(a, xor, 0), (b, xor, 1), (a, and, 0), (b, and, 1)] {
            c.connect(out(from), inp(to, i)).unwrap();
        }
        c.connect(out(xor), inp(sum, 0)).unwrap();
        c.connect(out(and), inp(carry, 0)).unwrap();
        c.set_switch(a, true);
        c
    }

    type Part = (ComponentKind, Pos2, String, bool, bool);
    type WireEnds = (usize, usize, usize);

    /// Everything that is saved, in a form that ignores internal ids.
    fn summary(c: &Circuit) -> (Vec<Part>, Vec<WireEnds>) {
        let index = |id| c.components().iter().position(|x| x.id == id).unwrap();
        let parts = c
            .components()
            .iter()
            .map(|x| (x.kind, x.pos, x.label.clone(), x.switch_on, x.value()))
            .collect();
        let wires = c
            .wires()
            .iter()
            .map(|w| (index(w.from.component), index(w.to.component), w.to.index))
            .collect();
        (parts, wires)
    }

    #[test]
    fn round_trip_keeps_everything() {
        let original = half_adder();
        let loaded = from_json(&to_json(&original)).unwrap();
        assert_eq!(summary(&loaded), summary(&original));
        let labels: Vec<_> = loaded
            .components()
            .iter()
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(labels, ["A", "B", "", "", "S", "C"]);
        assert!(loaded.components()[4].value(), "S lit for A=1, B=0");
    }

    #[test]
    fn every_kind_round_trips_under_its_lowercase_name() {
        let mut c = Circuit::new();
        for kind in ComponentKind::ALL {
            c.add(kind, Pos2::ZERO);
        }
        let json = to_json(&c);
        for name in [
            "switch", "clock", "high", "low", "lamp", "and", "nand", "or", "nor", "xor", "xnor",
            "not", "dff", "jk",
        ] {
            assert!(json.contains(&format!("\"kind\": \"{name}\"")), "{name}");
        }
        let kinds: Vec<_> = from_json(&json)
            .unwrap()
            .components()
            .iter()
            .map(|c| c.kind)
            .collect();
        assert_eq!(kinds, ComponentKind::ALL);
    }

    /// A NOR latch with S = R = 0; returns it with the ids of S, R, Q and Q'.
    fn nor_latch() -> (Circuit, [ComponentId; 4]) {
        let mut c = Circuit::new();
        let s = c.add(ComponentKind::Switch, pos2(60.0, 60.0));
        let r = c.add(ComponentKind::Switch, pos2(60.0, 200.0));
        let q = c.add(ComponentKind::Nor, pos2(200.0, 60.0));
        let qn = c.add(ComponentKind::Nor, pos2(200.0, 200.0));
        let out = |component| {
            Pin::Output(OutputPin {
                component,
                index: 0,
            })
        };
        let inp = |component, index| Pin::Input(InputPin { component, index });
        c.connect(out(r), inp(q, 0)).unwrap();
        c.connect(out(qn), inp(q, 1)).unwrap();
        c.connect(out(s), inp(qn, 0)).unwrap();
        c.connect(out(q), inp(qn, 1)).unwrap();
        (c, [s, r, q, qn])
    }

    fn q_and_qn(c: &Circuit) -> (bool, bool) {
        let gates: Vec<bool> = c
            .components()
            .iter()
            .filter(|x| x.kind == ComponentKind::Nor)
            .map(|x| x.value())
            .collect();
        (gates[0], gates[1])
    }

    #[test]
    fn a_latch_reopens_in_the_state_it_was_saved_in() {
        for (pulse, want) in [(0, (false, true)), (1, (true, false))] {
            let (mut c, [s, r, ..]) = nor_latch();
            // Pulse reset, then set (or the other way round), ending with S = R = 0.
            let order = if pulse == 0 { [s, r] } else { [r, s] };
            for switch in order {
                c.set_switch(switch, true);
                c.set_switch(switch, false);
            }
            assert_eq!(q_and_qn(&c), want, "before saving");
            let loaded = from_json(&to_json(&c)).unwrap();
            assert_eq!(q_and_qn(&loaded), want, "after reopening");
            assert!(loaded.is_stable());
        }
    }

    #[test]
    fn saved_outputs_that_contradict_the_inputs_are_recomputed() {
        let (c, _) = nor_latch();
        let mut value: serde_json::Value = serde_json::from_str(&to_json(&c)).unwrap();
        // Claim both NOR outputs are high, which no input can produce.
        for part in value["components"].as_array_mut().unwrap() {
            if part["kind"] == "nor" {
                part["output"] = true.into();
            }
        }
        let loaded = from_json(&value.to_string()).unwrap();
        let (q, qn) = q_and_qn(&loaded);
        assert!(q != qn, "settled to a real latch state, got Q={q} Q'={qn}");
    }

    #[test]
    fn files_without_saved_outputs_still_open() {
        let (c, _) = nor_latch();
        let mut value: serde_json::Value = serde_json::from_str(&to_json(&c)).unwrap();
        for part in value["components"].as_array_mut().unwrap() {
            part.as_object_mut().unwrap().remove("output");
        }
        let loaded = from_json(&value.to_string()).unwrap();
        let (q, qn) = q_and_qn(&loaded);
        assert!(q != qn);
    }

    #[test]
    fn a_flip_flop_reopens_holding_its_bit_with_its_clock_high() {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, pos2(0.0, 0.0));
        let d = c.add(ComponentKind::Switch, pos2(0.0, 100.0));
        let ff = c.add(ComponentKind::Dff, pos2(100.0, 0.0));
        let out = |component| {
            Pin::Output(OutputPin {
                component,
                index: 0,
            })
        };
        let inp = |component, index| Pin::Input(InputPin { component, index });
        c.connect(out(d), inp(ff, ComponentKind::DFF_D)).unwrap();
        c.connect(out(clk), inp(ff, ComponentKind::DFF_CLK))
            .unwrap();
        c.set_switch(d, true);
        c.step_clock(clk);
        c.set_switch(d, false);
        assert!(c.component(ff).unwrap().value());

        let json = to_json(&c);
        assert!(json.contains("\"kind\": \"clock\""));
        let mut loaded = from_json(&json).unwrap();
        let part = |c: &Circuit, kind| c.components().iter().find(|x| x.kind == kind).unwrap().id;
        let (clk, ff) = (
            part(&loaded, ComponentKind::Clock),
            part(&loaded, ComponentKind::Dff),
        );
        assert!(loaded.component(clk).unwrap().value(), "clock still high");
        assert!(
            loaded.component(ff).unwrap().value(),
            "the high clock is not an edge that takes D = 0"
        );
        loaded.step_clock(clk);
        loaded.step_clock(clk);
        assert!(!loaded.component(ff).unwrap().value(), "a real edge does");
    }

    #[test]
    fn wires_from_q_bar_and_into_reset_round_trip() {
        let mut c = Circuit::new();
        let ff = c.add(ComponentKind::Dff, pos2(100.0, 0.0));
        let clear = c.add(ComponentKind::Switch, pos2(0.0, 0.0));
        let lamp = c.add(ComponentKind::Lamp, pos2(200.0, 0.0));
        let q_bar = Pin::Output(OutputPin {
            component: ff,
            index: ComponentKind::DFF_QN,
        });
        c.connect(
            q_bar,
            Pin::Input(InputPin {
                component: lamp,
                index: 0,
            }),
        )
        .unwrap();
        c.connect(
            Pin::Output(OutputPin {
                component: clear,
                index: 0,
            }),
            Pin::Input(InputPin {
                component: ff,
                index: ComponentKind::DFF_RESET,
            }),
        )
        .unwrap();

        let json = to_json(&c);
        assert_eq!(json.matches("\"output\": 1").count(), 1, "{json}");
        let loaded = from_json(&json).unwrap();
        let wires: Vec<_> = loaded
            .wires()
            .iter()
            .map(|w| (w.from.index, w.to.index))
            .collect();
        assert_eq!(wires, [(1, 0), (0, 2)]);
        assert!(loaded.component(loaded.components()[2].id).unwrap().value());
    }

    #[test]
    fn wire_from_a_missing_output_is_reported() {
        let json = r#"{"format": "logic-sim", "version": 1,
            "components": [
                {"id": 0, "kind": "switch", "x": 0, "y": 0},
                {"id": 1, "kind": "lamp", "x": 0, "y": 0}],
            "wires": [{"from": 0, "output": 1, "to": 1, "input": 0}]}"#;
        assert_eq!(
            error(json),
            "the file is damaged: a wire from part 0 to input 0 of part 1 doesn't fit those parts"
        );
    }

    #[test]
    fn gates_with_extra_inputs_round_trip() {
        let mut c = Circuit::new();
        let sw = c.add(ComponentKind::Switch, pos2(0.0, 0.0));
        let and = c.add(ComponentKind::And, pos2(100.0, 0.0));
        c.add(ComponentKind::Xor, pos2(200.0, 0.0));
        c.set_input_count(and, 4);
        c.connect(
            Pin::Output(OutputPin {
                component: sw,
                index: 0,
            }),
            Pin::Input(InputPin {
                component: and,
                index: 3,
            }),
        )
        .unwrap();
        let json = to_json(&c);
        assert_eq!(
            json.matches("\"inputs\"").count(),
            1,
            "only gates that differ: {json}"
        );

        let loaded = from_json(&json).unwrap();
        let counts: Vec<_> = loaded
            .components()
            .iter()
            .map(|x| x.input_count())
            .collect();
        assert_eq!(counts, [0, 4, 2]);
        assert_eq!(loaded.wires().len(), 1);
        assert_eq!(loaded.wires()[0].to.index, 3);
    }

    #[test]
    fn impossible_input_counts_are_reported() {
        let with = |kind: &str, n: usize| {
            format!(
                r#"{{"format": "logic-sim", "version": 1,
                    "components": [{{"id": 4, "kind": "{kind}", "x": 0, "y": 0, "inputs": {n}}}],
                    "wires": []}}"#
            )
        };
        assert_eq!(
            error(&with("and", 5)),
            "the file is damaged: part 4 can't have 5 inputs"
        );
        assert_eq!(
            error(&with("and", 1)),
            "the file is damaged: part 4 can't have 1 inputs"
        );
        assert_eq!(
            error(&with("not", 2)),
            "the file is damaged: part 4 can't have 2 inputs"
        );
        assert!(from_json(&with("nor", 3)).is_ok());
    }

    #[test]
    fn constants_round_trip_without_saving_an_output() {
        let mut c = Circuit::new();
        let one = c.add(ComponentKind::High, pos2(0.0, 0.0));
        let zero = c.add(ComponentKind::Low, pos2(0.0, 40.0));
        let on = c.add(ComponentKind::Lamp, pos2(100.0, 0.0));
        let off = c.add(ComponentKind::Lamp, pos2(100.0, 40.0));
        let out = |component| {
            Pin::Output(OutputPin {
                component,
                index: 0,
            })
        };
        let inp = |component, index| Pin::Input(InputPin { component, index });
        c.connect(out(one), inp(on, 0)).unwrap();
        c.connect(out(zero), inp(off, 0)).unwrap();

        let json = to_json(&c);
        assert!(json.contains("\"kind\": \"high\"") && json.contains("\"kind\": \"low\""));
        assert!(!json.contains("\"output\": true"), "{json}");
        let loaded = from_json(&json).unwrap();
        let values: Vec<_> = loaded.components().iter().map(|x| x.value()).collect();
        assert_eq!(values, [true, false, true, false]);
    }

    #[test]
    fn save_and_load_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("half-adder.json");
        save(&half_adder(), &path).unwrap();
        save(&half_adder(), &path).unwrap();
        assert_eq!(summary(&load(&path).unwrap()), summary(&half_adder()));
        let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temporary file left behind");
    }

    #[test]
    fn hand_written_file_with_defaults() {
        let json = r#"{
            "format": "logic-sim", "version": 1,
            "components": [
                { "id": 7, "kind": "switch", "x": 0, "y": 0, "on": true },
                { "id": 3, "kind": "not", "x": 100, "y": 0 },
                { "id": 9, "kind": "lamp", "x": 200, "y": 0 }
            ],
            "wires": [ { "from": 7, "to": 3, "input": 0 }, { "from": 3, "to": 9, "input": 0 } ]
        }"#;
        let c = from_json(json).unwrap();
        let labels: Vec<_> = c.components().iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["A", "", "Y1"], "missing labels are filled in");
        assert!(!c.components()[2].value(), "NOT of 1");
    }

    fn error(json: &str) -> String {
        from_json(json).unwrap_err().to_string()
    }

    #[test]
    fn bad_files_are_explained() {
        assert!(error("half adder").starts_with("it is not a valid circuit file"));
        assert_eq!(
            error(r#"{"name": "x"}"#),
            "it is not a Logic Sim circuit file"
        );
        assert!(
            error(r#"{"format": "logic-sim", "version": 2, "clocks": []}"#)
                .contains("newer version")
        );

        let with = |components: &str, wires: &str| {
            format!(
                r#"{{"format": "logic-sim", "version": 1, "components": [{components}], "wires": [{wires}]}}"#
            )
        };
        let sw = r#"{"id": 0, "kind": "switch", "x": 0, "y": 0}"#;
        let and = r#"{"id": 1, "kind": "and", "x": 0, "y": 0}"#;
        let two = format!("{sw}, {and}");
        assert!(
            error(&with(
                r#"{"id": 0, "kind": "flipflop", "x": 0, "y": 0}"#,
                ""
            ))
            .contains("flipflop")
        );
        assert_eq!(
            error(&with(&format!("{sw}, {sw}"), "")),
            "the file is damaged: two parts have id 0"
        );
        assert_eq!(
            error(&with(sw, r#"{"from": 0, "to": 5, "input": 0}"#)),
            "the file is damaged: a wire connects to part 5, which doesn't exist"
        );
        assert_eq!(
            error(&with(&two, r#"{"from": 0, "to": 1, "input": 2}"#)),
            "the file is damaged: a wire from part 0 to input 2 of part 1 doesn't fit those parts"
        );
        assert_eq!(
            error(&with(
                &two,
                r#"{"from": 0, "to": 1, "input": 0}, {"from": 0, "to": 1, "input": 0}"#
            )),
            "the file is damaged: input 0 of part 1 has more than one wire"
        );
        assert_eq!(
            error(&with(&two, r#"{"from": 1, "to": 0, "input": 0}"#)),
            "the file is damaged: a wire from part 1 to input 0 of part 0 doesn't fit those parts"
        );
    }

    #[test]
    fn missing_file_error_mentions_the_os_reason() {
        let dir = tempfile::tempdir().unwrap();
        let err = load(&dir.path().join("nope.json")).unwrap_err();
        assert!(matches!(err, LoadError::Io(ref e) if e.kind() == std::io::ErrorKind::NotFound));
    }
}
