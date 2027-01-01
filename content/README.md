World files: maps, boards, and story text.

## World files

One JSON file per world. `boards` are in the order they are played, and `boss` comes after them. `ending` is a list of paragraphs told once the boss is solved, and `reward` is the line that announces the bone set; both may be left out. Each board is built from what the file says, and is dealt in fog:

| Field | Meaning |
| --- | --- |
| `id` | Unique in the world. Progress is saved under it, so do not rename it. |
| `difficulty` | `easy`, `medium`, or `hard` |
| `seed` | Which board of that difficulty |
| `generator_version` | The generator that made the choice. Keep it with the seed. |
| `outline` | Optional, for a shaped board: one string per row, `#` for a cell and `.` for a gap |
| `story` | Optional. A line or two told once the board is solved |
| `after` | Optional. The boards that lead here, each listed earlier in the file. Solving any one of them opens this board; without `after` it is open from the start |

The map draws one row for each step from the start, so boards that follow the same board sit side by side.

## Picking boards

```sh
cargo run --release -p tools -- pick medium --seeds 200 --show 8
cargo run --release -p tools -- pick hard --outline skull.txt --seeds 6
cargo run --release -p tools -- review content/catacombs.json
```

`pick` ranks fog candidates by their hardest step, then their effort, then their size. In the printout each letter is a region, and `*` marks a rule that shows from the start. `cargo test -p engine --test world` checks that every board is fair in fog and that difficulty rises to the boss.
