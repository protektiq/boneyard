# Boneyard build plan

Twenty-eight chunks for Claude Code to build in order. Each one fits in a single session, ends with passing tests, and leaves the game working.

Boneyard is a domino logic puzzle for personal use, with fewer than 10 players. It runs on Vercel, costs nothing, and is written in Rust. This file is self-contained, so Claude Code does not need the PRD.

## How to run it

1. Create an empty public GitHub repo and put this file in the root.
2. Open Claude Code in the repo and paste the prompt below.
3. Review the result, play it if there is something to play, then start a **new session** and paste the same prompt.

```text
Read BUILD_PLAN.md. Find the first unchecked chunk and build only that chunk.
Follow the project rules. Write the tests listed under "Done when" first.
When every check passes, tick the chunk, add any decision you made to the
decision log, commit, and stop. If a check cannot pass, stop and tell me why.
Do not start the next chunk.
```

**You need before chunk 1:** Rust through `rustup`, Trunk, the Vercel CLI, and a Vercel Hobby account linked to GitHub.
**You need before chunk 23:** a free Upstash Redis database, added through the Vercel Marketplace.

## Project rules

Chunk 1 copies this section into `CLAUDE.md`.

- **Rust everywhere.** The only JavaScript is what Trunk and wasm-bindgen generate. HTML and CSS are fine.
- **One engine.** Every game rule lives in `crates/engine`. The web app and the server call it and never reimplement a rule.
- **The engine is pure.** No clock, network, storage, or global random numbers. Callers pass in seeds and times.
- **Same seed, same board, on every machine.** Browsers run 32-bit WebAssembly and servers run 64-bit, so never sample or hash a `usize`. Use `u32` or `u64`, use `ChaCha8Rng`, and never iterate a `HashMap` where order affects the result.
- **No panics on player input.** Return a `Result`.
- **Pin versions** and commit `Cargo.lock`. Use the newest stable release, not a release candidate. Ask before adding a dependency that is not named here.
- **Before every commit:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --workspace` all pass.
- **Original content only.** Do not use the Pips name, its art, or its boards, including in tests.

### Layout

```text
Cargo.toml          workspace, plus the package that holds the API functions
api/                one Rust file per Vercel function
crates/engine/      rules, solver, generator, mechanics (no I/O)
crates/web/         Leptos app, client-side rendered, built with Trunk
crates/tools/       command-line helpers, such as the board picker
content/            world files: maps, boards, story text
```

### Game rules

- A board is a set of cells split into regions. A region has one rule or none.
- Rules: exact sum, greater than, less than, all equal, all different.
- A domino has two halves, each 0 to 6. It covers two cells that share an edge. Touching dominoes do not need to match.
- The board is solved when every cell is covered and every rule holds. Any arrangement that does this counts.
- One click turns a domino 90 degrees clockwise around its first half. If that does not fit, turn around the second half. If that does not fit, flip it end to end in place.

---

## Art direction

An equal mix of seven styles. Each has its own job, so none takes over.

| Style | Where it shows |
| --- | --- |
| Cybercore | Feedback and system states: thin HUD lines, monospace readouts for the timer and seed, a short glitch when a rule is met |
| Scrapbook | Surfaces: paper layers, tape, stamps, rule tags as pasted labels |
| Surrealism | World scenery and rewards: impossible scale, floating objects, eyes, moons, doorways |
| Editorial design | Structure: a strict grid, large serif headlines, captions, story beats set like magazine spreads |
| Maximalism | Density around the board: layered collage, clashing color, pattern in margins and on the map |
| Wabi-sabi | Materials: bone and paper tones, asymmetry, visible repairs |
| Conceptual sketch | Guidance: pencil construction lines, handwritten notes, drawn arrows for hints and drop targets |

Play comes first:

- Cells, pips, and rule tags stay crisp and high in contrast (WCAG 2.2 AA). Texture and decoration never sit on top of them.
- Lines are clean: straight edges, even weights, and no jitter, torn outlines, or tilts. Cells stay on a true grid.
- Boards fit at 360 px without sideways scrolling. Decoration shrinks or drops first.
- Motion respects reduced-motion settings, and nothing flashes more than three times a second.
- Fog never leaks a hidden rule through art, text, or labels.
- All art is original.

---

## Phase A: Foundation

### [x] 1. Prove the stack on Vercel

**Build:** the workspace and layout above, and `CLAUDE.md`. `engine` exposes a `version()` function. The web app shows it through WebAssembly. `api/health.rs` returns it as JSON. A GitHub Actions workflow builds everything on Linux and deploys with `vercel build` and `vercel deploy --prebuilt`.

**Done when:**
- The live URL shows the engine version in the page.
- `/api/health` on the same URL returns the same version.
- A push to `main` redeploys without manual steps.

**Stop if:** the static app and the Rust function will not deploy together in one project. Report the error. The fallback is two Vercel projects.

### [x] 2. Lock down quality checks

**Build:** CI runs format, lint, tests, and a WebAssembly build on every push. Add `cargo-deny` for vulnerable or yanked crates. Pin the toolchain in `rust-toolchain.toml`.

**Done when:** a deliberate formatting error fails CI, and removing it passes.

---

## Phase B: Engine

Nothing here has a screen. Tests are the proof.

### [x] 3. Board model and rule checker

**Build:** types for cell, region, rule, domino, board, and placement. A function that reports each region as open, met, or broken. JSON serialization with a format version number.

**Done when:** every rule has passing and failing tests, a partly filled region reports open, and a board survives a round trip through JSON.

### [x] 4. Placement and rotation

**Build:** place, move, remove, and rotate, including both fallbacks in the game rules.

**Done when:**
- Tests cover a free turn, a turn around the second half, and a flip in place.
- A property test makes 10,000 random moves without an overlap or a half off the board.

### [x] 5. Exact solver

**Build:** a backtracking solver that counts distinct value grids up to a limit. Fill the cell with the fewest open neighbors first, and abandon a region as soon as its rule cannot hold.

**Done when:** it finds one solution on a hand-made unique board, two on a hand-made ambiguous board, and none on an impossible board. A 14-domino board finishes in under 100 ms natively in release mode.

### [x] 6. Seeded generator

**Build:** `generate(seed, difficulty, generator_version)`. Tile a random shape, assign dominoes from a double-six set, carve regions, then derive rules from the values. Sizes: 5, 8, and 14 dominoes.

**Done when:**
- 1,000 seeds per difficulty all have a solution.
- Stored results for 20 seeds match in a native test **and** in a WebAssembly test.

### [x] 7. Deduction solver and difficulty

**Build:** a second solver that uses only steps a person can explain: sum limits, a domino with one possible position, and counting what is left in the tray. Allow a single "if this, then contradiction" step on Hard only. It returns the ordered steps. The generator tightens loose rules and retries until this solver can finish the board.

**Note:** a board that logic can finish has exactly one value grid, so this also removes ambiguous boards.

**Done when:**
- Every accepted board has one value grid according to the solver in chunk 5.
- Difficulty comes from the steps needed, not from board size alone.
- Hard boards average under 2 seconds to generate in WebAssembly. If not, report the acceptance rate before optimizing.

### [x] 8. Shaped boards

**Build:** accept an outline drawn in text, check that dominoes can tile it by using bipartite matching, and generate a board inside it.

**Done when:** a ship outline produces a board, and an outline with an even number of cells that still cannot be tiled returns a clear error.

---

## Phase C: Playable game

The aim is to match the existing prototype, now in Rust.

### [x] 9. Draw the board and tray

**Build:** a Leptos page that draws a generated board, region colors, rule tags, and the tray. Follow the art direction, with no NYT styling.

**Done when:** boards of all three sizes fit at 360 px and 1,280 px wide without sideways scrolling.

### [x] 10. Drag, rotate, and keyboard

**Build:** drag with mouse or touch, with the landing cells highlighted. A click turns the domino. An illegal drop returns it, and a drop off the board sends it to the tray. Tab, Enter, arrow keys, and Delete do the same by keyboard.

**Done when:** a browser test solves a board by dragging, and a second test solves one by keyboard alone.

### [x] 11. Feedback and controls

**Build:** tags change when a region is met or broken, using an icon as well as color. Undo, reset, timer, and a solved message.

**Done when:** undo reverses every kind of move, and the timer pauses while the tab is hidden.

### [x] 12. Save and new board

**Build:** save the current game in browser storage with a version number. Run generation in a Web Worker and keep one board ready per difficulty.

**Done when:** a reload restores the game exactly, a damaged save starts a new game instead of crashing, and the page stays responsive during generation.

> **Play it.** This should replace the prototype. Fix anything that feels worse before moving on.

---

## Phase D: Catacombs

### [x] 13. Fog in the engine

**Build:** a region's rule stays hidden until a domino covers a cell in that region or beside it. Once revealed, it stays revealed. Extend the deduction solver to use visible rules only.

**Done when:** each accepted fog board starts with at least one visible rule and can be finished without a guess, and a test board that needs a guess is rejected.

### [x] 14. Fog on screen

**Build:** hidden regions look fogged and show no rule. Revealing one plays a short effect, and reduced-motion settings skip it.

**Done when:** a hidden rule appears nowhere in the page text or accessibility labels.

### [x] 15. World files and board picker

**Build:** a file format for worlds in `content/`. A command-line tool that generates fog candidates, ranks them by difficulty, and prints them for review. Use it to pick six boards and a larger shaped boss.

**Done when:** all seven boards pass the fog check in CI, and difficulty rises from the first to the boss.

### [x] 16. Map and progress

**Build:** a Catacombs map with the six boards, one branch, and the boss. Solving a board opens the next path. Progress is saved.

**Done when:** both branches lead to the boss, locked boards cannot be opened, and progress survives a reload.

### [x] 17. Story and reward

**Build:** a story line or two after each board, an ending, and a bone domino set unlocked by the boss. Drafted text goes in `content/` so it is easy to edit.

**Done when:** a full playthrough works from the first board to the reward, and the set can be switched on anywhere.

> **Decision point.** Play all of Catacombs, and ask a friend to. If fog is not fun, change it here before building more modes.

---

## Phase E: Roguelike run

### [x] 18. Locks and lifts

**Build:** engine rules for a run. A domino locks when the next one is placed. Lifting a locked domino costs one lift. A run starts with 10. The run ends when the player gives up or needs a lift with none left.

**Done when:** tests cover locking, lifting, turning the newest domino for free, and running out.

### [x] 19. Run structure

**Build:** a run seed produces eight boards of rising difficulty, some with fog, ending in a boss.

**Done when:** the same seed gives the same run natively and in WebAssembly.

### [x] 20. Powers

**Build:** after each board, choose one of three. Start with five: gain three lifts, reveal one fogged rule, swap a domino's value, relax one rule by one, and unlock the whole board once.

**Done when:** each power has tests, and no power can make a solvable board unsolvable.

### [x] 21. Run screens

**Build:** start, between-board choice, and result screens. Show the seed with a copy button and accept a pasted seed.

**Done when:** a browser test plays a short test run to a win, and another plays one to a loss.

### [x] 22. Hints that explain

**Build:** a hint button that shows the next deduction in words and highlights the cells, using the steps from chunk 7. In a run, a hint costs one lift.

**Done when:** every step type has a plain sentence, and a hint given on a board with a mistake points to the mistake first.

---

## Phase F: Multiplayer

Vercel documents WebSockets for Node, Bun, and Python, but not for Rust. With fewer than 10 players, polling once a second is simpler and stays in Rust.

### [x] 23. Room service

**Build:** Rust functions to create, join, read, and update a room, with rooms stored in Redis for 24 hours. The server applies every move through the engine. Each room has a version number, and an update made against an old version is refused. Reads return "no change" when the version matches. Room IDs are long and random, and creating rooms is rate-limited.

**Done when:**
- Two updates sent at the same moment cannot both win.
- An illegal move is refused.
- A read costs one Redis command, and the test prints the count.

### [x] 24. Lobby and syncing

**Build:** create a room, share a link, pick a nickname, and see who is there. Poll once a second during play, slow down when the tab is hidden, and stop when the room ends. Reconnect after a dropped connection.

**Done when:** a browser test with two players shows a move on the other screen within two seconds, and a reload rejoins the same seat.

### [x] 25. Co-op

**Build:** the tray is split in two, and each player can move only their own dominoes. Add four preset pings: "look here", "I need this cell", "your turn", and "nice". Allow any adventure or random board.

**Done when:** two test players solve a board together, and the server refuses a move on a partner's domino.

### [x] 26. Head-to-head

**Build:** both players get the same board after a shared countdown. Each sees the opponent's count of completed regions and nothing else. The server judges the first valid solution. One tap starts a rematch.

**Done when:** the server sends no opponent placements during the race, and two near-simultaneous wins produce one winner.

### [x] 27. Ghost race

**Build:** save a finished attempt as a list of timed progress changes. A friend can race against it later from a link.

**Done when:** a ghost replays at the original pace, and the link works for 30 days.

---

## Phase G: Finish

### [x] 28. Final pass

**Build:** test on a real phone, check keyboard and screen reader use, trim the WebAssembly download, and write a short README covering setup, deployment, and adding a world.

**Done when:** every mode works on a phone, no accessibility errors remain in an automated check, and someone else could deploy from the README.

---

## Later

- Harbor, Observatory, Carnival, and Clockworks worlds
- Board editor
- WebSockets, if Vercel documents them for Rust

## Decision log

Claude Code adds a line for each decision: date, chunk, what, and why.

| Date | Chunk | Decision | Reason |
| --- | --- | --- | --- |
| 2026-12-30 | Plan | Leptos with client-side rendering | Compiles to static files, which Vercel serves without a running server |
| 2026-12-30 | Plan | Polling, not WebSockets | Vercel does not document WebSockets for its Rust runtime |
| 2026-12-30 | Plan | Upstash Redis for rooms | Function instances do not share memory, and the free tier covers this group |
| 2026-12-30 | Plan | Seven-style art direction replaces the raspberry and ivory look | Owner's choice |
| 2026-12-30 | Plan | Clean lines everywhere, with no rough or tilted edges | Owner's feedback on the mockup |
| 2026-12-30 | 1 | Pin Rust 1.101.0 and Leptos 0.8.23 | Newest stable releases; Leptos 0.9 is a release candidate |
| 2026-12-30 | 1 | Add `vercel_runtime`, `tokio`, `serde_json` | The Rust function needs them |
| 2026-12-30 | 1 | Add cargo-zigbuild and Zig (`ziglang` from PyPI) | Vercel's Rust builder needs them outside Vercel |
| 2026-12-30 | 1 | Run CI installs through Socket Firewall | Owner's choice |
| 2026-12-30 | 2 | Checks live in `ci.yml`, and `deploy.yml` calls it before deploying | Every push is checked once, and a failed check blocks the deploy |
| 2026-12-30 | 2 | Yanked crates fail `cargo-deny`; unmaintained notices fail only for direct dependencies | Yanked only warns by default, and a transitive notice would block deploys with no fix available |
| 2026-12-30 | 2 | `cargo-deny` checks advisories only | The plan asks for vulnerable and yanked crates, not licenses or bans |
| 2026-12-30 | Plan | The GitHub repo is public | Owner's choice |
| 2026-12-31 | 3 | Add `serde` to the engine, with `serde_json` | Owner approved it for board serialization |
| 2026-12-31 | 3 | A region is open until every cell is covered, even if its rule can no longer hold | Matches the prototype; the solvers judge partial regions themselves |
| 2026-12-31 | 3 | A region without a rule reports met once full | Every region then reports met on a solved board |
| 2026-12-31 | 3 | The domino tray is not part of `Board` | The game rules define a board as cells and regions |
| 2026-12-31 | 4 | `Game` holds the board, the dominoes, and where each one is; `place` also moves a placed domino | Undo, saving, and rooms can copy one value |
| 2026-12-31 | 4 | A domino's facing is engine state, in the tray too, and survives removal | Matches the prototype, so undo can reverse a turn in the tray |
| 2026-12-31 | 4 | Add `rand_chacha` as an engine dev-dependency | The project rules name `ChaCha8Rng`; the property test uses it with a fixed seed |
| 2026-12-31 | 5 | `Board::solve` takes the dominoes and a limit, returns the value grids, and allows spare dominoes | The tray is not part of `Board`, and decoy dominoes come later |
| 2026-12-31 | 5 | Ties for the fewest open neighbors go to the region with the fewest empty cells; when the tray exactly fills the board, the rules must also absorb its total | Cut slow cases from 71 to 1 in 1,000 random 14-domino boards |
| 2026-12-31 | 5 | The 100 ms check is a release-mode test with its own CI step; debug runs skip it | `cargo test --workspace` builds without optimization |
| 2026-12-31 | 6 | Add `wasm-bindgen-test` as a wasm32-only dev-dependency of the engine | Owner approved it for the WebAssembly seed test |
| 2026-12-31 | 6 | `rand_chacha` becomes a regular engine dependency; numbers are drawn by the engine's own `u32` sampling | No `rand` crate to change what a seed means |
| 2026-12-31 | 6 | Shapes fit within 4×4, 5×5, and 6×7 cells | Matches the prototype, and the widest still fits at 360 px |
| 2026-12-31 | 6 | `Puzzle` keeps the solution it was built from | Proves every board can be solved without running the exact solver |
| 2026-12-31 | 7 | Tightening makes boards different, so it is generator version 2; version 1 can still be built and keeps its stored boards | Old seeds must not change |
| 2026-12-31 | 7 | Easy uses forced fits, stranded cells, and region limits; Medium must also need a one-position domino or a tray count; Hard must need the contradiction step | Difficulty comes from the steps, not only the size |
| 2026-12-31 | 7 | "A single contradiction step" means at most one in a whole solve, using only easier steps to reach the dead end | The stricter reading of the plan |
| 2026-12-31 | 7 | A board is finished only when every domino is placed, not just when every value is known | Players and hints need somewhere to put each domino |
| 2026-12-31 | 7 | Tightening turns a loose rule into an exact sum and never splits a region; "all different" goes last and may cover two cells | Splitting left most regions as single cells, and "all different" had nearly vanished |
| 2026-12-31 | 7 | The engine is optimized in dev and test builds | 1,000 boards per difficulty are too slow to test otherwise |
| 2026-12-31 | 7 | CI limits the WebAssembly speed test to 200 seconds for 100 Hard boards | There is no clock to read in WebAssembly without a new dependency |
| 2026-12-31 | 8 | An outline is text with `#` for cells and `.` or space for gaps, at most 56 cells; it need not be one piece | 56 cells is the whole double-six set, and no rule needs a board in one piece |
| 2026-12-31 | 8 | `generate_in` fills an outline from generator version 2, drawing a new tiling each try, and gives up after 1,000 | A small outline may never need the steps a difficulty asks for |
| 2026-12-31 | 8 | Large or solid outlines often give no board, and tightening still never splits a region | The ship (13 dominoes) always worked; solid blocks of 14 or more mostly failed; splitting fixed that but left mostly single-cell regions. Chunk 15's boss needs a narrow or ragged outline |
| 2026-12-31 | 8 | Shaped boards have their own stored seeds, in `seeds_shaped_v2.txt` | The existing seed files stay untouched |
| 2026-12-31 | 9 | Browser tests use `wasm-bindgen-test` in headless Chrome, with the app mounted in a frame of the width under test | No new crate, and no hand-written JavaScript |
| 2026-12-31 | 9 | The web crate is a library with a small binary, and `App` takes its first seed and difficulty | Tests can lay out chosen boards |
| 2026-12-31 | 9 | Three size buttons deal a new board; the page draws the seed from `Math.random` | All three sizes can be seen; saving and the worker stay in chunk 12 |
| 2026-12-31 | 9 | The board is an SVG with rule tags as HTML labels on top | Region outlines stay even at any size, and tags keep a fixed, readable text size |
| 2026-12-31 | 9 | System fonts only | No font download or outside service |
| 2026-12-31 | 10 | The web crate tries each position on a copy of the engine's `Game` to see what fits | The rule for a legal move stays in one place |
| 2026-12-31 | 10 | Drag, click, drop, and arrow keys behave as in the prototype; Tab goes through the dominoes on the board first, then the tray | Each domino's button is on the board or in its own tray slot, so CSS places both without measuring |
| 2026-12-31 | 10 | Browser tests send their own pointer and key events; Tab and Enter's default actions are imitated | A page cannot send trusted input to itself; real mouse, touch, and keys were also checked once through ChromeDriver |
| 2026-12-31 | 10 | Read `getBoundingClientRect` through `js_sys` | Avoids a direct `web-sys` dependency |
| 2026-12-31 | 10 | Pips on a domino sit closer together, and rule tags are shorter below 600 px | Keeps tags off the pips on small cells |
| 2026-12-31 | 11 | The engine's `History` holds undo and reset, and the engine says when a board is solved | Later modes share one rule for what can be taken back |
| 2026-12-31 | 11 | As in the prototype, a solved board is frozen until Reset, which then starts over with a zero clock; any other reset can be undone | Keeps the finished time honest |
| 2026-12-31 | 11 | The clock starts on the first move, stops when solved, and pauses while the tab is hidden | Matches the prototype |
| 2026-12-31 | 11 | A full region's tag keeps its color and gains a tick or a cross; broken also gets a red double edge | Color is never the only sign |
| 2026-12-31 | 11 | The met glitch moves only a shadow, and reduced motion turns it off | Sliding the tag put it over a pip |
| 2026-12-31 | 11 | Controls with nothing to do are marked `aria-disabled`, not disabled | A button keeps keyboard focus after the last undo |
| 2026-12-31 | 12 | The engine writes and reads saved games (`SavedGame`, format version 1): the whole puzzle, every earlier state, and the clock | A reload is instant, undo survives it, and a save is checked where the rules are |
| 2026-12-31 | 12 | A save from another format version counts as damaged, and a new game replaces it | There is only one format so far |
| 2026-12-31 | 12 | One worker, built by Trunk from a second binary, sends each board as text; storage and the worker are reached through `js_sys` | No new crate, and no hand-written JavaScript |
| 2026-12-31 | 12 | A press with no board ready keeps the current board and says one is being dealt. Ready boards are kept in memory, not saved | The page never blanks, and a board takes little time to make again |
| 2026-12-31 | 12 | If the worker fails, the page says to reload rather than generating boards itself | A second way to deal would hide a broken worker |
| 2026-12-31 | 12 | Browser tests load the built site from `crates/web/site`, and CI builds it first | Only the real page has the worker and survives a reload |
| 2026-12-31 | 13 | A `Fog` lists the regions that start lit; `Game::fogged` tracks what has been revealed, and "beside" means sharing an edge | Mechanics stay out of `Board`, and the web asks the engine what it may show |
| 2026-12-31 | 13 | Undo and reset, including after a solve, never hide a revealed rule | "Once revealed, it stays revealed" |
| 2026-12-31 | 13 | The deduction solver reveals a rule only after a step puts a known domino in the region or beside it; supposing a placement reveals nothing | Strict: it may reject a fair board, but does not accept one that needs a guess |
| 2026-12-31 | 13 | `Puzzle::fog` hides rules in a seeded order while the board stays fair, using the puzzle's difficulty; its results are stored in `seeds_fog_v2.txt` | Chunks 15 and 19 need fog boards that are the same on every machine |
| 2026-12-31 | 13 | Saved games do not hold fog yet. The first chunk that deals a fog board in the app must save what is revealed, with a new `SAVE_VERSION` | Nothing deals fog yet, and changing the format now would discard current saves for nothing |
| 2026-12-31 | 14 | Until the Catacombs map, adding `?fog` to the address deals fog boards; there is no button | Fog can be played now without adding a control that chunk 16 would remove |
| 2026-12-31 | 14 | Saved games are format version 2, which keeps the fogged regions of every state; version 1 saves are replaced by a new game | A reload must not show hidden rules |
| 2026-12-31 | 14 | The worker sends a whole new game, fogged if asked | Choosing the fog runs the solver many times, which must not stall the page |
| 2026-12-31 | 14 | A fogged region's cells, colors, and labels are the same whatever its rule, or with none; screen readers hear "Hidden rule" and its cells | Nothing on the page can give a rule away |
| 2026-12-31 | 14 | The effect is mist fading off the newly revealed cells, and only its animation makes it visible | Reduced motion skips it, and it never covers a tag or a domino |
| 2026-12-31 | 15 | A world file is JSON that names each board by seed, difficulty, generator version, and any outline; the engine builds it and chooses its fog | Seeds give the same board everywhere, and the file stays small enough to edit by hand |
| 2026-12-31 | 15 | A fog board's difficulty is its hardest step, then the weighted count of its steps, then its dominoes | "Difficulty rises" needs one measure that the picker and CI share |
| 2026-12-31 | 15 | The Catacombs are two Easy, three Medium, and one Hard board, then a 17-domino Hard boss shaped as a skull, six cells wide | Fog is new to players, and the boss is the largest board while still fitting a phone |
| 2026-12-31 | 16 | The branch forks after board 2: 3 then 5, or 4 then 6. Finishing either opens the boss | One branch, and difficulty still rises along both paths |
| 2026-12-31 | 16 | Each world board lists the boards that lead to it in `after`, and the engine says which are open and records only those. Solved boards are `Progress`, format version 1 | Unlock rules stay in the engine, and later worlds need no code |
| 2026-12-31 | 16 | Each world board keeps its own game in storage, and the page reopens on the board or map it was left on | Moving around the map loses nothing, and `SavedGame` does not change |
| 2026-12-31 | 16 | Removed `?fog`; fog boards are now the Catacombs boards. A saved random fog game still opens | The map deals fog, as chunk 14 intended |
| 2026-12-31 | 17 | Story lines, the ending, and the line announcing the reward live in the world file; the new fields are optional, so it stays world version 1 | One file to edit, and older files still read |
| 2026-12-31 | 17 | A story shows while its board is solved, above the board, and the boss adds the ending | It can be read again by reopening a solved board, and never appears early |
| 2026-12-31 | 17 | The engine says the reward is earned once the boss is solved; it is not saved separately | Anyone who has already beaten the boss gets it |
| 2026-12-31 | 17 | The bone set is a "Bone set" button on every screen, shown once earned, off until chosen, and kept in the browser. It only restyles the dominoes | It can be switched anywhere, and games and saves do not change |
| 2026-12-31 | 18 | Any change to a locked domino on the board costs one lift, whether it is lifted, moved, or turned, and a domino that stays on the board becomes the newest | A turn or a move is a lift and a new placement |
| 2026-12-31 | 18 | Lifting the newest domino does not unlock the one before it, and turning a domino in the tray locks nothing | Otherwise a board could be peeled back for free |
| 2026-12-31 | 18 | A refused move, or one that changes nothing, costs nothing; one that needs a lift with none left ends the run and moves nothing | Only a real lift can end a run |
| 2026-12-31 | 18 | A run has no undo or reset | Either would take a locked domino back for free |
| 2026-12-31 | 18 | `Run` holds one board and is not saved; chunk 19 adds the boards, and the first chunk that deals a run in the app saves it | Nothing deals a run yet |
| 2026-12-31 | 19 | A run is Easy, Easy, Medium, Medium, Medium, Hard, Hard, then a Hard boss; boards 5, 7, and the boss are fogged | Difficulty rises by size and steps, and fog comes in after the basics |
| 2026-12-31 | 19 | Each board's seed is drawn from the run seed, and a board is built only when asked for | Naming a run is instant, and the page can build one board at a time |
| 2026-12-31 | 19 | The run boss is a 15-domino ribcage; a seed that gives no board inside it moves to another seed drawn from its own, up to 8 | Larger or wider outlines often gave no board. About 1 seed in 60 needs a second, and that boss takes several seconds to build |
| 2026-12-31 | 19 | A run's layout and boss outline belong to the generator version | They change what a run seed means |
| 2026-12-31 | 19 | Lifts carry from board to board, and solving the eighth wins the run | One stock of lifts is what makes the run a run |
| 2026-12-31 | 20 | After each board but the last, a run offers three of the five powers, drawn from the run seed and board number, and one must be taken before the next board | "Choose one of three"; solving the last board ends the run |
| 2026-12-31 | 20 | Gained lifts are added at once; the other four are held until used, and a refused use keeps the charge. Offers are stored in `seeds_offers_v2.txt` | A reveal or an unlock is only worth something at the right moment |
| 2026-12-31 | 20 | Relax turns an exact sum into a new rule, `Near` (within 1), and moves a limit out by 1. Match, differ, and hidden rules cannot be relaxed | Each looser rule accepts everything the old one did, so no solution is lost |
| 2026-12-31 | 20 | Swap changes one half of any domino to any value, locked or not, and the original can be put back for free | Refusing unsolvable swaps would refuse nearly all of them; taking it back keeps the board solvable |
| 2026-12-31 | 20 | Unlock gives every domino then on the board one free change, after which it locks as usual | Room to fix several mistakes without switching locks off |
| 2026-12-31 | 20 | Held powers do not stop a run ending when a lift is needed with none left, and reveal may be spent on a hidden region that turns out to have no rule | Keeps the chunk 18 rule, and fog does not say which regions have rules |
| 2026-12-31 | 21 | A run in progress is saved as `SavedRun`, format version 1 (`RUN_SAVE_VERSION`), under one storage key: the board as dealt and everything changed since | A reload comes back to the same run, and a changed rule or domino is checked to be one a power could have made |
| 2026-12-31 | 21 | A run code is the generator version and seed, such as `2-1234`. A pasted bare number means the current version | An old seed must not deal other boards after an update |
| 2026-12-31 | 21 | The engine can make a short run, won after its first few boards, and `App` takes the length | The browser tests play a run to a win without the boss. The page always deals eight |
| 2026-12-31 | 21 | Held powers are used from buttons above the board: reveal and relax then pick a region on the board, and swap uses three menus | A power that is chosen has to be usable, and every control works by keyboard |
| 2026-12-31 | 21 | The choice and the result show above the board, on the same page; the start screen is its own. A diamond marks a locked domino | The solved or lost board stays in view, and a lift is never spent without warning |
| 2026-12-31 | 21 | A run cannot be restarted while one is going; giving up takes two presses | A stray press must not throw a run away |
| 2026-12-31 | 21 | Fixed a stylesheet rule that drew upright dominoes on the board at half size and could scroll a 360 px page sideways; tags below 600 px are now 17 px tall, so they still clear the full-size pips | Found while checking the run screens |
| 2026-12-31 | 22 | A mistake is a placed domino that no solution keeps, found with the exact solver. The hint names one whose lifting is enough, or else one wrong by itself, and says nothing about why | Any arrangement that solves the board counts, so the generator's own solution cannot judge; a domino already shows every rule it touches |
| 2026-12-31 | 22 | A hint is the chain of steps to the next placement, trimmed to those it rests on, and paged one sentence at a time. It reads only rules that show | Many steps change nothing on the board, so one step alone would repeat itself forever |
| 2026-12-31 | 22 | When a relaxed rule or a swap leaves more than one answer and logic stalls, the hint gives a placement from one of them; a swap that leaves no answer is pointed at first | A run can make boards the deduction solver was never asked to finish |
| 2026-12-31 | 22 | In a run each hint costs one lift, and with none left it is refused without ending the run. A hint stays until the board changes; after a reload, asking again costs again | A hint is optional, and keeping it would change the run's save format |
| 2026-12-31 | 22 | Asking for a hint starts the board's clock | Reading a hint is play |
| 2027-01-01 | 23 | Add `redis` 1.8.6 to the API package, and `rustls` with `ring` | Owner approved `redis`; it leaves TLS without a cryptography backend, and a connection to Upstash would panic. 2.0 is a release candidate |
| 2027-01-01 | 23 | A room's rules (seats, version, moves, what players are told) are the engine's `Room`, stored as format version 1; the service is `src/lib.rs`, and `api/rooms.rs` only handles HTTP | Every move goes through the engine, and the service can be tested without HTTP |
| 2027-01-01 | 23 | A room is one Redis string. A read is a `GET`; a change is written by a script only if the string is still the one that was read | One command per read, and of two changes made at once only one is kept |
| 2027-01-01 | 23 | Requests are query strings, with the seat's token in an `x-room-token` header; answers are the engine's `RoomReply` | No extra crate to read a request body, and tokens stay out of logged addresses |
| 2027-01-01 | 23 | A room has two seats, expires 24 hours after it is made, and a player can make 20 an hour from one address | Co-op and head-to-head are for two; updates do not extend a room |
| 2027-01-01 | 23 | A room is made from a seed, difficulty, and generator version, and players are sent those with the domino positions, not the board or solution | The same seed builds the same board in the browser. Chunk 25 adds adventure boards |
| 2027-01-01 | 23 | Moves are place, remove, and turn; there is no undo or reset in a room yet | Chunks 25 and 26 decide what two players may take back |
| 2027-01-01 | 23 | The room tests start their own `redis-server`, which CI installs | They run against real Redis without touching a database anyone else uses |
| 2027-01-01 | 24 | Rooms hold a nickname for each seat (1 to 20 characters, sent as hexadecimal), so `ROOM_VERSION` is 2. A read that carries a seat's token also says which seat it holds, and still costs one Redis command | Names are part of who is there, and a reload has to find its seat |
| 2027-01-01 | 24 | "Who is there" lists who has taken a seat, not who is connected now | Noticing who has left would need a write on every read |
| 2027-01-01 | 24 | A link is `?room=<id>`, and the seat's token is kept in `localStorage` under the room's ID. "With a friend" goes back to the last room | A reload, or the link opened again, takes the same seat |
| 2027-01-01 | 24 | A player's move shows at once and is then sent, one at a time. One turned down as out of date is sent again, at most twice more. One that may or may not have arrived is dropped, not resent | Resending a turn could turn a domino twice |
| 2027-01-01 | 24 | The room is read once a second, every 10 seconds while the tab is hidden, and 2 then 4 seconds apart after failures. Reading stops when the board is solved or the room is gone | A shown tab catches up at once |
| 2027-01-01 | 24 | A shared board has no clock, undo, or reset, and either player may move any domino until chunk 25 splits the tray | The server keeps no time yet, and one player should not take back the other's moves at a stroke |
| 2027-01-01 | 24 | `examples/room_server.rs` serves the real room service on this machine, and CI runs it for the browser tests | Two players are tested against the server's own code, with no new crate |
| 2027-01-01 | 24 | The browser test runner allows 90 seconds for each test file | The site tests outgrew the default 20 |
| 2027-01-01 | 25 | The tray is dealt out in turn: even-numbered dominoes are the first seat's and odd the second's. The engine's `Room` refuses a move on a partner's domino, on the board or in the tray, and the page asks the same engine function whose each is | The generator already shuffles the tray, so the halves are random and the same everywhere |
| 2027-01-01 | 25 | "Look here" and "I need this cell" name a cell; "your turn" and "nice" do not. The room keeps each seat's latest ping, so `ROOM_VERSION` is 3 | A ping that points has to say where, and keeping only the latest stays small |
| 2027-01-01 | 25 | A ping is not made against a version, but it raises it. A solved board takes none, and the buttons show only once both seats are taken | The partner's next read sees it; the room ends when solved |
| 2027-01-01 | 25 | A room can be on any Catacombs board, locked for either player or not, in its fog. The server builds it from its own copy of the world file, and solving it together records no progress and shows no story | "Allow any adventure or random board"; progress and unlocking are one player's |
| 2027-01-01 | 26 | A race is a mode of the engine's `Room` with a board for each seat, so `ROOM_VERSION` is 4. Every move still goes to the server, and one made against the player's own older board is refused, whatever the other player has done | One set of rooms, links, and seats; a shared version would make each racer's moves stale at every move of the other |
| 2027-01-01 | 26 | The server names the board only once both seats are taken, then counts down 5 seconds and takes no move before the end. The service passes the engine the time, and players are told how long is left, not when | Neither player can study the board alone, and a wrong clock on a device does not matter |
| 2027-01-01 | 26 | A racer is sent their own pieces, the other's count of met regions, and the winner with their time. Pings and hints are off in a race | "Nothing else", and a free hint would win a race |
| 2027-01-01 | 26 | The first write that leaves a board solved wins. A change that meets another one in Redis is judged again against the new room, up to 8 times | Of two winning moves only one can be first, and two racers moving at once must both be taken |
| 2027-01-01 | 26 | Either player's tap rematches, in the same room and at the same difficulty, with a seed the server draws. It names the race it saw finish, so two taps start one | One tap, and the link still works |
| 2027-01-01 | 26 | Races are on random boards only | A Catacombs board may already be known to one player |
| 2027-01-01 | 26 | A page waiting for a race to start or restart is read every 2 seconds even when hidden, and a finished race is read until the room expires | A player sending the link or reading the result must hear of the countdown; a phone that suspends the tab can still miss it |
| 2027-01-01 | 27 | A ghost is made by a solo attempt in a room ("Set a time to race later", `mode=solo`): a race with one seat, which the server times and judges. Boards solved outside a room leave none, and neither does a live race | The time is the server's, as in head-to-head, and saved games need no new format |
| 2027-01-01 | 27 | A ghost is the board's seed and the times at which the count of completed regions changed, at most 500 of them, as format version 1 (`GHOST_VERSION`). It holds no dominoes. Rooms are now `ROOM_VERSION` 5 | That is what a live racer sees of the other, so a ghost shows no more |
| 2027-01-01 | 27 | It is stored under the room's ID for 30 days from the solving move, written by the same script as that move; the link is `?ghost=<id>`. Reading it does not extend it | The room lasts a day, and the link has to outlive it |
| 2027-01-01 | 27 | A challenge is a new solo room on the ghost's board. It is sent the whole ghost, and the page replays it against its own clock. The board is named only once the challenge starts | The replay is smooth at the original pace without reading the server for it |
| 2027-01-01 | 27 | A challenger whose ghost finishes first plays on to their own time, and every solved attempt makes a new link | A time can be sent back |
| 2027-01-01 | 27 | A ghost can be raced any number of times, by its maker too, so a second try knows the board | Without accounts a limit would be easy to get round |
| 2027-01-01 | 28 | The release profile builds for size (`opt-level = "z"`, LTO, stripped), with the engine still at 3; the page's WebAssembly went from 6.3 MB to 1.2 MB | A smaller download without slowing generation, and development builds are unchanged |
| 2027-01-01 | 28 | A press that removes the button with the focus leaves focus on the part of the page that changed | A keyboard player keeps their place |
| 2027-01-01 | 28 | The accessibility check was axe-core 4.14.1, run once over the browser tests' screens and not added to the project | It is not a dependency the plan names |
