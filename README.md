Logic sim: build clocked digital circuits on a canvas and watch their signals.

## Running

```sh
cargo run --release
```

## Using it

- **Place a part:** pick Switch, Lamp, AND, OR, XOR or NOT in the toolbar, then click the
  canvas. Hold Shift to place several; Esc goes back to Select. Right-clicking empty canvas
  also offers a list of parts to place there.
- **Wire:** drag from one pin to another, output to input or input to output. Dropping on
  an input that already has a wire replaces it. Unconnected inputs read as 0.
- **Flip a switch:** click it. Lamps and wires update immediately; green means 1.
- **Move:** drag a part (it snaps to the grid). Drag empty space to pan.
- **Delete:** click a part or wire and press Del (or the Delete button), or right-click it.
  Canvas → Clear everything empties the canvas.

Switches are named A, B, C, … and lamps Y1, Y2, … in the order you place them.

The simulation settles the circuit after every change. Feedback loops that settle, such as
an SR latch built from OR and NOT gates, hold their state; a loop that never settles (a NOT
feeding itself) shows a warning in the status bar.

## Tests

```sh
cargo test
```

`src/circuit.rs` has the simulation tests; `tests/ui.rs` drives the app with simulated mouse
and keyboard input.
