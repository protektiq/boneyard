# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Current state

Boneyard is a domino logic puzzle for personal use (fewer than 10 players), written in Rust, hosted on Vercel at no cost. The live site is https://boneyard-orcin.vercel.app. The build plan's ticked chunks show how far the code has got.

`docs/Boneyard PRD.md` explains the why: requirements, targets and milestones. `docs/BUILD_PLAN.md` decides what to build and in what order, and is meant to be self-contained; report conflicts between them.

Two pieces of working code in `docs/` are references for the Rust version:

- `docs/Boneyard dominoes.html` is the JavaScript prototype (also published at https://claude.ai/artifact/9BANANJGp5mML1365tBhgq). The playable-game chunks aim to match its drag, rotate, keyboard and layout behavior. Do not port its generator, which is unseeded and allows ambiguous boards.
- `docs/pips_solver.py` is a reference for the exact solver (chunk 5): it fills the most constrained cell first and drops regions that can no longer meet their rule.

## Working from the build plan

The plan has 28 ordered chunks, one per session, each ending with passing tests and a working game.

- Build only the first unchecked chunk. Write the tests listed under its "Done when" first.
- When every check passes, tick the chunk, add any decision to the decision log at the bottom of the plan, commit, and stop.
- If a check cannot pass, or a chunk's "Stop if" condition occurs, stop and report it.
- Chunk 1 asks for `CLAUDE.md` to be created with the project rules. They are already below, so extend this file.

## Commands

Required before every commit:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
```

Single test: `cargo test -p <package> <test_name>`.

CI (`.github/workflows/ci.yml`) runs those three on every push, plus:

```sh
cargo build --locked --release --target wasm32-unknown-unknown -p web
cargo deny check advisories                                    # settings in deny.toml
cargo test --locked --release -p engine --test solver          # includes the solver's time limit
cargo test --locked -p engine --target wasm32-unknown-unknown --test seeds   # same seed, same board
timeout 200 cargo test --locked --release -p engine --target wasm32-unknown-unknown --test speed   # Hard boards under 2 s each
trunk build --release --offline=true --dist crates/web/site --public-url /site/ crates/web/index.html   # the site the browser tests load
cargo build --locked --example room_server             # CI then runs it in the background for the browser tests
CHROMEDRIVER="$CHROMEWEBDRIVER/chromedriver" cargo test --locked -p web --target wasm32-unknown-unknown   # browser tests
```

`cargo test --workspace` includes the room service tests (`tests/rooms.rs`), each of which starts its own `redis-server`, so that must be installed. The live function reads `REDIS_URL` or `KV_URL`, which Vercel's Upstash integration sets; without one it answers 503.

The Python reference solver runs today: `python3 docs/pips_solver.py` (`--show` also prints one solution per board).

Build and run from the repository root:

```sh
trunk serve crates/web/index.html                              # local web app
cargo run --example room_server                                # local rooms on :8787, for browser tests and:
trunk serve crates/web/index.html --proxy-backend=http://127.0.0.1:8787/api/rooms
trunk build --release --offline=true crates/web/index.html     # output in dist/
CARGO_ZIGBUILD_ZIG_PATH="$(command -v python-zig)" vercel build --prod
vercel deploy --prebuilt --prod                                # manual deploy
```

Tools needed beyond the pinned toolchain (versions are in `.github/workflows/`): Trunk, wasm-bindgen-cli (must match `wasm-bindgen` in `Cargo.lock`), cargo-zigbuild, the `ziglang` package from PyPI, cargo-deny, and the Vercel CLI.

Pushing to `main` deploys through GitHub Actions once the CI checks pass. Do not run plain `vercel` or `vercel git connect`: Vercel's build servers have no Trunk. The WebAssembly seed test runs under Node through `wasm-bindgen-test-runner` (set in `.cargo/config.toml`), which comes with wasm-bindgen-cli. Browser tests are in `crates/web/tests`. The shared-room ones (`tests/friends.rs`) need `room_server` running, and all of them need a WebDriver: on the WSL machine used so far, `CHROMEDRIVER=/snap/bin/chromium.chromedriver cargo test -p web --target wasm32-unknown-unknown`. `cargo test --workspace` compiles them to nothing, so run them after any web change. They mount the app in a frame of a set width with the stylesheet (`web::STYLE`) inlined. `web-sys` is not a direct dependency; the web crate reaches it through `leptos::web_sys`, and reads what that leaves out (storage, workers) by name through `js_sys`. `tests/site.rs` loads a built copy of the site from `crates/web/site`, so run the `trunk build` line above again after any change, or it tests the old build.

Boards, a run's included, are generated by a Web Worker (`src/bin/worker.rs`, linked in `index.html`). The app keeps games in `localStorage` in the engine's `SavedGame` format, one for the random board and one for each world board; a change to that format needs a new `SAVE_VERSION`. Solved world boards are kept as the engine's `Progress`, which has its own version. A run in progress is the engine's `SavedRun`, with its own `RUN_SAVE_VERSION`. A shared room is the engine's `Room`, with `ROOM_VERSION`; what the room function does is in `src/lib.rs`, which also builds a room's world board from its own copy of `content/catacombs.json`. Co-op splits the tray by `engine::owner`; the page's part of it, pings included, is `table/coop.rs`. Head-to-head is the same `Room` with a board for each seat (`Room::race`): the service passes it the time, and `Room::view` decides what each player may see, so never send a racer anything else. A link to one is `?room=<id>`, and the token that holds a seat is kept in `localStorage`. A ghost is a solo race (`Room::solo`): solving it makes an engine `Ghost` (`GHOST_VERSION`), which the service keeps for 30 days under the room's ID, linked as `?ghost=<id>`. A challenge is another solo room that carries the ghost, and the page replays it. `focus.rs` keeps keyboard focus on the page when a pressed button goes. The release profile in `Cargo.toml` builds for size, except the engine. In the web app `sync.rs` keeps a player's board in step with the room (no browser code, tested natively), `lobby.rs` is the screen, and `net.rs` does the requests.

Worlds are JSON files in `content/` (format in `content/README.md`). `cargo run --release -p tools -- pick <easy|medium|hard>` ranks fog boards, and `-- review content/catacombs.json` prints a world's boards.

The stored boards are in `crates/engine/tests/data/seeds_v*.txt`, one file per generator version, with boards made inside an outline in `seeds_shaped_v*.txt`, fog choices in `seeds_fog_v*.txt`, whole runs in `seeds_run_v*.txt` (a change to a run's boards, layout or boss outline counts too), and the powers a run offers in `seeds_offers_v*.txt`. A change that alters any of them needs a new `GENERATOR_VERSION`, not an edit to those files. From version 2 the generator accepts boards by what the deduction solver (`deduce.rs`) can do, so changing its steps or their order counts too.

## Project rules

- **Rust everywhere.** The only JavaScript is what Trunk and wasm-bindgen generate. HTML and CSS are fine.
- **One engine.** Every game rule lives in `crates/engine`. The web app and the server call it and never reimplement a rule.
- **The engine is pure.** No clock, network, storage, or global random numbers. Callers pass in seeds and times.
- **Same seed, same board, on every machine.** Browsers run 32-bit WebAssembly and servers run 64-bit, so never sample or hash a `usize`. Use `u32` or `u64`, use `ChaCha8Rng`, and never iterate a `HashMap` where order affects the result.
- **No panics on player input.** Return a `Result`.
- **Pin versions** and commit `Cargo.lock`. Use the newest stable release, not a release candidate. Ask before adding a dependency that is not named in the build plan.
- **Original content only.** Do not use the Pips name, its art, or its boards, including in tests. Do not copy the boards in `docs/pips_solver.py` into Rust tests unless their origin is confirmed.

## Architecture

```text
Cargo.toml          workspace, plus the package that holds the API functions
api/                one Rust file per Vercel function
src/                what the room function does, apart from HTTP
tests/              room service tests
examples/           the room service on this machine, not deployed
crates/engine/      rules, solver, generator, mechanics (no I/O)
crates/web/         Leptos app, client-side rendered, built with Trunk
crates/tools/       command-line helpers, such as the board picker
content/            world files: maps, boards, story text
```

One engine crate is compiled to WebAssembly for the browser and natively for the server. Four modes sit on it: adventure, roguelike run, co-op, and head-to-head. Adventure and runs need only browser storage and world files. Multiplayer alone uses the server: room functions with Upstash Redis order moves, keep time, and judge the winner, applying every move through the engine. Clients poll once a second rather than use WebSockets, because Vercel does not document WebSockets for Rust.

The engine has two solvers with different jobs. The exact solver backtracks and counts value grids. The deduction solver uses only steps a person can explain; it decides which generated boards are accepted, sets their difficulty, and supplies the in-game hints.

Store the generator version with every seed, or old seeds will produce different boards after an update. Mechanics (fog, linked regions, decoys) plug into the engine without mode-specific code.

## Game rules

- A board is a set of cells split into regions. A region has one rule or none.
- Rules: exact sum, greater than, less than, all equal, all different. A run's relax power also makes "within 1 of a sum"; no board is generated with it.
- A domino has two halves, each 0 to 6. It covers two cells that share an edge. Touching dominoes do not need to match.
- The board is solved when every cell is covered and every rule holds. Any arrangement that does this counts.
- One click turns a domino 90 degrees clockwise around its first half. If that does not fit, turn around the second half. If that does not fit, flip it end to end in place.

## Art direction

An equal mix of cybercore, scrapbook, surrealism, editorial design, maximalism, wabi-sabi, and conceptual sketch. It replaces the prototype's look. Read the "Art direction" section of `docs/BUILD_PLAN.md` before any visual work; playability and accessibility come before decoration.

## Mode order

Modes are built in order, each gated on playing the previous one: Catacombs adventure (fog is fun), roguelike (you start a third run unprompted), co-op (two people finish on separate networks), head-to-head (no disputed races).
