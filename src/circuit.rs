//! The circuit model and its simulation, independent of any drawing code.

use std::collections::HashMap;
use std::sync::Arc;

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
    /// A copy of one of the circuit's chip definitions. Its pins are the
    /// definition's switches and clocks (inputs) and lamps (outputs), under
    /// the same names. Not in [`ComponentKind::ALL`]; see [`Circuit::add_chip`].
    Chip,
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
            Self::Chip => "Chip",
        }
    }

    /// How many inputs a new part of this kind has. A chip has as many as
    /// its definition says; see [`Component::input_count`].
    pub fn input_count(self) -> usize {
        match self {
            Self::Switch | Self::Clock | Self::High | Self::Low | Self::Chip => 0,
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

    /// How many outputs a part of this kind has. A chip has as many as its
    /// definition says; see [`Component::output_count`].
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
            Self::Chip => unreachable!("chips are evaluated by their own circuit"),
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

/// A circuit packaged as a part. The definition is stored once in the
/// [`Circuit`] and shared by every chip placed from it.
///
/// The chip's inputs are the switches and clocks of the circuit it was made
/// from and its outputs are the lamps, each in order from the top of the
/// canvas down, and the pins carry their names.
#[derive(Debug)]
pub struct ChipDef {
    name: String,
    /// The circuit as it was made, with every switch off and every flip-flop
    /// cleared; each chip starts as a copy of it.
    template: Circuit,
    inputs: Vec<ComponentId>,
    outputs: Vec<ComponentId>,
}

impl ChipDef {
    /// A definition made from the parts of `inside`. Chips among them keep
    /// the definitions they were placed from; `inside`'s own list of
    /// definitions is not part of it.
    fn build(name: &str, inside: &Circuit) -> Result<Self, ChipError> {
        // Top to bottom, then left to right, like the pins will be drawn.
        let pins = |wanted: fn(ComponentKind) -> bool| {
            let mut found: Vec<&Component> = inside
                .components
                .iter()
                .filter(|c| wanted(c.kind))
                .collect();
            found.sort_by(|a, b| {
                a.pos
                    .y
                    .total_cmp(&b.pos.y)
                    .then(a.pos.x.total_cmp(&b.pos.x))
                    .then(a.id.cmp(&b.id))
            });
            found.into_iter().map(|c| c.id).collect::<Vec<_>>()
        };
        let inputs = pins(|k| k.is_source());
        let outputs = pins(|k| k == ComponentKind::Lamp);
        if inputs.is_empty() {
            return Err(ChipError::NoInputs);
        }
        if outputs.is_empty() {
            return Err(ChipError::NoOutputs);
        }
        let mut template = inside.clone();
        template.chips.clear();
        template.forbidden = None;
        template.clear_state();
        Ok(Self {
            name: name.to_owned(),
            template,
            inputs,
            outputs,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The circuit inside, with every part off.
    pub fn template(&self) -> &Circuit {
        &self.template
    }

    pub fn input_names(&self) -> Vec<&str> {
        self.pin_names(&self.inputs)
    }

    /// The switch or clock behind each input pin, with the pin's name. These
    /// stay the same when pins change places, so they say which pin is which.
    pub fn input_parts(&self) -> Vec<(ComponentId, &str)> {
        self.inputs
            .iter()
            .copied()
            .zip(self.input_names())
            .collect()
    }

    /// Like [`Self::input_parts`], for the lamp behind each output pin.
    pub fn output_parts(&self) -> Vec<(ComponentId, &str)> {
        self.outputs
            .iter()
            .copied()
            .zip(self.output_names())
            .collect()
    }

    pub fn output_names(&self) -> Vec<&str> {
        self.pin_names(&self.outputs)
    }

    fn pin_names(&self, ids: &[ComponentId]) -> Vec<&str> {
        ids.iter()
            .filter_map(|&id| self.template.component(id))
            .map(|c| c.label.as_str())
            .collect()
    }
}

/// The state of one chip placed on the canvas: its own copy of the
/// definition's circuit, so each chip remembers its own flip-flop bits.
#[derive(Clone, Debug)]
struct ChipInstance {
    def: Arc<ChipDef>,
    circuit: Circuit,
    /// The level of each output pin, as of the last time the chip settled.
    outputs: Vec<bool>,
}

impl ChipInstance {
    fn new(def: Arc<ChipDef>) -> Self {
        Self {
            circuit: def.template.clone(),
            outputs: vec![false; def.outputs.len()],
            def,
        }
    }

    /// Feeds the chip's input pins into its circuit and lets the gates in it
    /// settle. `None` if they don't; otherwise whether an output changed.
    fn evaluate(&mut self, inputs: &[bool]) -> Option<bool> {
        for (&id, &level) in self.def.inputs.iter().zip(inputs) {
            if let Some(c) = self.circuit.component_mut(id) {
                c.switch_on = level;
            }
        }
        if !self.circuit.settle_gates() {
            return None;
        }
        let outputs: Vec<bool> = self
            .def
            .outputs
            .iter()
            .map(|&id| self.circuit.component(id).is_some_and(|c| c.value))
            .collect();
        let changed = outputs != self.outputs;
        self.outputs = outputs;
        Some(changed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipError {
    /// The name is empty.
    Blank,
    /// Another chip already has this name.
    Taken,
    /// A chip would end up inside itself, directly or through another chip
    /// that has it inside.
    Cycle,
    /// Without a switch or a clock there is nothing to wire into.
    NoInputs,
    /// Without a lamp there is nothing to wire out of.
    NoOutputs,
}

impl ChipError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Blank => "Give the chip a name.",
            Self::Taken => "Another chip already has that name.",
            Self::Cycle => {
                "A chip can't go inside itself, not even through another chip that has it inside."
            }
            Self::NoInputs => {
                "The circuit needs at least one switch or clock, which become the chip's inputs."
            }
            Self::NoOutputs => {
                "The circuit needs at least one lamp, which becomes one of the chip's outputs."
            }
        }
    }
}

/// One chip placed from a definition, as it is in the circuit that has it:
/// on the canvas, or in a chip's definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipCopy {
    pub id: ComponentId,
    pub label: String,
}

/// Where chips made from a definition are placed: on the canvas, or inside
/// another chip's definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipUse {
    /// The chip whose definition holds the copies, or `None` for the canvas.
    pub holder: Option<String>,
    /// The copies there.
    pub copies: Vec<ChipCopy>,
    /// For a holder: whether it is itself placed anywhere. If not, taking it
    /// out would free the chips inside it too.
    pub holder_in_use: bool,
}

/// Which pin of a part, for telling wires apart. A chip's pins are named by
/// the switch, clock or lamp inside that they are, because their numbers
/// change when the chip is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinKey {
    Index(usize),
    Part(ComponentId),
}

/// A wire that reads the same after the pins of the chips it joins change places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StableWire {
    pub from: (ComponentId, PinKey),
    pub to: (ComponentId, PinKey),
}

/// The bits held inside a chip: which of its gates and flip-flops are high,
/// in the order of the parts in its definition, and the same for each chip
/// inside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChipState {
    pub high: Vec<bool>,
    /// Chips inside, by the position of the part in the definition.
    pub chips: Vec<(usize, ChipState)>,
}

