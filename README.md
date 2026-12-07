Logic sim: build clocked digital circuits on a canvas and watch their signals.

## Running

```sh
cargo run --release                     # empty canvas
cargo run --release -- half-adder.json  # open a saved circuit
```

If the file you name doesn't exist yet, you get an empty canvas and Save writes it there.

## Using it

- **Place a part:** pick a Switch, Lamp or gate (AND, NAND, OR, NOR, XOR, XNOR, NOT) in the
  toolbar, then click the canvas. Hold Shift to place several; Esc goes back to Select.
  Right-clicking empty canvas also offers a list of parts to place there.
- **Wire:** drag from one pin to another, output to input or input to output. Dropping on
  an input that already has a wire replaces it. Unconnected inputs read as 0.
- **Flip a switch:** click it. Lamps and wires update immediately; green means 1.
- **Move:** drag a part (it snaps to the grid). Drag empty space to pan.
- **Delete:** click a part or wire and press Del (or the Delete button), or right-click it.
- **Undo:** Ctrl+Z undoes, Ctrl+Shift+Z or Ctrl+Y redoes (also in the Edit menu). Every
  edit can be undone, including flipping switches; flips made one after another undo
  together. New and Open start a fresh history.
- **Files:** the File menu has New (Ctrl+N), Open (Ctrl+O), Save (Ctrl+S), Save As
  (Ctrl+Shift+S) and Quit (Ctrl+Q). The window title shows the file name, with a `*` while
  there are unsaved changes. New, Open, Quit and closing the window ask before throwing
  changes away.

- **Rename a switch or lamp:** double-click its name, right-click it and pick Rename, or
  select it and press F2. Enter or clicking elsewhere keeps the new name; Esc cancels.
  Every switch and lamp needs its own name (capitals count), so a name already in use is
  refused and the box stays open until you choose another.

New switches are named A, B, C, … and lamps Y1, Y2, … in the order you place them.

The simulation settles the circuit after every change. Feedback loops that settle, such as
an SR latch built from two NOR gates, hold their state; a loop that never settles (a NOT
feeding itself) shows a warning in the status bar.

## File format

Circuits are saved as readable JSON: each part's kind, position, label and switch state,
each gate's output, and the wires between them. Saving the outputs means a latch reopens
holding the bit it had. See the comment at the top of [`src/file.rs`](src/file.rs).

## Tests

```sh
cargo test
```

`src/circuit.rs` and `src/file.rs` have the simulation and file format tests; `tests/ui.rs`
and `tests/files.rs` drive the app with simulated mouse and keyboard input.
