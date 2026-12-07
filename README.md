Logic sim: build clocked digital circuits on a canvas and watch their signals.

## Running

```sh
cargo run --release                     # empty canvas
cargo run --release -- half-adder.json  # open a saved circuit
```

If the file you name doesn't exist yet, you get an empty canvas and Save writes it there.

## Using it

- **Place a part:** pick a Switch, Clock, Constant 1 or 0, Lamp, gate (AND, NAND, OR, NOR, XOR, XNOR, NOT), D flip-flop or JK flip-flop
  in the toolbar, then click the canvas. Hold Shift to place several; Esc goes back to Select.
  Right-clicking empty canvas also offers a list of parts to place there.
- **Wire:** drag from one pin to another, output to input or input to output. Dropping on
  an input that already has a wire replaces it. Unconnected inputs read as 0.
- **More inputs:** AND, NAND, OR, NOR, XOR and XNOR gates have two inputs when placed. Right-click
  a gate and choose 3 inputs or 4 inputs (or 2 inputs to go back) from the menu; the gate
  grows taller to fit the extra pins. Going back to fewer inputs deletes the wires into the
  pins that disappear. Changing the count is an edit that can be undone. An XOR (or XNOR)
  with more than two inputs is high (low) when an odd number of inputs are high.
- **Wire paths:** a wire is a smooth curve when nothing is in its way. If it would pass
  through a part, including the one it leaves (Q' back to its own D), it is drawn around the
  parts instead, along horizontal and vertical runs with rounded corners.
  Wires also keep clear of the pins they don't connect to, so a wire running past a part
  never looks attached to it.
- **Flip a switch:** click it. Lamps and wires update immediately; green means 1.
- **Constants:** Constant 1 and Constant 0 parts give a fixed level to wire from, for inputs a
  lab sheet ties high or low. Unlike a switch they can't be clicked, and they have no name.
- **Clock:** click a clock to step it one edge (low to high, or high to low). Click the
  small play button on it to leave it running; click again to stop. Right-click offers
  Run/Stop and Step too. The Clock speed slider in the toolbar (0.25 to 10 Hz) sets the
  pace of all running clocks. Stepping is an edit like flipping a switch (it marks the
  file changed and can be undone); a running clock is not, and files open with every
  clock stopped.
- **D flip-flop:** inputs are D (top), the clock (middle, marked with a triangle) and
  reset (bottom, R); outputs are Q (top) and Q' (bottom, always the opposite of Q). Q takes
  the value of D on each rising edge of the clock and holds it otherwise. Reset is
  asynchronous and active-high: while it is 1, Q is 0 straight away with no clock edge,
  and clock edges are ignored. Letting go of reset is not an edge. An unconnected reset
  reads as 0.
  Flip-flops that see an edge together all sample before any of them changes, so shift
  registers work whatever order the parts were placed in. Wiring or deleting parts never
  counts as an edge, only a clock or switch changing level does. For a ripple counter, wire
  each stage's Q' to its own D and to the next stage's clock, and all the resets to one
  switch.
- **JK flip-flop:** inputs are J (top), the clock, K and reset (bottom); outputs are Q and
  Q' like the D flip-flop's, and it behaves the same way for edges and reset. On a rising
  clock edge, J=K=0 holds Q, J=1 alone sets it, K=1 alone clears it, and J=K=1 toggles it.
  All flip-flops that see an edge sample together, so a synchronous counter (every clock
  input on one clock, J and K of each stage fed from the stages before it) counts correctly.
- **Timing diagram:** the panel under the canvas draws the signals you pick, one row each,
  with time running left to right. Pick them from the Signals menu, or right-click a part
  and choose Show in timing diagram (flip-flops offer Q and Q' separately; lamps show
  whether they are lit). One column is one step: an edge of a running clock, a click that
  steps a clock, a click that flips a switch, or an edit that changes the wiring, so two clock
  edges make a full period. The
  newest column is on the right and the diagram moves along as steps arrive. A signal
  picked later starts at the step it was picked; the × beside a row removes it, and Clear
  starts the diagram over from the circuit as it is now. Rewiring (adding, replacing or removing a wire, deleting a part, undoing any of those) adds a
  column of its own even if no clock stepped, so you can compare the moment before the edit
  with the moment after. Those columns are marked with a purple diamond in the step
  numbers; hover it to read what the edit did ("Cut the wire from A into XOR 1 input 1"), and
  the why panel says it too for that step. Moving parts or undoing a switch flip only corrects the newest column. The diagram isn't saved and empties when you open another circuit or
  start a new one.
  To look back, drag the diagram sideways or scroll over it; the view then stays put while
  new steps arrive, and Latest (or scrolling back to the end) follows the newest step again.
  Export PNG… (in the panel) writes the whole diagram, from the first recorded step to the
  newest, as a picture for a report: dark lines on white, with each signal's name and the
  step numbers (every step when they fit, otherwise every 2nd, 5th, 10th, …, with a
  grid line at every step). It doesn't depend on how you have zoomed or scrolled. Placed
  markers are drawn too, with their steps and the distance between them. Wiring edits are
  drawn as a dashed line down the step they made, tagged E1, E2, … with a diamond; a key
  under the rows lists each tag with its step and what changed ("E1  Step 3: Cut the wire
  from A into XOR 1 input 1"), and the picture grows wider if the key needs the room. The
  Export A-B PNG… (enabled once both markers are placed) saves only the steps from marker
  A to marker B, both included, with their own step numbers (an interval from step 11 to 18 is
  numbered 11 to 18, not 0 to 7); its key lists just the wiring edits that made those steps,
  and the file name is suggested as `counter-timing-steps-11-18.png`. The
  suggested file
  name comes from the circuit's file, such as `counter-timing.png`.
  **Why a step has its level:** right-click a step on a row (a left click only places a
  marker, and a right-click leaves your A and B markers where they are). A panel above the
  diagram says why that signal was high or low then: the gate that drives it (a lamp goes on
  to the gate wired to it), what each input read and where it comes from. Click one of the
  inputs to follow it back to the signal wired to it, at the same step, and so on back
  through the gates; the "Followed back" line above the explanation lets you step back to
  any signal on the way. Each input says whether a wire carries it ("wire from A carries 0")
  or nothing is wired to the pin ("nothing wired here, so it reads 0"); an empty pin is shown
  in orange and gets an orange ring on the canvas while it is in the panel (and only while it
  still has no wire). For a flip-flop it shows the inputs it sampled at the clock edge
  that set its bit, and the step of that edge. The diagram keeps the circuit as it was at
  every step, so this stays right after the circuit runs on or you rewire it; × closes the panel.
  Ctrl+scroll, a pinch, or the − and + buttons zoom around the pointer, and Fit zooms so every
  step is across the panel.
  Add bus makes a row that shows several signals as one number, like the count on a lab
  sheet: tick the signals from the top bit down (for a counter Y3, then Y2, then Y1; the menu
  stays open and shows each one's bit number), then press Add row. The row is drawn as a
  band that changes where any of its bits changes, with the value in decimal (0 to 7 for
  three bits) written in it. It is a row like any other: the × removes it, markers and the
  line above the diagram read it as a number, and Export PNG draws it too. The small
  dec/bin/hex button on a bus row steps through decimal, binary and hexadecimal. Binary
  writes every bit and hex every four bits, leading zeros included (`001`, not `1`; `0003`,
  not `3`, for 3 on sixteen bits; hex digits are capitals), so a bit that is wired backwards
  stands out and wide values keep a fixed width. The
  choice shows in the diagram, the marker line and the exported picture (which shrinks the
  digits and widens the columns a little when long runs need the room), and Clear keeps it. A bus takes
  2 to 16 signals, and disappears if one of its parts is deleted.
  To read exact steps, click a column to drop marker A: it highlights that step, shows its
  number, and prints each signal's level there (in the diagram and in a line above it, so it
  still reads when the marker is scrolled out of view). A second click drops marker B and the
  line above says how many steps apart the two are. Click a marker's column again to take it
  off, click with both placed to start over with a new A, or use Clear markers. Markers stay
  on their steps while you pan and zoom. Drag the panel's top edge to make it taller; with more rows than
  fit, use its scroll bar.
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

- **Chips:** wire a circuit once, name its switches (or clocks) and lamps, then choose
  Chip → Make chip from this circuit… and give it a name. The circuit becomes one chip
  whose inputs are its switches and clocks and whose outputs are its lamps, in order from the
  top of the canvas down, each pin showing the name you gave it (A, B, S, C for a half
  adder). The canvas now holds one copy of the chip, and the chip has its own button in the
  toolbar (and in the right-click menu on empty canvas), so click it and then the canvas to
  drop more. Wire chips like any other part: an output of one into an input of another, or
  into a lamp, and flip switches to watch the outputs change. Each copy keeps its own flip-flop
  bits, and copies that see a clock edge together all sample before any of them changes.
  Rename a copy like a switch (double-click its name). Right-click a chip to show one of its
  outputs in the timing diagram; the row stays on that output when the chip's pins are
  reordered, and if the pin is deleted the row is marked "removed from its chip", keeps its
  past, and records nothing from then on. Making a chip is one undo step that also takes the chip back.
  **Edit inside:** double-click a chip (or right-click it and choose Edit inside) to see the
  circuit it was made from. Rewire it, rename its switches and lamps, or move them: every copy
  of the chip changes at once, and wires outside stay on the pins they were on, even if a pin
  changes places. A wire is dropped only if the switch, clock or lamp behind its pin is
  deleted. Flip-flops keep their bits. Back to circuit (above the canvas) returns, and is
  refused until the circuit inside again has at least one switch or clock and one lamp.
  Saving while inside saves the edit.

  **Chips inside chips:** make a chip from a canvas that has chips on it, such as a Full Adder
  from two Half Adders and an OR, and the chips become part of it. Open the Full Adder, then
  double-click a Half Adder in it to go one level further down; the bar above the canvas
  shows where you are (Circuit > Full Adder > Half Adder) and Back goes up one level. Each
  level you leave is waiting as it was: the same part selected, the same view, the same undo
  history. A change to the Half Adder reaches every Half Adder everywhere: on the canvas, in
  the Full Adder and in any other chip that holds one. Undo and Redo work on the level you are
  in; once you are back on the circuit in the file, the whole visit is one undo step.
  A chip can't go inside itself, nor inside a chip that holds it, so such chips are left out
  of the toolbar while you are inside them. Chips can't be made or removed while a chip is open.

  **Removing a chip:** the Chip menu lists every chip in the project. Choosing one shows its
  pins and where it is used: on the canvas, and inside which other chips, with the name of
  each copy. Click a copy to go there with it selected: on the canvas, or inside the chip that
  holds it, opened even if that chip isn't placed anywhere (Back returns). If nothing uses it, Remove chip takes it out of the project (and the toolbar);
  Undo brings it back. If something does, the button stays disabled and nothing disappears:
  delete those copies first. A chip held only by another chip that isn't used anywhere is
  marked as such, since removing that one first frees it.

New switches are named A, B, C, … clocks CLK, CLK2, … and lamps Y1, Y2, … in the order you place them.

The simulation settles the circuit after every change. Feedback loops that settle, such as
an SR latch built from two NOR gates, hold their state; a loop that never settles (a NOT
feeding itself) shows a warning in the status bar.

## File format

Circuits are saved as readable JSON: each part's kind, position, label and switch state,
each gate's output, and the wires between them. A chip's definition is written once, in a
`chips` list, however many copies are placed, so the project is still one file (such files
are format version 2; files without chips stay version 1). A chip that holds other chips is
listed after them, and what the chips inside it hold is saved too. Saving the outputs means a latch reopens
holding the bit it had. See the comment at the top of [`src/file.rs`](src/file.rs).

## Tests

```sh
cargo test
```

`src/circuit.rs`, `src/file.rs` and `src/timing.rs` have the simulation and file format tests; `tests/ui.rs`,
`tests/files.rs` and `tests/timing.rs` drive the app with simulated mouse and keyboard input.
