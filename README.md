# Boneyard

A domino logic puzzle for a handful of players: place every domino so that each
region's rule holds. It has random boards, a fogged adventure (the Catacombs),
runs of eight boards, and rooms for solving together or racing. Written in Rust,
with a Leptos page and Vercel functions.

## Setup

Developed on Linux (including WSL). You need Rust through `rustup`, which reads
`rust-toolchain.toml`, and these tools:

```sh
cargo install trunk --version 0.22.3 --locked
cargo install wasm-bindgen-cli --version 0.2.132 --locked   # must match Cargo.lock
```

Play locally, from the repository root:

```sh
trunk serve crates/web/index.html
```

For "With a friend", install `redis-server`, then run these in two terminals:

```sh
cargo run --example room_server     # rooms on :8787, starts its own Redis
trunk serve crates/web/index.html --proxy-backend=http://127.0.0.1:8787/api/rooms
```

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace              # needs redis-server
```

The browser tests need Chrome or Chromium with its WebDriver, the room server
above running, and a fresh build of the site:

```sh
trunk build --release --offline=true --dist crates/web/site --public-url /site/ crates/web/index.html
CHROMEDRIVER=/path/to/chromedriver cargo test -p web --target wasm32-unknown-unknown
```

`.github/workflows/ci.yml` lists everything CI runs.

## Deployment

Everything fits the free tiers of Vercel (Hobby) and Upstash Redis. The site is
built on your machine or in GitHub Actions and uploaded already built, because
Vercel's build servers have no Trunk. So do **not** connect the repository to
Vercel in its dashboard, and do not run a plain `vercel`.

### Once

1. Fork or clone the repository to your own GitHub account.
2. Install the tools:

   ```sh
   npm install --global vercel@69.12.0
   cargo install cargo-zigbuild --version 0.25.1 --locked
   pipx install ziglang==0.17.1
   ```

3. Run `vercel login`, then `vercel link` and create a new project. Answer no if
   it offers to connect the Git repository.
4. In the Vercel dashboard, open the project's Storage tab, add an Upstash Redis
   database from the Marketplace, and connect it to the project. It sets
   `KV_URL` or `REDIS_URL`, which the room function reads. Without it, everything
   works except "With a friend", which answers 503.

### By hand

```sh
vercel pull --yes --environment=production
CARGO_ZIGBUILD_ZIG_PATH="$(command -v python-zig)" vercel build --prod
vercel deploy --prebuilt --prod
```

### On every push to `main`

`.github/workflows/deploy.yml` runs the checks, then deploys. Add three
repository secrets under Settings → Secrets and variables → Actions:

| Secret | Where to find it |
| --- | --- |
| `VERCEL_TOKEN` | Vercel → Account Settings → Tokens |
| `VERCEL_ORG_ID` | `orgId` in `.vercel/project.json`, made by `vercel link` |
| `VERCEL_PROJECT_ID` | `projectId` in the same file |

Check a deployment by opening its address and `/api/health`, which returns the
engine version shown at the foot of the page.

## Worlds

A world is a JSON file of boards, paths, and story text.
[`content/README.md`](content/README.md) describes the format and the tool that
picks boards.

**Changing the Catacombs** needs only `content/catacombs.json`. Then run
`cargo test -p engine --test world` and deploy. Keep board IDs, because progress
is saved under them.

**Adding a second world** needs code as well, because the page and the server
each load the Catacombs by name:

1. Write `content/<world>.json`. Board IDs must differ from every other world's,
   since each board's game is saved under its ID.
2. `crates/web/src/deal.rs`: load it beside `catacombs()`, and make world boards
   findable by ID in either.
3. `crates/web/src/app.rs`: give it a button and a map, and choose which world a
   board belongs to.
4. `crates/web/src/store.rs`: give its progress its own key.
5. `crates/web/src/lobby.rs` and `src/lib.rs`: offer its boards to rooms, and
   build them on the server.
6. `crates/engine/tests/world.rs`: check its boards as the Catacombs are
   checked.

The bone domino set is the Catacombs' reward, so decide what a new world's
`reward` line should unlock.
