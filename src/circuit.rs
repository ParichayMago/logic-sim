//! The circuit model and its simulation, independent of any drawing code.

use std::collections::HashMap;

use egui::Pos2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComponentId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentKind {
    Switch,
    Lamp,
    And,
    Or,
    Xor,
    Not,
    Nand,
    Nor,
    Xnor,
    Clock,
    /// D flip-flop with an asynchronous reset. Inputs are D, the clock and
    /// reset (high clears Q); outputs are Q and Q'.
    Dff,
    /// JK flip-flop with an asynchronous reset. Inputs are J, the clock, K
    /// and reset (high clears Q); outputs are Q and Q'. On a rising clock edge
    /// J = K = 0 holds Q, J = 1 alone sets it, K = 1 alone clears it, and both
    /// together toggle it.
    Jk,
    /// A constant 1, for inputs the lab sheet ties high.
    High,
    /// A constant 0.
    Low,
}

impl ComponentKind {
    /// In toolbar order.
    pub const ALL: [Self; 14] = [
        Self::Switch,
        Self::Clock,
        Self::High,
        Self::Low,
        Self::Lamp,
        Self::And,
        Self::Nand,
        Self::Or,
        Self::Nor,
        Self::Xor,
        Self::Xnor,
        Self::Not,
        Self::Dff,
        Self::Jk,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Switch => "Switch",
            Self::Lamp => "Lamp",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Xor => "XOR",
            Self::Not => "NOT",
            Self::Nand => "NAND",
            Self::Nor => "NOR",
            Self::Xnor => "XNOR",
            Self::Clock => "Clock",
            Self::Dff => "D flip-flop",
            Self::Jk => "JK flip-flop",
            Self::High => "Constant 1",
            Self::Low => "Constant 0",
        }
    }

    /// How many inputs a new part of this kind has.
    pub fn input_count(self) -> usize {
        match self {
            Self::Switch | Self::Clock | Self::High | Self::Low => 0,
            Self::Lamp | Self::Not => 1,
            Self::And | Self::Or | Self::Xor | Self::Nand | Self::Nor | Self::Xnor => 2,
            Self::Dff => 3,
            Self::Jk => 4,
        }
    }

    /// How many inputs a part of this kind may have. Gates take two to four;
    /// an XOR with more than two is high when an odd number of inputs are.
    pub fn input_range(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Self::And | Self::Or | Self::Xor | Self::Nand | Self::Nor | Self::Xnor => 2..=4,
            _ => self.input_count()..=self.input_count(),
        }
    }

    /// Parts whose output is computed from their inputs (or, for a flip-flop
    /// or a latch made of gates, remembered), as opposed to set by the user.
    pub fn is_gate(self) -> bool {
        !matches!(
            self,
            Self::Switch | Self::Lamp | Self::Clock | Self::High | Self::Low
        )
    }

    /// Parts the user sets by hand, whose level is saved in `switch_on`.
    pub fn is_source(self) -> bool {
        matches!(self, Self::Switch | Self::Clock)
    }

    /// Pin indices of a flip-flop.
    pub const DFF_D: usize = 0;
    pub const DFF_CLK: usize = 1;
    pub const DFF_RESET: usize = 2;
    pub const DFF_Q: usize = 0;
    pub const DFF_QN: usize = 1;
    pub const JK_J: usize = 0;
    pub const JK_CLK: usize = 1;
    pub const JK_K: usize = 2;
    pub const JK_RESET: usize = 3;
    pub const JK_Q: usize = 0;
    pub const JK_QN: usize = 1;

    /// Parts that hold a bit and change it on a clock edge.
    pub fn is_flip_flop(self) -> bool {
        matches!(self, Self::Dff | Self::Jk)
    }

    pub fn clock_input(self) -> usize {
        match self {
            Self::Jk => Self::JK_CLK,
            _ => Self::DFF_CLK,
        }
    }

    pub fn reset_input(self) -> usize {
        match self {
            Self::Jk => Self::JK_RESET,
            _ => Self::DFF_RESET,
        }
    }

    pub fn output_count(self) -> usize {
        match self {
            Self::Lamp => 0,
            Self::Dff | Self::Jk => 2,
            _ => 1,
        }
    }

    /// For a lamp the result is whether it is lit; for everything else it is the output.
    /// Gates with more than two inputs combine all of them.
    /// A flip-flop's output is never computed here: it changes only on a clock edge.
    fn evaluate(self, inputs: &[bool], switch_on: bool) -> bool {
        match self {
            Self::Switch | Self::Clock => switch_on,
            Self::High => true,
            Self::Low => false,
            Self::Dff | Self::Jk => unreachable!("flip-flops are updated by clock edges"),
            Self::Lamp => inputs[0],
            Self::And => inputs.iter().all(|&i| i),
            Self::Or => inputs.iter().any(|&i| i),
            Self::Xor => inputs.iter().filter(|&&i| i).count() % 2 == 1,
            Self::Not => !inputs[0],
            Self::Nand => !inputs.iter().all(|&i| i),
            Self::Nor => !inputs.iter().any(|&i| i),
            Self::Xnor => inputs.iter().filter(|&&i| i).count() % 2 == 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputPin {
    pub component: ComponentId,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputPin {
    pub component: ComponentId,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pin {
    Input(InputPin),
    Output(OutputPin),
}

impl Pin {
    pub fn component(self) -> ComponentId {
        match self {
            Pin::Input(p) => p.component,
            Pin::Output(p) => p.component,
        }
    }
}

/// A wire runs from an output to an input. An input has at most one wire,
/// so the input pin also identifies the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wire {
    pub from: OutputPin,
    pub to: InputPin,
}

/// What a flip-flop's inputs read when it last took a clock edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeSample {
    /// Which edge this was: 1 for the part's first, then counting up.
    pub serial: u64,
    /// The level on every input pin at that moment, in pin order.
    pub inputs: Vec<bool>,
}

#[derive(Clone, Debug)]
pub struct Component {
    pub id: ComponentId,
    pub kind: ComponentKind,
    /// Top-left corner of the body, in canvas coordinates.
    pub pos: Pos2,
    pub label: String,
    /// How many inputs the part has; see [`ComponentKind::input_range`].
    inputs: usize,
    /// The level a switch or clock is set to; meaningless for other parts.
    pub switch_on: bool,
    /// Output level for gates, flip-flops, switches and clocks; whether a lamp is lit.
    value: bool,
    /// Where a flip-flop saw its clock input at the last settled state, to
    /// tell a rising edge from a clock that is merely high.
    clock_seen: bool,
    /// Edges this flip-flop has taken since it was placed.
    edges: u64,
    /// The inputs at the edge that last set the flip-flop's bit, until a reset
    /// clears it.
    last_edge: Option<EdgeSample>,
}

impl Component {
    /// The inputs a flip-flop sampled at the edge that last set its bit.
    pub fn last_edge(&self) -> Option<&EdgeSample> {
        self.last_edge.as_ref()
    }

    /// The stored or computed level: a flip-flop's Q.
    pub fn value(&self) -> bool {
        self.value
    }

    pub fn input_count(&self) -> usize {
        self.inputs
    }

    /// The level on one of the part's output pins.
    pub fn output(&self, index: usize) -> bool {
        self.value ^ (self.kind.is_flip_flop() && index == ComponentKind::DFF_QN)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameError {
    Blank,
    /// Another part already has this name.
    Taken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    BothInputs,
    BothOutputs,
    NoSuchPin,
}

#[derive(Default, Clone, Debug)]
pub struct Circuit {
    components: Vec<Component>,
    wires: Vec<Wire>,
    next_id: u64,
    stable: bool,
    revision: u64,
    next_revision: u64,
}

impl Circuit {
    pub fn new() -> Self {
        Self {
            stable: true,
            next_revision: 1,
            ..Default::default()
        }
    }

    /// Whether `other` behaves and reads the same: the same parts, wires,
    /// levels and flip-flop edge samples. Where parts sit on the canvas doesn't matter.
    pub fn same_state(&self, other: &Circuit) -> bool {
        self.wires == other.wires
            && self.components.len() == other.components.len()
            && self.components.iter().zip(&other.components).all(|(a, b)| {
                a.id == b.id
                    && a.kind == b.kind
                    && a.label == b.label
                    && a.inputs == b.inputs
                    && a.switch_on == b.switch_on
                    && a.value == b.value
                    && a.last_edge == b.last_edge
            })
    }

    pub fn components(&self) -> &[Component] {
        &self.components
    }

    pub fn wires(&self) -> &[Wire] {
        &self.wires
    }

    pub fn component(&self, id: ComponentId) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    fn component_mut(&mut self, id: ComponentId) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.id == id)
    }

    /// False when the last simulation hit a feedback loop that keeps oscillating.
    pub fn is_stable(&self) -> bool {
        self.stable
    }

    /// Changes on every edit that would be saved, so callers can tell whether
    /// the circuit differs from the copy on disk. Each edit gets a number never
    /// used before, also across copies linked by [`Self::continue_from`].
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Makes later edits to this copy (say, an earlier snapshot being restored
    /// by undo) take revision numbers and part ids that `other` hasn't used,
    /// so neither can be mistaken for something in `other`'s history.
    pub fn continue_from(&mut self, other: &Circuit) {
        self.next_revision = self.next_revision.max(other.next_revision);
        self.next_id = self.next_id.max(other.next_id);
    }

    fn bump_revision(&mut self) {
        self.revision = self.next_revision;
        self.next_revision += 1;
    }

    /// A part was flipped, so any clock edge it causes is seen.
    fn changed(&mut self) {
        self.bump_revision();
        self.simulate();
    }

    /// Parts or wires were added or removed. The circuit settles, but a clock
    /// input that went high only because of the new wiring is not an edge, so
    /// building a circuit never makes a flip-flop take a bit by itself.
    fn rewired(&mut self) {
        self.bump_revision();
        self.settle(false);
    }

    pub fn add(&mut self, kind: ComponentKind, pos: Pos2) -> ComponentId {
        let id = ComponentId(self.next_id);
        self.next_id += 1;
        let label = self.next_label(kind);
        self.components.push(Component {
            id,
            kind,
            pos,
            label,
            inputs: kind.input_count(),
            switch_on: false,
            value: false,
            clock_seen: false,
            edges: 0,
            last_edge: None,
        });
        self.rewired();
        id
    }

    /// Switches are named A, B, C, … and lamps Y1, Y2, …, like on a lab sheet.
    fn next_label(&self, kind: ComponentKind) -> String {
        let taken = |label: &str| self.components.iter().any(|c| c.label == label);
        match kind {
            ComponentKind::Switch => {
                let letters = ('A'..='Z').map(String::from);
                let numbered = (1..).map(|n| format!("S{n}"));
                letters.chain(numbered).find(|l| !taken(l)).unwrap()
            }
            ComponentKind::Lamp => (1..).map(|n| format!("Y{n}")).find(|l| !taken(l)).unwrap(),
            ComponentKind::Clock => ["CLK".to_owned()]
                .into_iter()
                .chain((2..).map(|n| format!("CLK{n}")))
                .find(|l| !taken(l))
                .unwrap(),
            _ => String::new(),
        }
    }

    pub fn move_to(&mut self, id: ComponentId, pos: Pos2) {
        if let Some(c) = self.component_mut(id)
            && c.pos != pos
        {
            c.pos = pos;
            self.bump_revision();
        }
    }

    pub fn set_label(&mut self, id: ComponentId, label: impl Into<String>) {
        let label = label.into();
        if let Some(c) = self.component_mut(id)
            && c.label != label
        {
            c.label = label;
            self.bump_revision();
        }
    }

    /// Why `name` (trimmed) can't be the new name of `id`, if it can't.
    /// Keeping a part's current name is always allowed.
    pub fn rename_problem(&self, id: ComponentId, name: &str) -> Option<RenameError> {
        let name = name.trim();
        if self.component(id).is_some_and(|c| c.label == name) {
            None
        } else if name.is_empty() {
            Some(RenameError::Blank)
        } else if self
            .components
            .iter()
            .any(|c| c.id != id && c.label == name)
        {
            Some(RenameError::Taken)
        } else {
            None
        }
    }

    /// Renames a part, refusing a blank name or one another part has.
    pub fn rename(&mut self, id: ComponentId, name: &str) -> Result<(), RenameError> {
        match self.rename_problem(id, name) {
            Some(problem) => Err(problem),
            None => {
                self.set_label(id, name.trim());
                Ok(())
            }
        }
    }

    pub fn set_switch(&mut self, id: ComponentId, on: bool) {
        if let Some(c) = self.component_mut(id)
            && c.kind.is_source()
            && c.switch_on != on
        {
            c.switch_on = on;
            self.changed();
        }
    }

    /// Gives a gate more or fewer inputs, within [`ComponentKind::input_range`].
    /// Wires into inputs that no longer exist are removed.
    pub fn set_input_count(&mut self, id: ComponentId, count: usize) {
        let Some(c) = self.component_mut(id) else {
            return;
        };
        let range = c.kind.input_range();
        let count = count.clamp(*range.start(), *range.end());
        if c.inputs == count {
            return;
        }
        c.inputs = count;
        self.wires
            .retain(|w| w.to.component != id || w.to.index < count);
        self.rewired();
    }

    pub fn remove(&mut self, id: ComponentId) {
        self.components.retain(|c| c.id != id);
        self.wires
            .retain(|w| w.from.component != id && w.to.component != id);
        self.rewired();
    }

    pub fn clear(&mut self) {
        let old = std::mem::replace(self, Self::new());
        self.continue_from(&old);
        self.bump_revision();
    }

    fn pin_exists(&self, pin: Pin) -> bool {
        let Some(c) = self.component(pin.component()) else {
            return false;
        };
        match pin {
            Pin::Input(p) => p.index < c.input_count(),
            Pin::Output(p) => p.index < c.kind.output_count(),
        }
    }

    /// Connects two pins in either order. Wiring into an input that already
    /// has a wire replaces that wire.
    pub fn connect(&mut self, a: Pin, b: Pin) -> Result<Wire, ConnectError> {
        let wire = match (a, b) {
            (Pin::Output(from), Pin::Input(to)) | (Pin::Input(to), Pin::Output(from)) => {
                Wire { from, to }
            }
            (Pin::Input(_), Pin::Input(_)) => return Err(ConnectError::BothInputs),
            (Pin::Output(_), Pin::Output(_)) => return Err(ConnectError::BothOutputs),
        };
        if !self.pin_exists(a) || !self.pin_exists(b) {
            return Err(ConnectError::NoSuchPin);
        }
        self.wires.retain(|w| w.to != wire.to);
        self.wires.push(wire);
        self.rewired();
        Ok(wire)
    }

    pub fn disconnect(&mut self, to: InputPin) {
        self.wires.retain(|w| w.to != to);
        self.rewired();
    }

    pub fn wire_into(&self, to: InputPin) -> Option<Wire> {
        self.wires.iter().copied().find(|w| w.to == to)
    }

    pub fn toggle_switch(&mut self, id: ComponentId) {
        if let Some(c) = self.component(id)
            && c.kind == ComponentKind::Switch
        {
            self.set_switch(id, !c.switch_on);
        }
    }

    /// Moves a clock by one edge: low to high, or high to low. The flip counts
    /// as an edit, like flipping a switch.
    pub fn step_clock(&mut self, id: ComponentId) {
        if self.flip_clock(id) {
            self.changed();
        }
    }

    /// Like [`Self::step_clock`], for a clock that is running: the circuit
    /// follows, but the change is not an edit, so it neither marks the circuit
    /// as changed since saving nor adds to the undo history.
    pub fn tick_clock(&mut self, id: ComponentId) {
        if self.flip_clock(id) {
            self.simulate();
        }
    }

    fn flip_clock(&mut self, id: ComponentId) -> bool {
        match self.component_mut(id) {
            Some(c) if c.kind == ComponentKind::Clock => {
                c.switch_on = !c.switch_on;
                true
            }
            _ => false,
        }
    }

    /// Logic level on an input pin. Unconnected inputs read as 0.
    pub fn input_value(&self, pin: InputPin) -> bool {
        self.wire_into(pin)
            .is_some_and(|w| self.output_value(w.from))
    }

    pub fn output_value(&self, pin: OutputPin) -> bool {
        self.component(pin.component)
            .is_some_and(|c| c.output(pin.index))
    }

    /// Sets gate outputs to remembered values, such as those in a saved file,
    /// and settles the circuit from there. A latch or flip-flop keeps the bit
    /// it was saved with; a value its inputs contradict is simply recomputed.
    /// Clocks are taken as they are, so a flip-flop reloaded with its clock
    /// high doesn't see an edge.
    pub fn restore_outputs(&mut self, outputs: impl IntoIterator<Item = (ComponentId, bool)>) {
        for (id, value) in outputs {
            if let Some(c) = self.component_mut(id)
                && c.kind.is_gate()
            {
                c.value = value;
            }
        }
        self.settle(false);
    }

    /// Settles every value, including the flip-flops that a clock edge
    /// triggers. See [`Self::settle`].
    pub fn simulate(&mut self) {
        self.settle(true);
    }

    /// Alternates between two steps until nothing moves.
    ///
    /// 1. Combinational settling. Components are updated in place, one after
    ///    another, until nothing changes, so cross-coupled latches pick a state
    ///    instead of oscillating. Flip-flops hold their output meanwhile,
    ///    except that a high reset clears it at once.
    /// 2. Clock edges. Every flip-flop whose clock input has risen since the
    ///    last settled state samples D, all from the same settled state, and
    ///    then all of them change together. A flip-flop whose reset is high
    ///    ignores the edge. Flip-flops in a shift register therefore pass on
    ///    the old bit, whatever order they were placed in.
    ///    An output that drives another flip-flop's clock (a ripple counter)
    ///    makes that one trigger in the next round.
    ///
    /// With `edges` off, step 2 only notes the clock levels. A loop that never
    /// settles (a NOT gate feeding itself) stops after a bounded number of
    /// passes and marks the circuit unstable.
    fn settle(&mut self, edges: bool) {
        let index: HashMap<ComponentId, usize> = self
            .components
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id, i))
            .collect();
        let drivers: HashMap<InputPin, (usize, usize)> = self
            .wires
            .iter()
            .map(|w| (w.to, (index[&w.from.component], w.from.index)))
            .collect();
        let input = |components: &[Component], c: &Component, index: usize| {
            let pin = InputPin {
                component: c.id,
                index,
            };
            drivers
                .get(&pin)
                .is_some_and(|&(d, output)| components[d].output(output))
        };

        let max_passes = 2 * self.components.len() + 8;
        self.stable = false;
        for _ in 0..max_passes {
            if !self.settle_gates(&input) {
                return;
            }
            let mut triggered = Vec::new();
            for i in 0..self.components.len() {
                let c = &self.components[i];
                if !c.kind.is_flip_flop() {
                    continue;
                }
                let clock = input(&self.components, c, c.kind.clock_input());
                let reset = input(&self.components, c, c.kind.reset_input());
                if edges && clock && !c.clock_seen && !reset {
                    let level = |index| input(&self.components, c, index);
                    let next = match c.kind {
                        ComponentKind::Jk => {
                            match (level(ComponentKind::JK_J), level(ComponentKind::JK_K)) {
                                (false, false) => c.value,
                                (true, false) => true,
                                (false, true) => false,
                                (true, true) => !c.value,
                            }
                        }
                        _ => level(ComponentKind::DFF_D),
                    };
                    let sample = (0..c.input_count()).map(level).collect();
                    triggered.push((i, next, sample));
                }
                self.components[i].clock_seen = clock;
            }
            if triggered.is_empty() {
                self.stable = true;
                return;
            }
            for (i, next, inputs) in triggered {
                let c = &mut self.components[i];
                c.value = next;
                c.edges += 1;
                c.last_edge = Some(EdgeSample {
                    serial: c.edges,
                    inputs,
                });
            }
        }
    }

    /// Step 1 of [`Self::settle`]. False if it didn't settle.
    fn settle_gates(&mut self, input: &impl Fn(&[Component], &Component, usize) -> bool) -> bool {
        let max_passes = 2 * self.components.len() + 8;
        let mut inputs = Vec::with_capacity(2);
        for _ in 0..max_passes {
            let mut changed = false;
            for i in 0..self.components.len() {
                let c = &self.components[i];
                if c.kind.is_flip_flop() {
                    if c.value && input(&self.components, c, c.kind.reset_input()) {
                        self.components[i].value = false;
                        self.components[i].last_edge = None;
                        changed = true;
                    }
                    continue;
                }
                inputs.clear();
                inputs.extend((0..c.input_count()).map(|index| input(&self.components, c, index)));
                let value = c.kind.evaluate(&inputs, c.switch_on);
                if value != c.value {
                    self.components[i].value = value;
                    changed = true;
                }
            }
            if !changed {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(component: ComponentId, index: usize) -> Pin {
        Pin::Input(InputPin { component, index })
    }

    fn output(component: ComponentId) -> Pin {
        Pin::Output(OutputPin {
            component,
            index: 0,
        })
    }

    fn lit(c: &Circuit, lamp: ComponentId) -> bool {
        c.component(lamp).unwrap().value()
    }

    fn set(c: &mut Circuit, switch: ComponentId, on: bool) {
        c.set_switch(switch, on);
    }

    /// Two switches into a gate into a lamp; returns (a, b, lamp).
    fn two_input(kind: ComponentKind) -> (Circuit, ComponentId, ComponentId, ComponentId) {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        let b = c.add(ComponentKind::Switch, Pos2::ZERO);
        let g = c.add(kind, Pos2::ZERO);
        let y = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(a), input(g, 0)).unwrap();
        c.connect(input(g, 1), output(b)).unwrap();
        c.connect(output(g), input(y, 0)).unwrap();
        (c, a, b, y)
    }

    #[test]
    fn truth_tables() {
        let cases = [
            (ComponentKind::And, [false, false, false, true]),
            (ComponentKind::Or, [false, true, true, true]),
            (ComponentKind::Xor, [false, true, true, false]),
            (ComponentKind::Nand, [true, true, true, false]),
            (ComponentKind::Nor, [true, false, false, false]),
            (ComponentKind::Xnor, [true, false, false, true]),
        ];
        for (kind, expected) in cases {
            let (mut c, a, b, y) = two_input(kind);
            for (row, want) in expected.into_iter().enumerate() {
                set(&mut c, a, row & 2 != 0);
                set(&mut c, b, row & 1 != 0);
                assert_eq!(lit(&c, y), want, "{} row {row:02b}", kind.name());
            }
        }
    }

    #[test]
    fn not_gate_and_unconnected_inputs() {
        let mut c = Circuit::new();
        let n = c.add(ComponentKind::Not, Pos2::ZERO);
        let y = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(n), input(y, 0)).unwrap();
        assert!(lit(&c, y), "NOT of a floating input reads as NOT 0");

        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        c.connect(output(a), input(n, 0)).unwrap();
        assert!(lit(&c, y));
        c.toggle_switch(a);
        assert!(!lit(&c, y));
    }

    #[test]
    fn labels_skip_names_in_use() {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        let b = c.add(ComponentKind::Switch, Pos2::ZERO);
        let y1 = c.add(ComponentKind::Lamp, Pos2::ZERO);
        assert_eq!(c.component(a).unwrap().label, "A");
        assert_eq!(c.component(b).unwrap().label, "B");
        assert_eq!(c.component(y1).unwrap().label, "Y1");
        c.remove(a);
        let again = c.add(ComponentKind::Switch, Pos2::ZERO);
        assert_eq!(c.component(again).unwrap().label, "A");
    }

    #[test]
    fn rewiring_an_input_replaces_the_old_wire() {
        let (mut c, a, b, y) = two_input(ComponentKind::And);
        let g = c
            .wire_into(InputPin {
                component: y,
                index: 0,
            })
            .unwrap()
            .from
            .component;
        c.connect(output(b), input(g, 0)).unwrap();
        assert_eq!(
            c.wires().len(),
            3,
            "switch A's wire was replaced, not added to"
        );
        let into_g0 = c
            .wire_into(InputPin {
                component: g,
                index: 0,
            })
            .unwrap();
        assert_eq!(into_g0.from.component, b);
        set(&mut c, a, false);
        set(&mut c, b, true);
        assert!(lit(&c, y), "both gate inputs now come from B");
    }

    #[test]
    fn invalid_connections_are_rejected() {
        let (mut c, a, b, y) = two_input(ComponentKind::Or);
        assert_eq!(
            c.connect(output(a), output(b)),
            Err(ConnectError::BothOutputs)
        );
        assert_eq!(
            c.connect(input(y, 0), input(y, 0)),
            Err(ConnectError::BothInputs)
        );
        assert_eq!(
            c.connect(output(a), input(y, 1)),
            Err(ConnectError::NoSuchPin)
        );
        assert_eq!(
            c.connect(output(y), input(y, 0)),
            Err(ConnectError::NoSuchPin)
        );
    }

    #[test]
    fn removing_a_component_removes_its_wires() {
        let (mut c, a, _b, y) = two_input(ComponentKind::Or);
        set(&mut c, a, true);
        assert!(lit(&c, y));
        let g = c
            .wire_into(InputPin {
                component: y,
                index: 0,
            })
            .unwrap()
            .from
            .component;
        c.remove(g);
        assert!(c.wires().is_empty());
        assert!(!lit(&c, y));
    }

    #[test]
    fn cross_coupled_latch_holds_state() {
        // SR latch from two NOR gates (OR + NOT), active-high set/reset.
        let mut c = Circuit::new();
        let s = c.add(ComponentKind::Switch, Pos2::ZERO);
        let r = c.add(ComponentKind::Switch, Pos2::ZERO);
        let or_q = c.add(ComponentKind::Or, Pos2::ZERO);
        let q = c.add(ComponentKind::Not, Pos2::ZERO);
        let or_qn = c.add(ComponentKind::Or, Pos2::ZERO);
        let qn = c.add(ComponentKind::Not, Pos2::ZERO);
        let lamp = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(r), input(or_q, 0)).unwrap();
        c.connect(output(qn), input(or_q, 1)).unwrap();
        c.connect(output(or_q), input(q, 0)).unwrap();
        c.connect(output(s), input(or_qn, 0)).unwrap();
        c.connect(output(q), input(or_qn, 1)).unwrap();
        c.connect(output(or_qn), input(qn, 0)).unwrap();
        c.connect(output(q), input(lamp, 0)).unwrap();
        assert!(c.is_stable());

        set(&mut c, s, true);
        set(&mut c, s, false);
        assert!(lit(&c, lamp), "set, then hold");
        set(&mut c, r, true);
        set(&mut c, r, false);
        assert!(!lit(&c, lamp), "reset, then hold");
        assert!(c.is_stable());
    }

    #[test]
    fn revision_tracks_saved_changes_only() {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        let r = c.revision();
        c.move_to(a, Pos2::ZERO);
        c.set_switch(a, false);
        c.set_label(a, "A");
        c.simulate();
        assert_eq!(c.revision(), r, "no-op edits don't count");
        c.toggle_switch(a);
        assert!(c.revision() > r);
        let r = c.revision();
        c.clear();
        assert!(c.revision() > r, "clearing is a change");
    }

    #[test]
    fn nor_latch_sets_holds_and_resets() {
        let mut c = Circuit::new();
        let s = c.add(ComponentKind::Switch, Pos2::ZERO);
        let r = c.add(ComponentKind::Switch, Pos2::ZERO);
        let q = c.add(ComponentKind::Nor, Pos2::ZERO);
        let qn = c.add(ComponentKind::Nor, Pos2::ZERO);
        c.connect(output(r), input(q, 0)).unwrap();
        c.connect(output(qn), input(q, 1)).unwrap();
        c.connect(output(s), input(qn, 0)).unwrap();
        c.connect(output(q), input(qn, 1)).unwrap();
        let state = |c: &Circuit| (lit(c, q), lit(c, qn));

        set(&mut c, s, true);
        assert_eq!(state(&c), (true, false), "set");
        set(&mut c, s, false);
        assert_eq!(state(&c), (true, false), "hold after set");
        set(&mut c, r, true);
        assert_eq!(state(&c), (false, true), "reset");
        set(&mut c, r, false);
        assert_eq!(state(&c), (false, true), "hold after reset");
        set(&mut c, s, true);
        set(&mut c, r, true);
        assert_eq!(
            state(&c),
            (false, false),
            "S = R = 1 forces both outputs low"
        );
        assert!(c.is_stable());
    }

    #[test]
    fn restored_snapshots_never_reuse_revisions_or_ids() {
        let mut c = Circuit::new();
        let first = c.add(ComponentKind::Switch, Pos2::ZERO);
        let snapshot = c.clone();
        let later = c.add(ComponentKind::Lamp, Pos2::ZERO);
        let later_revision = c.revision();

        let mut restored = snapshot.clone();
        restored.continue_from(&c);
        assert_eq!(
            restored.revision(),
            snapshot.revision(),
            "restoring isn't an edit"
        );
        let again = restored.add(ComponentKind::Lamp, Pos2::ZERO);
        assert_ne!(restored.revision(), later_revision);
        assert_ne!(again, later);
        assert_ne!(again, first);
    }

    #[test]
    fn names_must_be_unique_and_not_blank() {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        let b = c.add(ComponentKind::Switch, Pos2::ZERO);
        let y = c.add(ComponentKind::Lamp, Pos2::ZERO);
        assert_eq!(c.rename(b, "A"), Err(RenameError::Taken));
        assert_eq!(
            c.rename(y, " A "),
            Err(RenameError::Taken),
            "lamps share the names"
        );
        assert_eq!(c.rename(b, "  "), Err(RenameError::Blank));
        assert_eq!(c.component(b).unwrap().label, "B");

        let r = c.revision();
        assert_eq!(c.rename(a, "A"), Ok(()), "keeping a name is fine");
        assert_eq!(c.revision(), r);
        assert_eq!(c.rename(a, " S "), Ok(()));
        assert_eq!(c.component(a).unwrap().label, "S");
        assert_eq!(c.rename(b, "A"), Ok(()), "A is free again");
        assert_eq!(c.rename(b, "a"), Ok(()), "names are case-sensitive");
    }

    #[test]
    fn ring_oscillator_is_reported_unstable() {
        let mut c = Circuit::new();
        let n = c.add(ComponentKind::Not, Pos2::ZERO);
        c.connect(output(n), input(n, 0)).unwrap();
        assert!(!c.is_stable());
        c.disconnect(InputPin {
            component: n,
            index: 0,
        });
        assert!(c.is_stable());
    }

    /// A clock into a flip-flop's CLK and a switch into D; returns them with the
    /// flip-flop and a lamp on Q.
    fn dff_lab() -> (Circuit, [ComponentId; 4]) {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let d = c.add(ComponentKind::Switch, Pos2::ZERO);
        let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
        let q = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(d), input(ff, ComponentKind::DFF_D))
            .unwrap();
        c.connect(output(clk), input(ff, ComponentKind::DFF_CLK))
            .unwrap();
        c.connect(output(ff), input(q, 0)).unwrap();
        (c, [clk, d, ff, q])
    }

    #[test]
    fn clock_steps_one_edge_at_a_time() {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        assert_eq!(c.component(clk).unwrap().label, "CLK");
        let levels: Vec<_> = (0..4)
            .map(|_| {
                c.step_clock(clk);
                c.component(clk).unwrap().value()
            })
            .collect();
        assert_eq!(levels, [true, false, true, false]);
        let second = c.add(ComponentKind::Clock, Pos2::ZERO);
        assert_eq!(c.component(second).unwrap().label, "CLK2");
    }

    #[test]
    fn stepping_a_clock_is_an_edit_but_ticking_is_not() {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let r = c.revision();
        c.step_clock(clk);
        assert!(c.revision() > r);
        let r = c.revision();
        c.tick_clock(clk);
        assert_eq!(c.revision(), r);
        assert!(!c.component(clk).unwrap().value(), "the tick did flip it");
    }

    #[test]
    fn switches_and_clocks_ignore_each_others_controls() {
        let mut c = Circuit::new();
        let sw = c.add(ComponentKind::Switch, Pos2::ZERO);
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        c.step_clock(sw);
        c.tick_clock(sw);
        c.toggle_switch(clk);
        assert!(!c.component(sw).unwrap().value());
        assert!(!c.component(clk).unwrap().value());
    }

    #[test]
    fn flip_flop_takes_d_on_the_rising_edge_only() {
        let (mut c, [clk, d, _ff, q]) = dff_lab();
        set(&mut c, d, true);
        assert!(!lit(&c, q), "D alone does nothing");
        c.step_clock(clk);
        assert!(lit(&c, q), "rising edge takes D = 1");
        set(&mut c, d, false);
        assert!(
            lit(&c, q),
            "D changing while the clock is high does nothing"
        );
        c.step_clock(clk);
        assert!(lit(&c, q), "falling edge does nothing");
        c.step_clock(clk);
        assert!(!lit(&c, q), "next rising edge takes D = 0");
        set(&mut c, d, true);
        c.step_clock(clk);
        c.step_clock(clk);
        assert!(lit(&c, q));
        assert!(c.is_stable());
    }

    #[test]
    fn flip_flop_with_a_floating_clock_never_changes() {
        let mut c = Circuit::new();
        let d = c.add(ComponentKind::Switch, Pos2::ZERO);
        let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
        c.connect(output(d), input(ff, ComponentKind::DFF_D))
            .unwrap();
        set(&mut c, d, true);
        assert!(!c.component(ff).unwrap().value());
    }

    #[test]
    fn wiring_a_high_clock_to_a_flip_flop_is_not_an_edge() {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let d = c.add(ComponentKind::Switch, Pos2::ZERO);
        let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
        c.connect(output(d), input(ff, ComponentKind::DFF_D))
            .unwrap();
        set(&mut c, d, true);
        c.step_clock(clk);
        c.connect(output(clk), input(ff, ComponentKind::DFF_CLK))
            .unwrap();
        assert!(!c.component(ff).unwrap().value());
        c.step_clock(clk);
        c.step_clock(clk);
        assert!(c.component(ff).unwrap().value(), "the next real edge works");
    }

    #[test]
    fn shift_register_passes_the_old_bit_whatever_the_part_order() {
        for reversed in [false, true] {
            let mut c = Circuit::new();
            let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
            let d = c.add(ComponentKind::Switch, Pos2::ZERO);
            let (first, second);
            if reversed {
                second = c.add(ComponentKind::Dff, Pos2::ZERO);
                first = c.add(ComponentKind::Dff, Pos2::ZERO);
            } else {
                first = c.add(ComponentKind::Dff, Pos2::ZERO);
                second = c.add(ComponentKind::Dff, Pos2::ZERO);
            }
            c.connect(output(d), input(first, ComponentKind::DFF_D))
                .unwrap();
            c.connect(output(first), input(second, ComponentKind::DFF_D))
                .unwrap();
            for ff in [first, second] {
                c.connect(output(clk), input(ff, ComponentKind::DFF_CLK))
                    .unwrap();
            }
            let q = |c: &Circuit| {
                (
                    c.component(first).unwrap().value(),
                    c.component(second).unwrap().value(),
                )
            };
            set(&mut c, d, true);
            c.step_clock(clk);
            assert_eq!(q(&c), (true, false), "reversed: {reversed}");
            c.step_clock(clk);
            c.step_clock(clk);
            assert_eq!(q(&c), (true, true), "reversed: {reversed}");
        }
    }

    #[test]
    fn toggle_flip_flop_divides_the_clock_by_two() {
        // D = NOT Q, so Q toggles on every rising edge.
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
        let n = c.add(ComponentKind::Not, Pos2::ZERO);
        c.connect(output(ff), input(n, 0)).unwrap();
        c.connect(output(n), input(ff, ComponentKind::DFF_D))
            .unwrap();
        c.connect(output(clk), input(ff, ComponentKind::DFF_CLK))
            .unwrap();
        let mut q = Vec::new();
        for _ in 0..8 {
            c.step_clock(clk);
            q.push(c.component(ff).unwrap().value());
        }
        assert_eq!(q, [true, true, false, false, true, true, false, false]);
        assert!(c.is_stable());
    }

    #[test]
    fn ripple_counter_counts_in_binary() {
        // Each stage toggles, and its inverted output clocks the next stage.
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let mut stages = Vec::new();
        let mut clock_from = clk;
        for _ in 0..3 {
            let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
            let n = c.add(ComponentKind::Not, Pos2::ZERO);
            c.connect(output(ff), input(n, 0)).unwrap();
            c.connect(output(n), input(ff, ComponentKind::DFF_D))
                .unwrap();
            c.connect(output(clock_from), input(ff, ComponentKind::DFF_CLK))
                .unwrap();
            clock_from = n;
            stages.push(ff);
        }
        let count = |c: &Circuit| {
            stages
                .iter()
                .enumerate()
                .map(|(bit, &ff)| usize::from(c.component(ff).unwrap().value()) << bit)
                .sum::<usize>()
        };
        let mut seen = vec![count(&c)];
        for _ in 0..8 {
            c.step_clock(clk);
            c.step_clock(clk);
            seen.push(count(&c));
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 5, 6, 7, 0]);
        assert!(c.is_stable());
    }

    #[test]
    fn restored_flip_flop_keeps_its_bit_and_sees_no_edge() {
        let (mut c, [clk, d, ff, _q]) = dff_lab();
        set(&mut c, d, true);
        c.step_clock(clk);
        set(&mut c, d, false);
        assert!(c.component(ff).unwrap().value());

        let saved: Vec<_> = c.components().iter().map(|x| (x.id, x.value())).collect();
        let mut again = c.clone();
        again.restore_outputs(saved.iter().map(|&(id, _)| (id, false)));
        assert!(
            !again.component(ff).unwrap().value(),
            "restore sets the stored bit; the high clock is not an edge"
        );
        again.restore_outputs(saved);
        assert!(again.component(ff).unwrap().value());
        again.step_clock(clk);
        again.step_clock(clk);
        assert!(!again.component(ff).unwrap().value());
    }

    fn q(index: usize, component: ComponentId) -> Pin {
        Pin::Output(OutputPin { component, index })
    }

    #[test]
    fn q_bar_is_the_complement_of_q() {
        let (mut c, [clk, d, ff, _q]) = dff_lab();
        let qn = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(q(ComponentKind::DFF_QN, ff), input(qn, 0))
            .unwrap();
        assert!(lit(&c, qn), "Q = 0 so Q' = 1");
        set(&mut c, d, true);
        c.step_clock(clk);
        assert!(c.component(ff).unwrap().value());
        assert!(!lit(&c, qn));
        assert!(!c.output_value(OutputPin {
            component: ff,
            index: ComponentKind::DFF_QN
        }));
        assert_eq!(
            c.connect(q(2, ff), input(qn, 0)),
            Err(ConnectError::NoSuchPin)
        );
    }

    #[test]
    fn reset_clears_q_at_once_and_beats_the_clock() {
        let (mut c, [clk, d, ff, q_lamp]) = dff_lab();
        let reset = c.add(ComponentKind::Switch, Pos2::ZERO);
        c.connect(output(reset), input(ff, ComponentKind::DFF_RESET))
            .unwrap();
        set(&mut c, d, true);
        c.step_clock(clk);
        assert!(lit(&c, q_lamp));

        set(&mut c, reset, true);
        assert!(!lit(&c, q_lamp), "no clock edge needed");
        c.step_clock(clk);
        c.step_clock(clk);
        assert!(!lit(&c, q_lamp), "edges are ignored while reset is high");

        set(&mut c, reset, false);
        assert!(!lit(&c, q_lamp), "releasing reset is not an edge");
        c.step_clock(clk);
        c.step_clock(clk);
        assert!(lit(&c, q_lamp), "the next rising edge works again");
    }

    #[test]
    fn releasing_reset_while_the_clock_is_high_takes_nothing() {
        let (mut c, [clk, d, ff, q_lamp]) = dff_lab();
        let reset = c.add(ComponentKind::Switch, Pos2::ZERO);
        c.connect(output(reset), input(ff, ComponentKind::DFF_RESET))
            .unwrap();
        set(&mut c, reset, true);
        set(&mut c, d, true);
        c.step_clock(clk);
        set(&mut c, reset, false);
        assert!(!lit(&c, q_lamp));
    }

    #[test]
    fn ripple_counter_from_q_bar_counts_and_clears() {
        // Q' of each stage feeds its own D and the next stage's clock; no gates.
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let clear = c.add(ComponentKind::Switch, Pos2::ZERO);
        let mut stages = Vec::new();
        let mut clock_from = q(0, clk);
        for _ in 0..3 {
            let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
            c.connect(
                q(ComponentKind::DFF_QN, ff),
                input(ff, ComponentKind::DFF_D),
            )
            .unwrap();
            c.connect(clock_from, input(ff, ComponentKind::DFF_CLK))
                .unwrap();
            c.connect(output(clear), input(ff, ComponentKind::DFF_RESET))
                .unwrap();
            clock_from = q(ComponentKind::DFF_QN, ff);
            stages.push(ff);
        }
        let count = |c: &Circuit| {
            stages
                .iter()
                .enumerate()
                .map(|(bit, &ff)| usize::from(c.component(ff).unwrap().value()) << bit)
                .sum::<usize>()
        };
        let mut seen = vec![count(&c)];
        for _ in 0..5 {
            c.step_clock(clk);
            c.step_clock(clk);
            seen.push(count(&c));
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 5]);

        set(&mut c, clear, true);
        assert_eq!(count(&c), 0, "cleared without stepping round");
        set(&mut c, clear, false);
        for _ in 0..3 {
            c.step_clock(clk);
            c.step_clock(clk);
        }
        assert_eq!(count(&c), 3, "counting resumes from zero");
        assert!(c.is_stable());
    }

    /// Switches J and K and a clock into a JK flip-flop, with a lamp on Q.
    fn jk_lab() -> (Circuit, [ComponentId; 5]) {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let j = c.add(ComponentKind::Switch, Pos2::ZERO);
        let k = c.add(ComponentKind::Switch, Pos2::ZERO);
        let ff = c.add(ComponentKind::Jk, Pos2::ZERO);
        let lamp = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(j), input(ff, ComponentKind::JK_J))
            .unwrap();
        c.connect(output(k), input(ff, ComponentKind::JK_K))
            .unwrap();
        c.connect(output(clk), input(ff, ComponentKind::JK_CLK))
            .unwrap();
        c.connect(q(ComponentKind::JK_Q, ff), input(lamp, 0))
            .unwrap();
        (c, [clk, j, k, ff, lamp])
    }

    #[test]
    fn jk_flip_flop_follows_its_characteristic_table() {
        // (J, K, Q before) -> Q after a rising edge
        let table = [
            (false, false, false, false),
            (false, false, true, true),
            (true, false, false, true),
            (true, false, true, true),
            (false, true, false, false),
            (false, true, true, false),
            (true, true, false, true),
            (true, true, true, false),
        ];
        for (j_in, k_in, before, after) in table {
            let (mut c, [clk, j, k, ff, _]) = jk_lab();
            // Get Q to `before` through the inputs themselves.
            if before {
                set(&mut c, j, true);
                c.step_clock(clk);
                c.step_clock(clk);
                set(&mut c, j, false);
            }
            assert_eq!(c.component(ff).unwrap().value(), before);
            set(&mut c, j, j_in);
            set(&mut c, k, k_in);
            assert_eq!(
                c.component(ff).unwrap().value(),
                before,
                "J and K alone don't change Q"
            );
            c.step_clock(clk);
            assert_eq!(
                c.component(ff).unwrap().value(),
                after,
                "J={j_in} K={k_in} Q={before}"
            );
            c.step_clock(clk);
            assert_eq!(
                c.component(ff).unwrap().value(),
                after,
                "the falling edge does nothing"
            );
        }
    }

    #[test]
    fn jk_q_bar_and_reset_work_like_the_d_flip_flops() {
        let (mut c, [clk, j, k, ff, lamp]) = jk_lab();
        let qn = c.add(ComponentKind::Lamp, Pos2::ZERO);
        let reset = c.add(ComponentKind::Switch, Pos2::ZERO);
        c.connect(q(ComponentKind::JK_QN, ff), input(qn, 0))
            .unwrap();
        c.connect(output(reset), input(ff, ComponentKind::JK_RESET))
            .unwrap();
        set(&mut c, j, true);
        set(&mut c, k, true);
        c.step_clock(clk);
        assert!(lit(&c, lamp) && !lit(&c, qn));

        set(&mut c, reset, true);
        assert!(!lit(&c, lamp) && lit(&c, qn), "cleared with no clock edge");
        c.step_clock(clk);
        c.step_clock(clk);
        assert!(!lit(&c, lamp), "edges are ignored while reset is high");
        set(&mut c, reset, false);
        assert!(!lit(&c, lamp), "letting go of reset is not an edge");
        c.step_clock(clk);
        c.step_clock(clk);
        assert!(lit(&c, lamp), "toggles again afterwards");
    }

    #[test]
    fn synchronous_counter_from_jk_flip_flops_counts_in_binary() {
        // J = K = 1 for bit 0, Q0 for bit 1, Q0 AND Q1 for bit 2; one shared
        // clock, so every stage must see the old outputs of the others.
        for reversed in [false, true] {
            let mut c = Circuit::new();
            let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
            let clear = c.add(ComponentKind::Switch, Pos2::ZERO);
            let high = c.add(ComponentKind::Not, Pos2::ZERO);
            let mut stages: Vec<ComponentId> = (0..3)
                .map(|_| c.add(ComponentKind::Jk, Pos2::ZERO))
                .collect();
            if reversed {
                stages.reverse();
            }
            let and = c.add(ComponentKind::And, Pos2::ZERO);
            let enables = [output(high), q(0, stages[0]), output(and)];
            c.connect(q(0, stages[0]), input(and, 0)).unwrap();
            c.connect(q(0, stages[1]), input(and, 1)).unwrap();
            for (&ff, enable) in stages.iter().zip(enables) {
                c.connect(enable, input(ff, ComponentKind::JK_J)).unwrap();
                c.connect(enable, input(ff, ComponentKind::JK_K)).unwrap();
                c.connect(output(clk), input(ff, ComponentKind::JK_CLK))
                    .unwrap();
                c.connect(output(clear), input(ff, ComponentKind::JK_RESET))
                    .unwrap();
            }
            let count = |c: &Circuit| {
                stages
                    .iter()
                    .enumerate()
                    .map(|(bit, &ff)| usize::from(c.component(ff).unwrap().value()) << bit)
                    .sum::<usize>()
            };
            let mut seen = vec![count(&c)];
            for _ in 0..9 {
                c.step_clock(clk);
                c.step_clock(clk);
                seen.push(count(&c));
            }
            assert_eq!(seen, [0, 1, 2, 3, 4, 5, 6, 7, 0, 1], "reversed: {reversed}");

            set(&mut c, clear, true);
            assert_eq!(count(&c), 0);
            assert!(c.is_stable());
        }
    }

    /// A gate with `n` inputs, each from its own switch, and a lamp on the output.
    fn wide_gate(kind: ComponentKind, n: usize) -> (Circuit, Vec<ComponentId>, ComponentId) {
        let mut c = Circuit::new();
        let g = c.add(kind, Pos2::ZERO);
        c.set_input_count(g, n);
        let y = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(g), input(y, 0)).unwrap();
        let switches = (0..n)
            .map(|i| {
                let s = c.add(ComponentKind::Switch, Pos2::ZERO);
                c.connect(output(s), input(g, i)).unwrap();
                s
            })
            .collect();
        (c, switches, y)
    }

    #[test]
    fn gates_with_three_and_four_inputs_combine_all_of_them() {
        let kinds = [
            ComponentKind::And,
            ComponentKind::Or,
            ComponentKind::Xor,
            ComponentKind::Nand,
            ComponentKind::Nor,
            ComponentKind::Xnor,
        ];
        for n in [3, 4] {
            for kind in kinds {
                let (mut c, switches, y) = wide_gate(kind, n);
                for row in 0..1usize << n {
                    for (bit, &s) in switches.iter().enumerate() {
                        set(&mut c, s, row >> bit & 1 == 1);
                    }
                    let ones = row.count_ones() as usize;
                    let want = match kind {
                        ComponentKind::And => ones == n,
                        ComponentKind::Nand => ones != n,
                        ComponentKind::Or => ones > 0,
                        ComponentKind::Nor => ones == 0,
                        ComponentKind::Xor => ones % 2 == 1,
                        ComponentKind::Xnor => ones.is_multiple_of(2),
                        _ => unreachable!(),
                    };
                    assert_eq!(
                        lit(&c, y),
                        want,
                        "{} with {n} inputs, row {row:0n$b}",
                        kind.name()
                    );
                }
            }
        }
    }

    #[test]
    fn input_count_is_limited_and_only_for_gates() {
        let mut c = Circuit::new();
        let g = c.add(ComponentKind::And, Pos2::ZERO);
        let n = c.add(ComponentKind::Not, Pos2::ZERO);
        let ff = c.add(ComponentKind::Dff, Pos2::ZERO);
        c.set_input_count(g, 9);
        assert_eq!(c.component(g).unwrap().input_count(), 4);
        c.set_input_count(g, 1);
        assert_eq!(c.component(g).unwrap().input_count(), 2);
        c.set_input_count(n, 3);
        c.set_input_count(ff, 2);
        assert_eq!(c.component(n).unwrap().input_count(), 1);
        assert_eq!(c.component(ff).unwrap().input_count(), 3);
    }

    #[test]
    fn pins_only_exist_for_the_inputs_a_gate_has() {
        let mut c = Circuit::new();
        let s = c.add(ComponentKind::Switch, Pos2::ZERO);
        let g = c.add(ComponentKind::Or, Pos2::ZERO);
        assert_eq!(
            c.connect(output(s), input(g, 2)),
            Err(ConnectError::NoSuchPin)
        );
        c.set_input_count(g, 3);
        assert!(c.connect(output(s), input(g, 2)).is_ok());
    }

    #[test]
    fn removing_inputs_drops_their_wires_and_is_an_edit() {
        let (mut c, switches, y) = wide_gate(ComponentKind::Or, 4);
        let g = c
            .wires()
            .iter()
            .find(|w| w.to.component == y)
            .unwrap()
            .from
            .component;
        set(&mut c, switches[3], true);
        assert!(lit(&c, y));

        let before = c.revision();
        c.set_input_count(g, 3);
        assert!(c.revision() > before);
        assert_eq!(c.wires().len(), 4, "the wire into input 3 is gone");
        assert!(!lit(&c, y), "so its switch no longer matters");
        let again = c.revision();
        c.set_input_count(g, 3);
        assert_eq!(c.revision(), again, "no change, no edit");
    }

    #[test]
    fn four_bit_synchronous_counter_with_a_three_input_and() {
        // J = K of bit n is the AND of all lower bits.
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let high = c.add(ComponentKind::Not, Pos2::ZERO);
        let ffs: Vec<_> = (0..4)
            .map(|_| c.add(ComponentKind::Jk, Pos2::ZERO))
            .collect();
        let and2 = c.add(ComponentKind::And, Pos2::ZERO);
        let and3 = c.add(ComponentKind::And, Pos2::ZERO);
        c.set_input_count(and3, 3);
        for (i, &ff) in ffs[..3].iter().enumerate() {
            c.connect(q(0, ff), input(and3, i)).unwrap();
            if i < 2 {
                c.connect(q(0, ff), input(and2, i)).unwrap();
            }
        }
        let enables = [output(high), q(0, ffs[0]), output(and2), output(and3)];
        for (&ff, enable) in ffs.iter().zip(enables) {
            c.connect(enable, input(ff, ComponentKind::JK_J)).unwrap();
            c.connect(enable, input(ff, ComponentKind::JK_K)).unwrap();
            c.connect(output(clk), input(ff, ComponentKind::JK_CLK))
                .unwrap();
        }
        let count = |c: &Circuit| {
            ffs.iter()
                .enumerate()
                .map(|(bit, &ff)| usize::from(c.component(ff).unwrap().value()) << bit)
                .sum::<usize>()
        };
        let mut seen = Vec::new();
        for _ in 0..18 {
            seen.push(count(&c));
            c.step_clock(clk);
            c.step_clock(clk);
        }
        let expected: Vec<usize> = (0..18).map(|n| n % 16).collect();
        assert_eq!(seen, expected);
        assert!(c.is_stable());
    }

    #[test]
    fn constants_drive_inputs_and_cannot_be_changed() {
        let mut c = Circuit::new();
        let one = c.add(ComponentKind::High, Pos2::ZERO);
        let zero = c.add(ComponentKind::Low, Pos2::ZERO);
        let on = c.add(ComponentKind::Lamp, Pos2::ZERO);
        let off = c.add(ComponentKind::Lamp, Pos2::ZERO);
        c.connect(output(one), input(on, 0)).unwrap();
        c.connect(output(zero), input(off, 0)).unwrap();
        assert!(lit(&c, on) && !lit(&c, off));

        let revision = c.revision();
        for id in [one, zero] {
            c.toggle_switch(id);
            c.set_switch(id, true);
            c.step_clock(id);
            c.tick_clock(id);
        }
        assert!(lit(&c, on) && !lit(&c, off));
        assert_eq!(c.revision(), revision, "nothing to edit");
        assert_eq!(
            c.component(one).unwrap().label,
            "",
            "constants have no name"
        );
        assert!(c.connect(output(one), input(zero, 0)).is_err(), "no inputs");
    }

    #[test]
    fn a_constant_one_on_j_and_k_makes_a_toggle_stage() {
        let mut c = Circuit::new();
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let one = c.add(ComponentKind::High, Pos2::ZERO);
        let ff = c.add(ComponentKind::Jk, Pos2::ZERO);
        c.connect(output(one), input(ff, ComponentKind::JK_J))
            .unwrap();
        c.connect(output(one), input(ff, ComponentKind::JK_K))
            .unwrap();
        c.connect(output(clk), input(ff, ComponentKind::JK_CLK))
            .unwrap();
        let mut q_after_each_rise = Vec::new();
        for _ in 0..4 {
            c.step_clock(clk);
            c.step_clock(clk);
            q_after_each_rise.push(c.component(ff).unwrap().value());
        }
        assert_eq!(q_after_each_rise, [true, false, true, false]);
    }
}