/// Swaps `new` in for every chip in `components` that was placed from the
/// definition of the same name. Wires stay on the pins they were on and go
/// where the pin is gone. A chip keeps the bits it holds, as far as the
/// parts inside it are still there. Returns whether any chip changed.
fn swap_chips(components: &mut [Component], wires: &mut Vec<Wire>, new: &Arc<ChipDef>) -> bool {
    let stale: Vec<(ComponentId, Arc<ChipDef>)> = components
        .iter()
        .filter_map(|c| {
            let def = &c.chip.as_ref()?.def;
            (def.name == new.name && !Arc::ptr_eq(def, new)).then(|| (c.id, def.clone()))
        })
        .collect();
    if stale.is_empty() {
        return false;
    }
    let moved = |from: &[ComponentId], to: &[ComponentId], at: usize| {
        from.get(at).and_then(|id| to.iter().position(|t| t == id))
    };
    wires.retain_mut(|w| {
        if let Some((_, old)) = stale.iter().find(|(id, _)| *id == w.to.component) {
            match moved(&old.inputs, &new.inputs, w.to.index) {
                Some(i) => w.to.index = i,
                None => return false,
            }
        }
        if let Some((_, old)) = stale.iter().find(|(id, _)| *id == w.from.component) {
            match moved(&old.outputs, &new.outputs, w.from.index) {
                Some(i) => w.from.index = i,
                None => return false,
            }
        }
        true
    });
    for c in components.iter_mut() {
        if !stale.iter().any(|(id, _)| *id == c.id) {
            continue;
        }
        let Some(before) = c.chip.take() else {
            continue;
        };
        let mut instance = ChipInstance::new(new.clone());
        copy_state(&before.circuit, &mut instance.circuit);
        c.inputs = new.inputs.len();
        c.chip = Some(Box::new(instance));
    }
    true
}

/// Carries the bits of `from` over to the parts of `to` that are still the
/// same parts, chips inside included.
fn copy_state(from: &Circuit, to: &mut Circuit) {
    for part in &mut to.components {
        let Some(was) = from.component(part.id).filter(|was| was.kind == part.kind) else {
            continue;
        };
        part.switch_on = was.switch_on;
        part.value = was.value;
        part.clock_seen = was.clock_seen;
        part.edges = was.edges;
        part.last_edge = was.last_edge.clone();
        if let (Some(now), Some(before)) = (part.chip.as_deref_mut(), was.chip.as_deref()) {
            copy_state(&before.circuit, &mut now.circuit);
        }
    }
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
    /// What a flip-flop takes at the clock edge being processed.
    pending: Option<(bool, EdgeSample)>,
    /// The circuit inside a chip.
    chip: Option<Box<ChipInstance>>,
}

impl Component {
    /// The definition this part was placed from, if it is a chip.
    pub fn chip(&self) -> Option<&ChipDef> {
        self.chip.as_deref().map(|c| &*c.def)
    }

    /// The circuit inside a chip, in its current state.
    pub fn chip_circuit(&self) -> Option<&Circuit> {
        self.chip.as_deref().map(|c| &c.circuit)
    }

    /// The definition this part was placed from, shared with the other chips
    /// of the same kind.
    pub fn chip_def(&self) -> Option<&Arc<ChipDef>> {
        self.chip.as_deref().map(|c| &c.def)
    }

    /// For a chip's output pin, the lamp inside it that the pin is. The lamp
    /// stays the same if the pin changes places, and is gone if the pin is.
    pub fn output_anchor(&self, index: usize) -> Option<ComponentId> {
        self.chip()?.outputs.get(index).copied()
    }

    /// Where the chip's output pin behind `anchor` is now, if it still is.
    pub fn output_index_of(&self, anchor: ComponentId) -> Option<usize> {
        self.chip()?.outputs.iter().position(|&id| id == anchor)
    }

    fn input_key(&self, index: usize) -> PinKey {
        match self.chip().and_then(|d| d.inputs.get(index)) {
            Some(&part) => PinKey::Part(part),
            None => PinKey::Index(index),
        }
    }

    fn output_key(&self, index: usize) -> PinKey {
        match self.output_anchor(index) {
            Some(part) => PinKey::Part(part),
            None => PinKey::Index(index),
        }
    }

