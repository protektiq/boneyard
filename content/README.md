World files: maps, boards, and story text.

## World files

One JSON file per world. `boards` are in the order they are played, and `boss` comes after them. Each board is built from what the file says, and is dealt in fog:

| Field | Meaning |
| --- | --- |
| `id` | Unique in the world. Progress is saved under it, so do not rename it. |
| `difficulty` | `easy`, `medium`, or `hard` |
| `seed` | Which board of that difficulty |
| `generator_version` | The generator that made the choice. Keep it with the seed. |
| `outline` | Optional, for a shaped board: one string per row, `#` for a cell and `.` for a gap |

## Picking boards

```sh
cargo run --release -p tools -- pick medium --seeds 200 --show 8
cargo run --release -p tools -- pick hard --outline skull.txt --seeds 6
cargo run --release -p tools -- review content/catacombs.json
```

`pick` ranks fog candidates by their hardest step, then their effort, then their size. In the printout each letter is a region, and `*` marks a rule that shows from the start. `cargo test -p engine --test world` checks that every board is fair in fog and that difficulty rises to the boss.
