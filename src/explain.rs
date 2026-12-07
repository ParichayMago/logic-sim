//! Why a signal has the level it has: the part that drives it and what its
//! inputs read, put into words for the timing diagram.

use crate::circuit::{Circuit, Component, ComponentId, ComponentKind, InputPin, OutputPin, Wire};
use crate::timing::{part_name, signal_level, signal_name};

/// One input of the part that drives a signal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainedInput {
    /// "input 1", "D", "clock" and so on.
    pub label: String,
    /// The pin itself.
    pub pin: InputPin,
    /// The signal wired to this input; `None` if nothing is, so it reads 0.
    pub from: Option<String>,
    /// The output pin that signal is.
    pub from_pin: Option<OutputPin>,
    pub level: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explanation {
    pub signal: String,
    pub level: bool,
    pub kind: ComponentKind,
    /// A sentence saying why the signal has this level.
    pub reason: String,
    /// What the inputs read: for a flip-flop, at the clock edge that set its
    /// bit (or now, if that doesn't apply).
    pub inputs: Vec<ExplainedInput>,
    /// Heading for `inputs`.
    pub inputs_title: String,
    /// For a flip-flop, which of its clock edges set the bit.
    pub edge: Option<u64>,
    /// For a lamp, the explanation of the signal that feeds it.
    pub driver: Option<Box<Explanation>>,
}

impl Explanation {
    /// The explanation as lines of text, the reason first.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.reason.clone()];
        if !self.inputs.is_empty() {
            lines.push(format!("{}:", self.inputs_title));
            for input in &self.inputs {
                lines.push(format!("    {}", input.text()));
            }
        }
        if let Some(driver) = &self.driver {
            lines.extend(driver.lines());
        }
        lines
    }
}

fn level_word(level: bool) -> &'static str {
    if level { "high" } else { "low" }
}

pub fn input_label(kind: ComponentKind, index: usize) -> String {
    match kind {
        ComponentKind::Dff => ["D", "clock", "reset"][index].to_owned(),
        ComponentKind::Jk => ["J", "clock", "K", "reset"][index].to_owned(),
        ComponentKind::Not | ComponentKind::Lamp => "input".to_owned(),
        _ => format!("input {}", index + 1),
    }
}

/// What the explanation calls input `index` of part `c`: a chip's pins go by
/// their names.
pub fn pin_label(c: &Component, index: usize) -> String {
    match c
        .chip()
        .and_then(|d| d.input_names().get(index).map(|n| (*n).to_owned()))
    {
        Some(name) => name,
        None => input_label(c.kind, index),
    }
}

/// The output wired to an input, and its name.
fn input_from(circuit: &Circuit, pin: InputPin) -> (Option<String>, Option<OutputPin>) {
    match circuit.wire_into(pin) {
        Some(w) => (signal_name(circuit, w.from), Some(w.from)),
        None => (None, None),
    }
}

impl ExplainedInput {
    /// Whether no wire goes into the pin, so it reads 0 without anything driving it.
    pub fn is_empty(&self) -> bool {
        self.from_pin.is_none()
    }

    /// "input 1: wire from A carries 1" or "input 2: nothing wired, reads 0".
    pub fn text(&self) -> String {
        match &self.from {
            Some(from) => format!(
                "{}: wire from {from} carries {}",
                self.label,
                u8::from(self.level)
            ),
            None => format!("{}: nothing wired here, so it reads 0", self.label),
        }
    }
}

impl Explanation {
    /// The input pins with no wire, in this explanation and the one behind it.
    pub fn empty_inputs(&self) -> Vec<InputPin> {
        let mut pins: Vec<InputPin> = self
            .inputs
            .iter()
            .filter(|i| i.is_empty())
            .map(|i| i.pin)
            .collect();
        if let Some(driver) = &self.driver {
            pins.extend(driver.empty_inputs());
        }
        pins
    }
}