    pub fn output_count(&self) -> usize {
        match self.chip() {
            Some(def) => def.outputs.len(),
            None => self.kind.output_count(),
        }
    }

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
        if let Some(chip) = &self.chip {
            return chip.outputs.get(index).copied().unwrap_or(false);
        }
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
    chips: Vec<Arc<ChipDef>>,
    /// While this circuit is the inside of a chip being edited, that chip's
    /// name: the chip can't be placed in it.
    forbidden: Option<String>,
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
                    && match (&a.chip, &b.chip) {
                        (None, None) => true,
                        (Some(x), Some(y)) => {
                            x.def.name == y.def.name && x.circuit.same_state(&y.circuit)
                        }
                        _ => false,
                    }
            })
    }

    /// The chip definitions saved with this circuit, in the order they were made.
    pub fn chips(&self) -> &[Arc<ChipDef>] {
        &self.chips
    }

    pub fn components(&self) -> &[Component] {
        &self.components
    }

    pub fn wires(&self) -> &[Wire] {
        &self.wires
    }

    /// `wire` of this circuit, with chip pins told apart by the part inside
    /// that they are rather than by number.
    pub fn stable_wire(&self, wire: &Wire) -> StableWire {
        let key = |id: ComponentId, index: usize, output: bool| {
            let pin = match self.component(id) {
                Some(c) if output => c.output_key(index),
                Some(c) => c.input_key(index),
                None => PinKey::Index(index),
            };
            (id, pin)
        };
        StableWire {
            from: key(wire.from.component, wire.from.index, true),
            to: key(wire.to.component, wire.to.index, false),
        }
    }

    pub fn stable_wires(&self) -> Vec<StableWire> {
        self.wires.iter().map(|w| self.stable_wire(w)).collect()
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

    /// Places a part. Chips come from [`Self::add_chip`] instead.
    pub fn add(&mut self, kind: ComponentKind, pos: Pos2) -> ComponentId {
        assert!(kind != ComponentKind::Chip, "place chips with add_chip");
        let label = self.next_label(kind);
        let id = self.push_component(kind, pos, label, kind.input_count(), None);
        self.rewired();
        id
    }

    fn push_component(
        &mut self,
        kind: ComponentKind,
        pos: Pos2,
        label: String,
        inputs: usize,
        chip: Option<Box<ChipInstance>>,
    ) -> ComponentId {
        let id = ComponentId(self.next_id);
        self.next_id += 1;
        self.components.push(Component {
            id,
            kind,
            pos,
            label,
            inputs,
            switch_on: false,
            value: false,
            clock_seen: false,
            edges: 0,
            last_edge: None,
            pending: None,
            chip,
        });
        id
    }

    /// Places a copy of chip definition number `chip` (see [`Self::chips`]),
    /// or nothing if there is no such definition or [`Self::can_place_chip`]
    /// says no. The copy starts cleared.
    pub fn add_chip(&mut self, chip: usize, pos: Pos2) -> Option<ComponentId> {
        if !self.can_place_chip(chip) {
            return None;
        }
        let def = self.chips.get(chip)?.clone();
        let taken = |label: &str| self.components.iter().any(|c| c.label == label);
        let label = std::iter::once(def.name.clone())
            .chain((2..).map(|n| format!("{} {n}", def.name)))
            .find(|l| !taken(l))
            .unwrap();
        let inputs = def.inputs.len();
        let instance = Box::new(ChipInstance::new(def));
        let id = self.push_component(ComponentKind::Chip, pos, label, inputs, Some(instance));
        self.rewired();
        Some(id)
    }

    /// Whether a copy of chip definition number `chip` may go in this circuit.
    /// Not if it is the chip this circuit is the inside of, or has that chip
    /// inside it somewhere, since a chip can't contain itself.
    pub fn can_place_chip(&self, chip: usize) -> bool {
        let Some(def) = self.chips.get(chip) else {
            return false;
        };
        match &self.forbidden {
            Some(name) => def.name != *name && !def.template.mentions(name),
            None => true,
        }
    }

    /// Whether a chip called `name` is somewhere in this circuit, however deep.
    fn mentions(&self, name: &str) -> bool {
        self.components
            .iter()
            .filter_map(|c| c.chip())
            .any(|d| d.name == name || d.template.mentions(name))
    }

    /// Saves the circuit on the canvas as a chip definition called `name`
    /// (spaces at the ends are dropped) and returns its number. The canvas is
    /// left as it is. Its switches and clocks become the chip's inputs and its
    /// lamps the outputs, named as they are named here, so every pin is named
    /// and no two share a name. Chips on the canvas become chips inside.
    pub fn define_chip(&mut self, name: &str) -> Result<usize, ChipError> {
        let canvas = self.clone();
        self.add_chip_definition(name, &canvas)
    }

    /// Like [`Self::define_chip`], for the circuit `inside` instead of the
    /// canvas. Only its parts and wires matter, not its own list of definitions.
    pub fn add_chip_definition(
        &mut self,
        name: &str,
        inside: &Circuit,
    ) -> Result<usize, ChipError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ChipError::Blank);
        }
        if self.chips.iter().any(|c| c.name == name) {
            return Err(ChipError::Taken);
        }
        let def = ChipDef::build(name, inside)?;
        self.chips.push(Arc::new(def));
        self.bump_revision();
        Ok(self.chips.len() - 1)
    }

    /// An empty circuit that knows the same chip definitions.
    pub fn empty_with_chips(&self) -> Circuit {
        Circuit {
            chips: self.chips.clone(),
            ..Circuit::new()
        }
    }

    /// The circuit inside chip definition `index`, as a circuit of its own to
    /// edit, or `None` if there is no such definition. Chips can be placed in
    /// it, except that one itself. Feed the result back with
    /// [`Self::redefine_chip`].
    pub fn chip_workbench(&self, index: usize) -> Option<Circuit> {
        self.chips.get(index).map(|d| self.workbench_of(d))
    }

    /// Like [`Self::chip_workbench`], for the definition the chip `id` on the
    /// canvas was placed from.
    pub fn chip_workbench_of(&self, id: ComponentId) -> Option<Circuit> {
        let def = self.component(id)?.chip.as_ref()?.def.clone();
        Some(self.workbench_of(&def))
    }

    fn workbench_of(&self, def: &ChipDef) -> Circuit {
        let mut inside = def.template.clone();
        inside.chips = self.chips.clone();
        inside.forbidden = Some(def.name.clone());
        inside
    }

    /// Everywhere chips made from the definition called `name` are placed: on
    /// the canvas first, then inside each other definition that holds some.
    /// Empty if nothing uses it, or if there is no such definition.
    pub fn chip_uses(&self, name: &str) -> Vec<ChipUse> {
        let copies_in = |circuit: &Circuit| -> Vec<ChipCopy> {
            circuit
                .components
                .iter()
                .filter(|c| c.chip().is_some_and(|d| d.name == name))
                .map(|c| ChipCopy {
                    id: c.id,
                    label: c.label.clone(),
                })
                .collect()
        };
        let mut uses = Vec::new();
        let on_canvas = copies_in(self);
        if !on_canvas.is_empty() {
            uses.push(ChipUse {
                holder: None,
                copies: on_canvas,
                holder_in_use: true,
            });
        }
        for def in self.chips.iter().filter(|d| d.name != name) {
            let copies = copies_in(&def.template);
            if !copies.is_empty() {
                uses.push(ChipUse {
                    holder: Some(def.name.clone()),
                    copies,
                    holder_in_use: self.is_placed(&def.name),
                });
            }
        }
        uses
    }

    /// Whether the definition called `name` is used on the canvas, or inside a
    /// definition that is used.
    fn is_placed(&self, name: &str) -> bool {
        self.chip_uses(name)
            .iter()
            .any(|u| u.holder.is_none() || u.holder_in_use)
    }

    /// Takes the definition called `name` out of the project, if nothing
    /// uses it. If something does, nothing changes and the places are returned.
    /// Whether or not there is such a definition, `Ok` means it is not there now.
    pub fn remove_chip_definition(&mut self, name: &str) -> Result<(), Vec<ChipUse>> {
        let uses = self.chip_uses(name);
        if !uses.is_empty() {
            return Err(uses);
        }
        let before = self.chips.len();
        self.chips.retain(|d| d.name != name);
        if self.chips.len() != before {
            self.bump_revision();
        }
        Ok(())
    }

    /// Replaces the definition called `name` with the circuit `inside` (as
    /// edited from [`Self::chip_workbench`]), in every chip placed from it,
    /// in this circuit and inside other chips. Wires into and out of the
    /// chips stay on the pins they were on, wherever those pins have moved
    /// to, and are dropped only where the switch, clock or lamp behind the
    /// pin is gone. Flip-flops inside keep their bits. Returns whether
    /// anything changed; if `inside` can't be that chip, nothing does.
    pub fn redefine_chip(&mut self, name: &str, inside: &Circuit) -> Result<bool, ChipError> {
        let Some(old) = self.chips.iter().find(|d| d.name == name).cloned() else {
            return Ok(false);
        };
        if inside.mentions(name) {
            return Err(ChipError::Cycle);
        }
        let new = Arc::new(ChipDef::build(name, inside)?);
        let same_layout = old.template.components.len() == new.template.components.len()
            && old
                .template
                .components
                .iter()
                .zip(&new.template.components)
                .all(|(a, b)| a.pos == b.pos);
        if old.inputs == new.inputs
            && old.outputs == new.outputs
            && same_layout
            && old.template.same_state(&new.template)
        {
            return Ok(false);
        }
        self.replace_def(new);
        self.rewired();
        Ok(true)
    }

    /// Makes every chip definition in `current` the one this circuit uses,
    /// in the chips here and inside other chips. For a circuit that was put
    /// back to an earlier state by undo, which shouldn't bring back old
    /// versions of chips edited since. Returns whether anything changed.
    pub fn use_definitions_of(&mut self, current: &Circuit) -> bool {
        let mut changed = false;
        for def in &current.chips {
            changed |= self.replace_def(def.clone());
        }
        if changed {
            self.rewired();
        }
        changed
    }

    /// Swaps `new` in for the definition of the same name wherever it is used
    /// here: in the list of definitions, in chips on the canvas, and, by
    /// rebuilding them, in definitions that have it inside. Settling is up to
    /// the caller.
    fn replace_def(&mut self, new: Arc<ChipDef>) -> bool {
        let mut changed = false;
        if let Some(slot) = self.chips.iter_mut().find(|d| d.name == new.name)
            && !Arc::ptr_eq(slot, &new)
        {
            *slot = new.clone();
            changed = true;
        }
        changed |= swap_chips(&mut self.components, &mut self.wires, &new);
        for i in 0..self.chips.len() {
            let def = self.chips[i].clone();
            if def.name == new.name {
                continue;
            }
            let mut template = def.template.clone();
            if swap_chips(&mut template.components, &mut template.wires, &new) {
                template.settle(false);
                let rebuilt = Arc::new(ChipDef {
                    name: def.name.clone(),
                    template,
                    inputs: def.inputs.clone(),
                    outputs: def.outputs.clone(),
                });
                changed |= self.replace_def(rebuilt);
            }
        }
        changed
    }

    /// Everything off and every flip-flop cleared, chips inside included.
    fn clear_state(&mut self) {
        for c in &mut self.components {
            c.switch_on = false;
            c.value = false;
            c.clock_seen = false;
            c.edges = 0;
            c.last_edge = None;
            c.pending = None;
            if let Some(chip) = c.chip.as_deref_mut() {
                *chip = ChipInstance::new(chip.def.clone());
            }
        }
        self.settle(false);
    }

    /// Turns the whole canvas into a chip, as [`Self::define_chip`] does, and
    /// puts one copy of it where the circuit was.
    pub fn replace_with_chip(&mut self, name: &str) -> Result<ComponentId, ChipError> {
        let index = self.define_chip(name)?;
        let at = self
            .components
            .iter()
            .fold(Pos2::new(f32::MAX, f32::MAX), |min, c| {
                Pos2::new(min.x.min(c.pos.x), min.y.min(c.pos.y))
            });
        self.components.clear();
        self.wires.clear();
        Ok(self.add_chip(index, at).expect("the chip was just defined"))
    }

    /// The bits a chip holds, so that [`Self::restore_chip_state`] can bring
    /// them back.
    pub fn chip_state(&self, id: ComponentId) -> ChipState {
        self.component(id)
            .and_then(|c| c.chip_circuit())
            .map(Circuit::bits)
            .unwrap_or_default()
    }

    fn bits(&self) -> ChipState {
        ChipState {
            high: self
                .components
                .iter()
                .map(|c| c.kind.is_gate() && c.kind != ComponentKind::Chip && c.value)
                .collect(),
            chips: self
                .components
                .iter()
                .enumerate()
                .filter_map(|(i, c)| Some((i, c.chip_circuit()?.bits())))
                .collect(),
        }
    }

    /// Sets the bits inside a chip from [`Self::chip_state`]. Settling is up to
    /// the caller, as for [`Self::restore_outputs`].
    pub fn restore_chip_state(&mut self, id: ComponentId, state: &ChipState) {
        if let Some(inner) = self
            .component_mut(id)
            .and_then(|c| c.chip.as_deref_mut())
            .map(|chip| &mut chip.circuit)
        {
            inner.restore_bits(state);
        }
    }

    fn restore_bits(&mut self, state: &ChipState) {
        for (c, &value) in self.components.iter_mut().zip(&state.high) {
            if c.kind.is_gate() && c.kind != ComponentKind::Chip {
                c.value = value;
            }
        }
        for (index, nested) in &state.chips {
            if let Some(chip) = self
                .components
                .get_mut(*index)
                .and_then(|c| c.chip.as_deref_mut())
            {
                chip.circuit.restore_bits(nested);
            }
        }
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
        if c.kind == ComponentKind::Chip {
            return;
        }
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
            Pin::Output(p) => p.index < c.output_count(),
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
                && c.kind != ComponentKind::Chip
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
        let max_passes = 2 * self.part_count() + 8;
        self.stable = false;
        for _ in 0..max_passes {
            if !self.settle_gates() {
                return;
            }
            if !self.sample_edges(edges) {
                self.stable = true;
                return;
            }
            self.apply_edges();
        }
    }

    /// Parts on the canvas plus the parts inside its chips.
    fn part_count(&self) -> usize {
        self.components
            .iter()
            .map(|c| 1 + c.chip.as_ref().map_or(0, |chip| chip.circuit.part_count()))
            .sum()
    }

    fn drivers(&self) -> Drivers {
        let index: HashMap<ComponentId, usize> = self
            .components
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id, i))
            .collect();
        self.wires
            .iter()
            .map(|w| (w.to, (index[&w.from.component], w.from.index)))
            .collect()
    }

    /// Step 2 of [`Self::settle`], first half: notes where each clock is and
    /// lines up the flip-flops (in chips too) that a rising edge triggers,
    /// all from the same settled state. False if there are none.
    fn sample_edges(&mut self, edges: bool) -> bool {
        let drivers = self.drivers();
        let mut any = false;
        for i in 0..self.components.len() {
            let c = &self.components[i];
            if c.kind == ComponentKind::Chip {
                if let Some(chip) = self.components[i].chip.as_deref_mut() {
                    any |= chip.circuit.sample_edges(edges);
                }
                continue;
            }
            if !c.kind.is_flip_flop() {
                continue;
            }
            let input = |index| read(&drivers, &self.components, c.id, index);
            let clock = input(c.kind.clock_input());
            let reset = input(c.kind.reset_input());
            if edges && clock && !c.clock_seen && !reset {
                let next = match c.kind {
                    ComponentKind::Jk => {
                        match (input(ComponentKind::JK_J), input(ComponentKind::JK_K)) {
                            (false, false) => c.value,
                            (true, false) => true,
                            (false, true) => false,
                            (true, true) => !c.value,
                        }
                    }
                    _ => input(ComponentKind::DFF_D),
                };
                let sample = (0..c.input_count()).map(input).collect();
                let serial = c.edges + 1;
                self.components[i].pending = Some((
                    next,
                    EdgeSample {
                        serial,
                        inputs: sample,
                    },
                ));
                any = true;
            }
            self.components[i].clock_seen = clock;
        }
        any
    }

    /// Second half: every flip-flop that was lined up changes at once.
    fn apply_edges(&mut self) {
        for c in &mut self.components {
            if let Some((next, sample)) = c.pending.take() {
                c.value = next;
                c.edges = sample.serial;
                c.last_edge = Some(sample);
            }
            if let Some(chip) = c.chip.as_deref_mut() {
                chip.circuit.apply_edges();
            }
        }
    }

    /// Step 1 of [`Self::settle`]. False if it didn't settle.
    fn settle_gates(&mut self) -> bool {
        let drivers = self.drivers();
        let max_passes = 2 * self.part_count() + 8;
        for _ in 0..max_passes {
            match self.gate_pass(&drivers) {
                Some(false) => return true,
                Some(true) => {}
                None => return false,
            }
        }
        false
    }

    /// Updates every part once, in order. Whether anything changed, or `None`
    /// if the circuit inside a chip didn't settle.
    fn gate_pass(&mut self, drivers: &Drivers) -> Option<bool> {
        let mut changed = false;
        let mut inputs = Vec::with_capacity(2);
        for i in 0..self.components.len() {
            let c = &self.components[i];
            let id = c.id;
            if c.kind.is_flip_flop() {
                if c.value && read(drivers, &self.components, id, c.kind.reset_input()) {
                    self.components[i].value = false;
                    self.components[i].last_edge = None;
                    changed = true;
                }
                continue;
            }
            inputs.clear();
            inputs.extend(
                (0..c.input_count()).map(|index| read(drivers, &self.components, id, index)),
            );
            if c.kind == ComponentKind::Chip {
                if let Some(chip) = self.components[i].chip.as_deref_mut() {
                    changed |= chip.evaluate(&inputs)?;
                }
                continue;
            }
            let value = c.kind.evaluate(&inputs, c.switch_on);
            if value != c.value {
                self.components[i].value = value;
                changed = true;
            }
        }
        Some(changed)
    }
}

