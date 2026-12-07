//! Undo and redo, as whole-circuit snapshots. Circuits are small, so keeping
//! full copies is simpler and safer than recording every kind of edit.

use crate::circuit::Circuit;

const LIMIT: usize = 200;

struct Step {
    /// The circuit on the other side of this step.
    circuit: Circuit,
    flips_only: bool,
}

pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The circuit as of the last recorded step.
    committed: Circuit,
    /// Whether the newest step only flipped switches, so another flip joins it.
    last_was_flips: bool,
}

impl History {
    pub fn new(circuit: &Circuit) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            committed: circuit.clone(),
            last_was_flips: false,
        }
    }

    /// Forgets everything, e.g. after opening another file.
    pub fn reset(&mut self, circuit: &Circuit) {
        *self = Self::new(circuit);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes `circuit` as the state the last step ended in, without making a
    /// step of the difference, so redo still works.
    pub fn accept(&mut self, circuit: &Circuit) {
        self.committed = circuit.clone();
    }

    pub fn committed_revision(&self) -> u64 {
        self.committed.revision()
    }

    /// Turns whatever changed since the last call into one undo step. Call it
    /// when an edit is complete, not in the middle of dragging a part.
    /// Back-to-back switch flips (`flips_only`) share a step, so trying out a
    /// truth table doesn't bury the edit before it.
    pub fn record(&mut self, circuit: &Circuit, flips_only: bool) {
        if circuit.revision() == self.committed.revision() {
            return;
        }
        let before = std::mem::replace(&mut self.committed, circuit.clone());
        self.redo.clear();
        if !(flips_only && self.last_was_flips) {
            self.undo.push(Step {
                circuit: before,
                flips_only,
            });
            if self.undo.len() > LIMIT {
                self.undo.remove(0);
            }
        }
        self.last_was_flips = flips_only;
    }

    /// Steps `circuit` back, first recording any change not yet recorded.
    /// Returns false if there is nothing to undo.
    pub fn undo(&mut self, circuit: &mut Circuit) -> bool {
        self.record(circuit, false);
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let current = self.swap_in(circuit, step.circuit);
        self.redo.push(Step {
            circuit: current,
            flips_only: step.flips_only,
        });
        true
    }

    pub fn redo(&mut self, circuit: &mut Circuit) -> bool {
        self.record(circuit, false);
        let Some(step) = self.redo.pop() else {
            return false;
        };
        let current = self.swap_in(circuit, step.circuit);
        self.undo.push(Step {
            circuit: current,
            flips_only: step.flips_only,
        });
        true
    }

    fn swap_in(&mut self, circuit: &mut Circuit, mut restored: Circuit) -> Circuit {
        restored.continue_from(circuit);
        let current = std::mem::replace(circuit, restored);
        self.committed = circuit.clone();
        self.last_was_flips = false;
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::ComponentKind;
    use egui::Pos2;

    fn kinds(c: &Circuit) -> Vec<ComponentKind> {
        c.components().iter().map(|c| c.kind).collect()
    }

    #[test]
    fn undo_and_redo_step_through_edits() {
        let mut c = Circuit::new();
        let mut h = History::new(&c);
        assert!(!h.undo(&mut c));

        c.add(ComponentKind::Switch, Pos2::ZERO);
        h.record(&c, false);
        c.add(ComponentKind::Lamp, Pos2::ZERO);
        h.record(&c, false);

        assert!(h.undo(&mut c));
        assert_eq!(kinds(&c), [ComponentKind::Switch]);
        assert!(h.undo(&mut c));
        assert!(kinds(&c).is_empty());
        assert!(!h.undo(&mut c));
        assert!(h.redo(&mut c));
        assert!(h.redo(&mut c));
        assert_eq!(kinds(&c), [ComponentKind::Switch, ComponentKind::Lamp]);
        assert!(!h.redo(&mut c));
    }

    #[test]
    fn unrecorded_changes_are_undone_first() {
        let mut c = Circuit::new();
        let mut h = History::new(&c);
        c.add(ComponentKind::Switch, Pos2::ZERO);
        assert!(h.undo(&mut c));
        assert!(kinds(&c).is_empty());
        assert!(h.redo(&mut c));
        assert_eq!(kinds(&c), [ComponentKind::Switch]);
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut c = Circuit::new();
        let mut h = History::new(&c);
        c.add(ComponentKind::Switch, Pos2::ZERO);
        h.record(&c, false);
        h.undo(&mut c);
        c.add(ComponentKind::Lamp, Pos2::ZERO);
        h.record(&c, false);
        assert!(!h.can_redo());
    }

    #[test]
    fn consecutive_flips_share_one_step() {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        let b = c.add(ComponentKind::Switch, Pos2::ZERO);
        let mut h = History::new(&c);
        for s in [a, b, a] {
            c.toggle_switch(s);
            h.record(&c, true);
        }
        c.add(ComponentKind::Lamp, Pos2::ZERO);
        h.record(&c, false);
        c.toggle_switch(b);
        h.record(&c, true);

        h.undo(&mut c);
        assert!(c.component(b).unwrap().switch_on, "last flip undone alone");
        assert_eq!(c.components().len(), 3);
        h.undo(&mut c);
        assert_eq!(c.components().len(), 2, "then the lamp");
        assert!(c.component(b).unwrap().switch_on);
        h.undo(&mut c);
        let on = |c: &Circuit| c.components().iter().any(|x| x.switch_on);
        assert!(!on(&c), "then all three earlier flips at once");
        assert!(!h.can_undo());
    }

    #[test]
    fn a_flip_after_undo_starts_its_own_step() {
        let mut c = Circuit::new();
        let a = c.add(ComponentKind::Switch, Pos2::ZERO);
        let mut h = History::new(&c);
        c.toggle_switch(a);
        h.record(&c, true);
        c.add(ComponentKind::Lamp, Pos2::ZERO);
        h.record(&c, false);
        h.undo(&mut c);
        c.toggle_switch(a);
        h.record(&c, true);
        h.undo(&mut c);
        assert!(
            c.component(a).unwrap().switch_on,
            "only the new flip was undone"
        );
    }

    #[test]
    fn history_is_bounded() {
        let mut c = Circuit::new();
        let mut h = History::new(&c);
        for _ in 0..LIMIT + 10 {
            c.add(ComponentKind::Lamp, Pos2::ZERO);
            h.record(&c, false);
        }
        let mut undone = 0;
        while h.undo(&mut c) {
            undone += 1;
        }
        assert_eq!(undone, LIMIT);
        assert_eq!(c.components().len(), 10);
    }
}