fn list(labels: &[&str]) -> String {
    match labels {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// "input 1 is high", "input 1 and input 2 are high".
fn those(inputs: &[ExplainedInput], level: bool) -> String {
    let labels: Vec<&str> = inputs
        .iter()
        .filter(|i| i.level == level)
        .map(|i| i.label.as_str())
        .collect();
    let verb = if labels.len() == 1 { "is" } else { "are" };
    format!("{} {verb} {}", list(&labels), level_word(level))
}

fn gate_cause(kind: ComponentKind, inputs: &[ExplainedInput], out: bool) -> String {
    let all = |level| format!("all its inputs are {}", level_word(level));
    let high = inputs.iter().filter(|i| i.level).count();
    let parity = |odd: bool| {
        format!(
            "{high} of its {} inputs are high, which is {}",
            inputs.len(),
            if odd { "odd" } else { "even" }
        )
    };
    match (kind, out) {
        (ComponentKind::And, true) => all(true),
        (ComponentKind::And, false) => those(inputs, false),
        (ComponentKind::Or, true) => those(inputs, true),
        (ComponentKind::Or, false) => all(false),
        (ComponentKind::Nand, true) => those(inputs, false),
        (ComponentKind::Nand, false) => all(true),
        (ComponentKind::Nor, true) => all(false),
        (ComponentKind::Nor, false) => those(inputs, true),
        (ComponentKind::Xor, out) => parity(out),
        (ComponentKind::Xnor, out) => parity(!out),
        (ComponentKind::Not, out) => format!("its input is {}", level_word(!out)),
        _ => unreachable!("not a gate"),
    }
}

fn flip_flop_cause(kind: ComponentKind, edge: &[bool]) -> String {
    match kind {
        ComponentKind::Jk => {
            let (j, k) = (edge[ComponentKind::JK_J], edge[ComponentKind::JK_K]);
            let result = match (j, k) {
                (false, false) => "so Q held its value",
                (true, false) => "so Q was set",
                (false, true) => "so Q was cleared",
                (true, true) => "so Q toggled",
            };
            format!(
                "at its last rising clock edge J was {} and K was {}, {result}",
                u8::from(j),
                u8::from(k)
            )
        }
        _ => format!(
            "at its last rising clock edge D was {}, so Q took that value",
            u8::from(edge[ComponentKind::DFF_D])
        ),
    }
}

/// Why `pin` reads as it does now, or `None` if the part or pin doesn't exist.
pub fn explain(circuit: &Circuit, pin: OutputPin) -> Option<Explanation> {
    let level = signal_level(circuit, pin)?;
    let signal = signal_name(circuit, pin)?;
    let c = circuit.component(pin.component)?;
    let kind = c.kind;
    let now = |index: usize| {
        let pin = InputPin {
            component: c.id,
            index,
        };
        let (from, from_pin) = input_from(circuit, pin);
        ExplainedInput {
            label: pin_label(c, index),
            pin,
            from,
            from_pin,
            level: circuit.input_value(pin),
        }
    };
    let current: Vec<ExplainedInput> = (0..c.input_count()).map(now).collect();
    let word = level_word(level);
    let mut explanation = Explanation {
        signal: signal.clone(),
        level,
        kind,
        reason: String::new(),
        inputs: Vec::new(),
        inputs_title: "Inputs".to_owned(),
        edge: None,
        driver: None,
    };
    match kind {
        ComponentKind::Switch => {
            let setting = if c.switch_on { "on" } else { "off" };
            explanation.reason = format!("{signal} is {word} because the switch is {setting}.");
        }
        ComponentKind::Clock => {
            explanation.reason =
                format!("{signal} is {word}: that is where its last clock edge left it.");
        }
        ComponentKind::High | ComponentKind::Low => {
            explanation.reason = format!("{signal} is {word} because it is a constant.");
        }
        ComponentKind::Lamp => {
            let lit = if level { "lit" } else { "dark" };
            explanation.reason = format!(
                "{signal} is {lit} because its input is {}.",
                level_word(level)
            );
            explanation.inputs = current;
            explanation.driver = circuit
                .wire_into(InputPin {
                    component: c.id,
                    index: 0,
                })
                .and_then(|w| explain(circuit, w.from))
                .map(Box::new);
            explanation.edge = explanation.driver.as_ref().and_then(|d| d.edge);
        }
        kind if kind.is_flip_flop() => {
            let reset = circuit.input_value(InputPin {
                component: c.id,
                index: kind.reset_input(),
            });
            let q = c.value();
            let cause = if reset {
                explanation.inputs = current;
                "its reset is high, which holds Q low".to_owned()
            } else if let Some(edge) = c.last_edge() {
                explanation.inputs = (0..c.input_count())
                    .map(|i| ExplainedInput {
                        level: edge.inputs[i],
                        ..now(i)
                    })
                    .collect();
                explanation.inputs_title = "Inputs at that clock edge".to_owned();
                explanation.edge = Some(edge.serial);
                flip_flop_cause(kind, &edge.inputs)
            } else {
                explanation.inputs = current;
                "it has seen no clock edge since it started or was cleared, so Q is still \
                 at its starting value"
                    .to_owned()
            };
            explanation.reason = if pin.index == ComponentKind::DFF_QN {
                format!(
                    "{signal} is {word} because it is the opposite of Q, which is {} because {cause}.",
                    level_word(q)
                )
            } else {
                format!("{signal} is {word} because {cause}.")
            };
        }
        ComponentKind::Chip => {
            let chip = c.chip().map_or("chip", |d| d.name());
            explanation.reason = format!(
                "{signal} is {word} because of what the circuit inside {chip} makes of its inputs."
            );
            explanation.inputs = current;
        }
        _ => {
            let cause = gate_cause(kind, &current, level);
            explanation.reason = format!("{signal} is {word} because {cause}.");
            explanation.inputs = current;
        }
    }
    Some(explanation)
}

/// What changed in the wiring between two states of a circuit, in words, or
/// `None` if the wires are the same.
pub fn describe_edit(old: &Circuit, new: &Circuit) -> Option<String> {
    let gone: Vec<ComponentId> = old
        .components()
        .iter()
        .map(|c| c.id)
        .filter(|id| new.component(*id).is_none())
        .collect();
    let touches = |w: &Wire| gone.contains(&w.from.component) || gone.contains(&w.to.component);
    // Wires are compared by the parts behind a chip's pins, not their
    // numbers, so moving a chip's pins around doesn't count as rewiring.
    let (old_wires, new_wires) = (old.stable_wires(), new.stable_wires());
    let cut: Vec<Wire> = old
        .wires()
        .iter()
        .filter(|w| !new_wires.contains(&old.stable_wire(w)) && !touches(w))
        .copied()
        .collect();
    let added: Vec<Wire> = new
        .wires()
        .iter()
        .filter(|w| !old_wires.contains(&new.stable_wire(w)))
        .copied()
        .collect();
    let source = |circuit: &Circuit, w: &Wire| {
        signal_name(circuit, w.from).unwrap_or_else(|| "a part".to_owned())
    };
    let target = |circuit: &Circuit, w: &Wire| {
        let part = part_name(circuit, w.to.component).unwrap_or_else(|| "a part".to_owned());
        match circuit.component(w.to.component) {
            Some(c) => format!("{part} {}", pin_label(c, w.to.index)),
            None => part,
        }
    };

    let mut parts = Vec::new();
    for id in &gone {
        if let Some(name) = part_name(old, *id) {
            parts.push(format!("Deleted {name} and its wires"));
        }
    }
    for w in &added {
        let to = new.stable_wire(w).to;
        parts.push(match cut.iter().find(|c| old.stable_wire(c).to == to) {
            Some(was) => format!(
                "Rewired {} from {} to {}",
                target(new, w),
                source(old, was),
                source(new, w)
            ),
            None => format!(
                "Added a wire from {} into {}",
                source(new, w),
                target(new, w)
            ),
        });
    }
    for w in &cut {
        let to = old.stable_wire(w).to;
        if !added.iter().any(|a| new.stable_wire(a).to == to) {
            parts.push(format!(
                "Cut the wire from {} into {}",
                source(old, w),
                target(old, w)
            ));
        }
    }
    parts.extend(lost_chip_pins(old, new));
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// For each pin a chip had in `old` and no longer has in `new`, such as
/// "Removed output C of Half Adder". Pins that only changed places aren't lost.
pub fn lost_chip_pins(old: &Circuit, new: &Circuit) -> Vec<String> {
    let mut lost = Vec::new();
    for c in old.components() {
        let (Some(was), Some(now)) = (c.chip(), new.component(c.id).and_then(|n| n.chip())) else {
            continue;
        };
        let name = part_name(old, c.id).unwrap_or_else(|| was.name().to_owned());
        let pins = [
            ("input", was.input_parts(), now.input_parts()),
            ("output", was.output_parts(), now.output_parts()),
        ];
        for (what, before, after) in pins {
            for (part, pin) in before {
                if !after.iter().any(|(p, _)| *p == part) {
                    lost.push(format!("Removed {what} {pin} of {name}"));
                }
            }
        }
    }
    lost
}