/// For each input pin with a wire, the index of the part driving it and which
/// of its outputs.
type Drivers = HashMap<InputPin, (usize, usize)>;

/// The level on an input pin of part `id`; an unwired pin reads 0.
fn read(drivers: &Drivers, components: &[Component], id: ComponentId, index: usize) -> bool {
    drivers
        .get(&InputPin {
            component: id,
            index,
        })
        .is_some_and(|&(d, output)| components[d].output(output))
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

    /// A, B on the left; XOR (S) and AND (C) on the right, in that order.
    fn half_adder() -> Circuit {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::new(0.0, 0.0));
        let b = c.add(ComponentKind::Switch, Pos2::new(0.0, 100.0));
        let xor = c.add(ComponentKind::Xor, Pos2::new(100.0, 0.0));
        let and = c.add(ComponentKind::And, Pos2::new(100.0, 100.0));
        let s = c.add(ComponentKind::Lamp, Pos2::new(200.0, 0.0));
        let carry = c.add(ComponentKind::Lamp, Pos2::new(200.0, 100.0));
        c.set_label(s, "S");
        c.set_label(carry, "C");
        for gate in [xor, and] {
            c.connect(output(a), input(gate, 0)).unwrap();
            c.connect(output(b), input(gate, 1)).unwrap();
        }
        c.connect(output(xor), input(s, 0)).unwrap();
        c.connect(output(and), input(carry, 0)).unwrap();
        c
    }

    fn pin_out(component: ComponentId, index: usize) -> Pin {
        Pin::Output(OutputPin { component, index })
    }

    #[test]
    fn a_chip_has_the_names_of_the_switches_and_lamps_as_pins() {
        let mut c = half_adder();
        let index = c.define_chip("Half Adder").unwrap();
        let def = &c.chips()[index];
        assert_eq!(def.name(), "Half Adder");
        assert_eq!(def.input_names(), ["A", "B"]);
        assert_eq!(def.output_names(), ["S", "C"]);

        let chip = c.add_chip(index, Pos2::ZERO).unwrap();
        let part = c.component(chip).unwrap();
        assert_eq!((part.input_count(), part.output_count()), (2, 2));
        assert_eq!(part.label, "Half Adder");
        let second = c.add_chip(index, Pos2::ZERO).unwrap();
        assert_eq!(c.component(second).unwrap().label, "Half Adder 2");
    }

    #[test]
    fn two_half_adders_wired_together_make_a_full_adder() {
        let mut c = half_adder();
        let index = c.define_chip("Half Adder").unwrap();
        let mut full = Circuit::new();
        full.chips = c.chips.clone();
        let a = full.add(ComponentKind::Switch, Pos2::ZERO);
        let b = full.add(ComponentKind::Switch, Pos2::ZERO);
        let cin = full.add(ComponentKind::Switch, Pos2::ZERO);
        let first = full.add_chip(index, Pos2::ZERO).unwrap();
        let second = full.add_chip(index, Pos2::ZERO).unwrap();
        let or = full.add(ComponentKind::Or, Pos2::ZERO);
        let sum = full.add(ComponentKind::Lamp, Pos2::ZERO);
        let carry = full.add(ComponentKind::Lamp, Pos2::ZERO);
        full.connect(output(a), input(first, 0)).unwrap();
        full.connect(output(b), input(first, 1)).unwrap();
        full.connect(pin_out(first, 0), input(second, 0)).unwrap();
        full.connect(output(cin), input(second, 1)).unwrap();
        full.connect(pin_out(first, 1), input(or, 0)).unwrap();
        full.connect(pin_out(second, 1), input(or, 1)).unwrap();
        full.connect(pin_out(second, 0), input(sum, 0)).unwrap();
        full.connect(output(or), input(carry, 0)).unwrap();

        for n in 0..8u8 {
            let bits = [n & 1 != 0, n & 2 != 0, n & 4 != 0];
            for (switch, bit) in [a, b, cin].into_iter().zip(bits) {
                set(&mut full, switch, bit);
            }
            let total = bits.iter().filter(|&&b| b).count();
            assert_eq!(lit(&full, sum), total % 2 == 1, "sum for {bits:?}");
            assert_eq!(lit(&full, carry), total >= 2, "carry for {bits:?}");
        }
    }

    #[test]
    fn a_chip_refuses_circuits_it_cannot_be_made_from() {
        let mut c = Circuit::new();
        assert_eq!(c.define_chip("X"), Err(ChipError::NoInputs));
        c.add(ComponentKind::Switch, Pos2::ZERO);
        assert_eq!(c.define_chip("X"), Err(ChipError::NoOutputs));
        c.add(ComponentKind::Lamp, Pos2::ZERO);
        assert_eq!(c.define_chip("  "), Err(ChipError::Blank));
        assert!(c.define_chip("X").is_ok());
        assert_eq!(c.define_chip("X"), Err(ChipError::Taken));
        let chip = c.add_chip(0, Pos2::ZERO).unwrap();
        c.remove(c.components()[0].id);
        assert!(c.component(chip).is_some());
        let mut with_chip = Circuit::new();
        with_chip.chips = c.chips.clone();
        with_chip.add_chip(0, Pos2::ZERO).unwrap();
        with_chip.add(ComponentKind::Switch, Pos2::ZERO);
        with_chip.add(ComponentKind::Lamp, Pos2::ZERO);
        assert!(with_chip.define_chip("Y").is_ok(), "chips can hold chips");
    }

    /// CLK and D in, Q out: one D flip-flop.
    fn one_bit_register() -> Circuit {
        let mut c = Circuit::new();
        let d = c.add(ComponentKind::Switch, Pos2::new(0.0, 0.0));
        let clk = c.add(ComponentKind::Clock, Pos2::new(0.0, 100.0));
        let ff = c.add(ComponentKind::Dff, Pos2::new(100.0, 0.0));
        let q = c.add(ComponentKind::Lamp, Pos2::new(200.0, 0.0));
        c.set_label(d, "D");
        c.set_label(q, "Q");
        c.connect(output(d), input(ff, ComponentKind::DFF_D))
            .unwrap();
        c.connect(output(clk), input(ff, ComponentKind::DFF_CLK))
            .unwrap();
        c.connect(output(ff), input(q, 0)).unwrap();
        c
    }

    #[test]
    fn chips_with_flip_flops_sample_together_on_a_shared_clock() {
        let mut c = one_bit_register();
        let index = c.define_chip("Bit").unwrap();
        assert_eq!(c.chips()[index].input_names(), ["D", "CLK"]);

        let mut c = Circuit::new();
        c.chips = {
            let mut def = one_bit_register();
            def.define_chip("Bit").unwrap();
            def.chips
        };
        let d = c.add(ComponentKind::Switch, Pos2::ZERO);
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        // Placed back to front, so evaluation order can't be what makes it work.
        let second = c.add_chip(0, Pos2::ZERO).unwrap();
        let first = c.add_chip(0, Pos2::ZERO).unwrap();
        c.connect(output(d), input(first, 0)).unwrap();
        c.connect(pin_out(first, 0), input(second, 0)).unwrap();
        for chip in [first, second] {
            c.connect(output(clk), input(chip, 1)).unwrap();
        }
        let q = |c: &Circuit, chip| {
            c.output_value(OutputPin {
                component: chip,
                index: 0,
            })
        };

        set(&mut c, d, true);
        assert_eq!((q(&c, first), q(&c, second)), (false, false), "no edge yet");
        c.step_clock(clk);
        assert_eq!((q(&c, first), q(&c, second)), (true, false));
        c.step_clock(clk);
        c.step_clock(clk);
        assert_eq!((q(&c, first), q(&c, second)), (true, true));
        set(&mut c, d, false);
        c.step_clock(clk);
        c.step_clock(clk);
        assert_eq!((q(&c, first), q(&c, second)), (false, true));
    }

    #[test]
    fn wiring_a_chip_never_counts_as_a_clock_edge() {
        let mut c = Circuit::new();
        c.chips = {
            let mut def = one_bit_register();
            def.define_chip("Bit").unwrap();
            def.chips
        };
        let d = c.add(ComponentKind::Switch, Pos2::ZERO);
        let clk = c.add(ComponentKind::Clock, Pos2::ZERO);
        let chip = c.add_chip(0, Pos2::ZERO).unwrap();
        set(&mut c, d, true);
        c.step_clock(clk);
        c.connect(output(d), input(chip, 0)).unwrap();
        c.connect(output(clk), input(chip, 1)).unwrap();
        assert!(!c.output_value(OutputPin {
            component: chip,
            index: 0
        }));
    }

    #[test]
    fn turning_the_canvas_into_a_chip_leaves_one_chip_where_it_was() {
        let mut c = half_adder();
        let chip = c.replace_with_chip("Half Adder").unwrap();
        assert_eq!(c.components().len(), 1);
        assert!(c.wires().is_empty());
        assert_eq!(c.component(chip).unwrap().pos, Pos2::ZERO);
        assert_eq!(c.chips().len(), 1);
    }

    /// One chip made from the half adder, with a lamp on each of its outputs.
    fn half_adder_chip_with_lamps() -> (Circuit, ComponentId, ComponentId, ComponentId, ComponentId)
    {
        let mut outer = Circuit::new();
        outer.chips = {
            let mut def = half_adder();
            def.define_chip("Half Adder").unwrap();
            def.chips
        };
        let a = outer.add(ComponentKind::Switch, Pos2::ZERO);
        let chip = outer.add_chip(0, Pos2::ZERO).unwrap();
        let s_lamp = outer.add(ComponentKind::Lamp, Pos2::ZERO);
        let c_lamp = outer.add(ComponentKind::Lamp, Pos2::ZERO);
        outer.connect(output(a), input(chip, 0)).unwrap();
        outer.connect(output(a), input(chip, 1)).unwrap();
        outer.connect(pin_out(chip, 0), input(s_lamp, 0)).unwrap();
        outer.connect(pin_out(chip, 1), input(c_lamp, 0)).unwrap();
        (outer, a, chip, s_lamp, c_lamp)
    }

    fn part(c: &Circuit, label: &str) -> ComponentId {
        c.components().iter().find(|p| p.label == label).unwrap().id
    }

    #[test]
    fn editing_a_chip_changes_every_copy_and_keeps_wires_on_their_pins() {
        let (mut outer, a, chip, s_lamp, c_lamp) = half_adder_chip_with_lamps();
        let second = outer.add_chip(0, Pos2::ZERO).unwrap();
        outer.connect(output(a), input(second, 0)).unwrap();
        outer.connect(output(a), input(second, 1)).unwrap();
        let wires = outer.wires().to_vec();

        // Swap the sum and carry lamps, so the pins change places, and make
        // the carry an OR instead of an AND.
        let mut inside = outer.chip_workbench(0).unwrap();
        let (s, carry) = (part(&inside, "S"), part(&inside, "C"));
        inside.move_to(s, Pos2::new(200.0, 100.0));
        inside.move_to(carry, Pos2::new(200.0, 0.0));
        let and = inside
            .components()
            .iter()
            .find(|c| c.kind == ComponentKind::And)
            .unwrap()
            .id;
        inside.remove(and);
        let or = inside.add(ComponentKind::Or, Pos2::new(100.0, 100.0));
        let (sw_a, sw_b) = (part(&inside, "A"), part(&inside, "B"));
        inside.connect(output(sw_a), input(or, 0)).unwrap();
        inside.connect(output(sw_b), input(or, 1)).unwrap();
        inside.connect(output(or), input(carry, 0)).unwrap();

        assert_eq!(outer.redefine_chip("Half Adder", &inside), Ok(true));
        assert_eq!(outer.chips()[0].output_names(), ["C", "S"]);
        // Each wire stayed on the same named pin, which is now the other index.
        let from_pin = |w: &Wire| (w.from.component, w.from.index);
        let moved: Vec<_> = outer
            .wires()
            .iter()
            .filter(|w| w.to.component == s_lamp || w.to.component == c_lamp)
            .map(|w| (w.to.component, from_pin(w)))
            .collect();
        assert!(moved.contains(&(s_lamp, (chip, 1))), "{moved:?}");
        assert!(moved.contains(&(c_lamp, (chip, 0))), "{moved:?}");
        assert_eq!(outer.wires().len(), wires.len());

        // The new behaviour shows in both copies: A = B = 1 gives sum 0, carry 1.
        set(&mut outer, a, true);
        assert!(lit(&outer, c_lamp) && !lit(&outer, s_lamp));
        assert!(outer.output_value(OutputPin {
            component: second,
            index: 0
        }));
        // And the copies still share one definition.
        assert_eq!(outer.chips().len(), 1);
        assert!(std::ptr::eq(
            outer.component(chip).unwrap().chip().unwrap(),
            outer.component(second).unwrap().chip().unwrap()
        ));
    }

    #[test]
    fn deleting_a_pin_inside_drops_only_its_wires() {
        let (mut outer, a, chip, s_lamp, c_lamp) = half_adder_chip_with_lamps();
        let mut inside = outer.chip_workbench(0).unwrap();
        inside.remove(part(&inside, "C"));
        assert_eq!(outer.redefine_chip("Half Adder", &inside), Ok(true));
        assert_eq!(outer.chips()[0].output_names(), ["S"]);
        assert!(
            outer
                .wire_into(InputPin {
                    component: c_lamp,
                    index: 0
                })
                .is_none()
        );
        assert!(
            outer
                .wire_into(InputPin {
                    component: s_lamp,
                    index: 0
                })
                .is_some()
        );
        assert_eq!(outer.component(chip).unwrap().output_count(), 1);
        set(&mut outer, a, true);
        assert!(!lit(&outer, s_lamp), "A = B = 1 still adds to sum 0");
    }

    #[test]
    fn a_circuit_that_cannot_be_a_chip_leaves_the_copies_alone() {
        let (mut outer, _, chip, _, _) = half_adder_chip_with_lamps();
        let mut inside = outer.chip_workbench(0).unwrap();
        inside.remove(part(&inside, "S"));
        inside.remove(part(&inside, "C"));
        let revision = outer.revision();
        assert_eq!(
            outer.redefine_chip("Half Adder", &inside),
            Err(ChipError::NoOutputs)
        );
        assert_eq!(outer.revision(), revision);
        assert_eq!(outer.component(chip).unwrap().output_count(), 2);
    }

    #[test]
    fn flipping_a_switch_inside_or_changing_nothing_is_not_an_edit() {
        let (mut outer, _, _, _, _) = half_adder_chip_with_lamps();
        let mut inside = outer.chip_workbench(0).unwrap();
        let revision = outer.revision();
        assert_eq!(outer.redefine_chip("Half Adder", &inside), Ok(false));
        let a = part(&inside, "A");
        inside.set_switch(a, true);
        assert_eq!(outer.redefine_chip("Half Adder", &inside), Ok(false));
        assert_eq!(outer.revision(), revision);
    }

    #[test]
    fn flip_flops_keep_their_bits_when_a_chip_is_edited() {
        let mut outer = Circuit::new();
        outer.chips = {
            let mut def = one_bit_register();
            def.define_chip("Bit").unwrap();
            def.chips
        };
        let d = outer.add(ComponentKind::Switch, Pos2::ZERO);
        let clk = outer.add(ComponentKind::Clock, Pos2::ZERO);
        let chip = outer.add_chip(0, Pos2::ZERO).unwrap();
        outer.connect(output(d), input(chip, 0)).unwrap();
        outer.connect(output(clk), input(chip, 1)).unwrap();
        set(&mut outer, d, true);
        outer.step_clock(clk);
        let q = |c: &Circuit| {
            c.output_value(OutputPin {
                component: chip,
                index: 0,
            })
        };
        assert!(q(&outer));

        let mut inside = outer.chip_workbench(0).unwrap();
        let lamp = part(&inside, "Q");
        inside.move_to(lamp, Pos2::new(300.0, 40.0));
        assert_eq!(outer.redefine_chip("Bit", &inside), Ok(true));
        assert!(q(&outer), "the bit survived");
        // The clock is still high, so settling after the edit was no new edge.
        set(&mut outer, d, false);
        assert!(q(&outer));
        outer.step_clock(clk);
        outer.step_clock(clk);
        assert!(!q(&outer));
    }

    /// A project with a Half Adder chip, a Full Adder chip made of two of them
    /// and an OR gate, and on the canvas: one Full Adder, one bare Half Adder.
    /// Returns the circuit and the Full Adder and Half Adder on the canvas.
    fn adders() -> (Circuit, ComponentId, ComponentId) {
        let mut ha = half_adder();
        ha.define_chip("Half Adder").unwrap();
        let mut fa = ha.empty_with_chips();
        let a = fa.add(ComponentKind::Switch, Pos2::new(0.0, 0.0));
        let b = fa.add(ComponentKind::Switch, Pos2::new(0.0, 100.0));
        let cin = fa.add(ComponentKind::Switch, Pos2::new(0.0, 200.0));
        fa.set_label(cin, "Cin");
        let h1 = fa.add_chip(0, Pos2::new(100.0, 0.0)).unwrap();
        let h2 = fa.add_chip(0, Pos2::new(200.0, 100.0)).unwrap();
        let or = fa.add(ComponentKind::Or, Pos2::new(300.0, 200.0));
        let sum = fa.add(ComponentKind::Lamp, Pos2::new(400.0, 0.0));
        let cout = fa.add(ComponentKind::Lamp, Pos2::new(400.0, 200.0));
        fa.set_label(sum, "Sum");
        fa.set_label(cout, "Cout");
        fa.connect(output(a), input(h1, 0)).unwrap();
        fa.connect(output(b), input(h1, 1)).unwrap();
        fa.connect(pin_out(h1, 0), input(h2, 0)).unwrap();
        fa.connect(output(cin), input(h2, 1)).unwrap();
        fa.connect(pin_out(h1, 1), input(or, 0)).unwrap();
        fa.connect(pin_out(h2, 1), input(or, 1)).unwrap();
        fa.connect(pin_out(h2, 0), input(sum, 0)).unwrap();
        fa.connect(output(or), input(cout, 0)).unwrap();
        fa.replace_with_chip("Full Adder").unwrap();

        let mut root = fa.empty_with_chips();
        let full = root.add_chip(1, Pos2::new(100.0, 0.0)).unwrap();
        let half = root.add_chip(0, Pos2::new(100.0, 200.0)).unwrap();
        (root, full, half)
    }

    /// Switches in, lamps out, around the chip `chip` with `n` inputs; returns the lamps.
    fn surround(
        c: &mut Circuit,
        chip: ComponentId,
        n: usize,
        outputs: usize,
    ) -> (Vec<ComponentId>, Vec<ComponentId>) {
        let switches: Vec<_> = (0..n)
            .map(|i| {
                let s = c.add(ComponentKind::Switch, Pos2::ZERO);
                c.set_label(s, format!("in{}{i}", chip.0));
                c.connect(output(s), input(chip, i)).unwrap();
                s
            })
            .collect();
        let lamps: Vec<_> = (0..outputs)
            .map(|i| {
                let l = c.add(ComponentKind::Lamp, Pos2::ZERO);
                c.set_label(l, format!("out{}{i}", chip.0));
                c.connect(pin_out(chip, i), input(l, 0)).unwrap();
                l
            })
            .collect();
        (switches, lamps)
    }

    #[test]
    fn a_chip_can_hold_chips_and_works_like_the_circuit_it_was_made_from() {
        let (mut root, full, _) = adders();
        let (switches, lamps) = surround(&mut root, full, 3, 2);
        let def = root.component(full).unwrap().chip().unwrap();
        assert_eq!(def.input_names(), ["A", "B", "Cin"]);
        assert_eq!(def.output_names(), ["Sum", "Cout"]);
        for n in 0..8u8 {
            let bits = [n & 1 != 0, n & 2 != 0, n & 4 != 0];
            for (switch, bit) in switches.iter().zip(bits) {
                set(&mut root, *switch, bit);
            }
            let total = bits.iter().filter(|&&b| b).count();
            assert_eq!(lit(&root, lamps[0]), total % 2 == 1, "sum for {bits:?}");
            assert_eq!(lit(&root, lamps[1]), total >= 2, "carry for {bits:?}");
        }
    }

    #[test]
    fn a_chip_cannot_be_placed_inside_itself_or_inside_a_chip_that_holds_it() {
        let (root, full, _) = adders();
        // Index 0 is the Half Adder, 1 the Full Adder, which holds Half Adders.
        let mut inside_full = root.chip_workbench_of(full).unwrap();
        assert!(
            inside_full.can_place_chip(0),
            "a Half Adder may go in a Full Adder"
        );
        assert!(
            !inside_full.can_place_chip(1),
            "a Full Adder may not go in itself"
        );
        assert!(inside_full.add_chip(1, Pos2::ZERO).is_none());

        let mut inside_half = root.chip_workbench(0).unwrap();
        assert!(!inside_half.can_place_chip(0), "not in itself");
        assert!(
            !inside_half.can_place_chip(1),
            "not in a chip that holds it"
        );
        assert!(inside_half.add_chip(1, Pos2::ZERO).is_none());
        assert!(!root.can_place_chip(7), "no such chip");

        // The same rule holds if such a circuit is handed in some other way.
        let mut sneaky = root.empty_with_chips();
        sneaky.add(ComponentKind::Switch, Pos2::ZERO);
        sneaky.add(ComponentKind::Lamp, Pos2::ZERO);
        sneaky.add_chip(1, Pos2::ZERO).unwrap();
        let mut root = root;
        let revision = root.revision();
        assert_eq!(
            root.redefine_chip("Half Adder", &sneaky),
            Err(ChipError::Cycle)
        );
        assert_eq!(
            root.redefine_chip("Full Adder", &sneaky),
            Err(ChipError::Cycle)
        );
        assert_eq!(root.revision(), revision);
    }

    #[test]
    fn editing_a_chip_inside_a_chip_changes_every_copy_everywhere() {
        let (mut root, full, half) = adders();
        let (full_in, full_out) = surround(&mut root, full, 3, 2);
        let (half_in, half_out) = surround(&mut root, half, 2, 2);

        // Open the Full Adder, then one of the Half Adders inside it.
        let mut inside_full = root.chip_workbench_of(full).unwrap();
        let inner_half = inside_full
            .components()
            .iter()
            .find(|c| c.kind == ComponentKind::Chip)
            .unwrap()
            .id;
        let mut inside_half = inside_full.chip_workbench_of(inner_half).unwrap();
        // Make the carry an OR instead of an AND.
        let and = inside_half
            .components()
            .iter()
            .find(|c| c.kind == ComponentKind::And)
            .unwrap()
            .id;
        inside_half.remove(and);
        let or = inside_half.add(ComponentKind::Or, Pos2::new(100.0, 100.0));
        let (a, b, carry) = (
            part(&inside_half, "A"),
            part(&inside_half, "B"),
            part(&inside_half, "C"),
        );
        inside_half.connect(output(a), input(or, 0)).unwrap();
        inside_half.connect(output(b), input(or, 1)).unwrap();
        inside_half.connect(output(or), input(carry, 0)).unwrap();

        // What the app does as the edit happens: into every level above, then
        // the chip around it into the levels above that.
        assert_eq!(
            inside_full.redefine_chip("Half Adder", &inside_half),
            Ok(true)
        );
        assert_eq!(root.redefine_chip("Half Adder", &inside_half), Ok(true));
        // The Full Adder was already rebuilt around the new Half Adder.
        assert_eq!(root.redefine_chip("Full Adder", &inside_full), Ok(false));

        // The Half Adder on the canvas changed: carry = A or B.
        set(&mut root, half_in[0], true);
        assert!(lit(&root, half_out[1]), "carry is now A or B");
        // And so did both inside the Full Adder: A alone now carries out.
        set(&mut root, full_in[0], true);
        assert!(lit(&root, full_out[1]), "the Full Adder carries on A alone");
        assert!(lit(&root, full_out[0]), "and its sum is still odd");
        // The definitions stay single and the same everywhere.
        assert_eq!(root.chips().len(), 2);
        let used = root
            .component(full)
            .unwrap()
            .chip()
            .unwrap()
            .template()
            .components()
            .iter()
            .find(|c| c.kind == ComponentKind::Chip)
            .unwrap()
            .chip()
            .unwrap()
            .template()
            .components()
            .len();
        assert_eq!(
            used, 6,
            "the Half Adder inside the Full Adder is the new one"
        );
        assert_eq!(
            root.chips()[0]
                .template()
                .components()
                .iter()
                .filter(|c| c.kind == ComponentKind::Or)
                .count(),
            1
        );
    }

    #[test]
    fn nested_flip_flops_keep_their_bits_when_an_inner_chip_is_edited() {
        let mut bit = one_bit_register();
        bit.define_chip("Bit").unwrap();
        let mut pair = bit.empty_with_chips();
        let d = pair.add(ComponentKind::Switch, Pos2::new(0.0, 0.0));
        let clk = pair.add(ComponentKind::Clock, Pos2::new(0.0, 100.0));
        let first = pair.add_chip(0, Pos2::new(100.0, 0.0)).unwrap();
        let second = pair.add_chip(0, Pos2::new(200.0, 0.0)).unwrap();
        let q = pair.add(ComponentKind::Lamp, Pos2::new(300.0, 0.0));
        pair.set_label(d, "D");
        pair.set_label(clk, "CLK");
        pair.set_label(q, "Q2");
        pair.connect(output(d), input(first, 0)).unwrap();
        pair.connect(output(clk), input(first, 1)).unwrap();
        pair.connect(output(clk), input(second, 1)).unwrap();
        pair.connect(pin_out(first, 0), input(second, 0)).unwrap();
        pair.connect(pin_out(second, 0), input(q, 0)).unwrap();
        pair.replace_with_chip("Pair").unwrap();

        let mut root = pair.empty_with_chips();
        let chip = root.add_chip(1, Pos2::ZERO).unwrap();
        let (switches, lamps) = surround(&mut root, chip, 2, 1);
        let (d, clk) = (switches[0], switches[1]);
        // The clock is a switch here, but its high level still counts as an edge.
        set(&mut root, d, true);
        set(&mut root, clk, true);
        set(&mut root, clk, false);
        set(&mut root, clk, true);
        assert!(
            lit(&root, lamps[0]),
            "two edges carried the bit through both"
        );
        let state = root.chip_state(chip);
        assert!(state.chips.iter().any(|(_, s)| s.high.iter().any(|&h| h)));

        // Move the lamp inside a Bit; the Pair keeps what it holds.
        let mut inside = root.chip_workbench(0).unwrap();
        let lamp = part(&inside, "Q");
        inside.move_to(lamp, Pos2::new(250.0, 50.0));
        assert_eq!(root.redefine_chip("Bit", &inside), Ok(true));
        assert!(lit(&root, lamps[0]));
        assert_eq!(root.chip_state(chip), state);
    }

    #[test]
    fn chip_uses_lists_the_canvas_and_the_chips_that_hold_it() {
        let (mut root, full, half) = adders();
        let uses = root.chip_uses("Half Adder");
        let labels = |u: &ChipUse| u.copies.iter().map(|c| c.label.clone()).collect::<Vec<_>>();
        assert_eq!(uses.len(), 2);
        assert_eq!(
            (uses[0].holder.clone(), labels(&uses[0])),
            (None, vec!["Half Adder".to_owned()])
        );
        assert_eq!(
            uses[0].copies[0].id, half,
            "the id is the part on the canvas"
        );
        assert_eq!(uses[1].holder.as_deref(), Some("Full Adder"));
        assert_eq!(labels(&uses[1]), ["Half Adder", "Half Adder 2"]);
        // The ids are those of the parts in the Full Adder's own circuit.
        let inside = root.chip_workbench(1).unwrap();
        for copy in &uses[1].copies {
            assert_eq!(inside.component(copy.id).unwrap().label, copy.label);
        }
        assert!(uses.iter().all(|u| u.holder_in_use));
        assert_eq!(root.component(half).unwrap().label, "Half Adder");
        // Take the Full Adder off the canvas: what is inside it is no longer in use.
        root.remove(full);
        let uses = root.chip_uses("Half Adder");
        assert_eq!(uses.len(), 2);
        assert!(!uses[1].holder_in_use, "{uses:?}");
        assert!(
            root.chip_uses("Full Adder").is_empty(),
            "nothing holds or places the Full Adder now"
        );
    }

    #[test]
    fn a_definition_in_use_cannot_be_removed_until_nothing_uses_it() {
        let (mut root, full, half) = adders();
        let revision = root.revision();
        // Used on the canvas and inside the Full Adder.
        let err = root.remove_chip_definition("Half Adder").unwrap_err();
        assert_eq!(err.len(), 2);
        assert_eq!(root.chips().len(), 2);
        assert_eq!(root.revision(), revision, "nothing changed");
        // Used only inside the Full Adder, which is used on the canvas.
        root.remove(half);
        let err = root.remove_chip_definition("Half Adder").unwrap_err();
        assert_eq!(err.len(), 1);
        assert_eq!(err[0].holder.as_deref(), Some("Full Adder"));
        // The Full Adder itself is used on the canvas.
        assert!(root.remove_chip_definition("Full Adder").is_err());
        // Remove the copy, then the Full Adder goes, and then the Half Adder.
        root.remove(full);
        assert!(
            root.remove_chip_definition("Half Adder").is_err(),
            "still inside the Full Adder"
        );
        assert_eq!(root.remove_chip_definition("Full Adder"), Ok(()));
        assert_eq!(root.chips().len(), 1);
        assert!(root.revision() > revision);
        assert_eq!(root.remove_chip_definition("Half Adder"), Ok(()));
        assert!(root.chips().is_empty());
        // Nothing left to remove is not a problem.
        assert_eq!(root.remove_chip_definition("Half Adder"), Ok(()));
    }
}
