"""Clean-room model and solver for domino region puzzles (Pips-style).

Usage:
  python3 pips_solver.py          # solution counts only, no spoilers
  python3 pips_solver.py --show   # also print one solution per board

A board is a list of rows. Each character is a region id, '.' is a hole,
and '_' is an unconstrained cell. Rules map region id -> (op, target).
"""
import sys
import time
from collections import Counter

PUZZLES = {
    "easy": dict(
        board=[".AA.",
               "BBCD",
               "E_C_"],
        rules={"A": ("=", None), "B": (">", 9), "C": (">", 9),
               "D": ("<", 2), "E": (">", 2)},
        dominoes="51 52 41 55 00"),
    "medium": dict(
        board=["...AAB",
               "...C.D",
               "EEEEDD",
               "F.G...",
               "FHH..."],
        rules={"A": ("=", None), "B": ("sum", 2), "C": ("<", 1),
               "D": (">", 12), "E": ("=", None), "F": ("sum", 9),
               "G": ("<", 1), "H": (">", 11)},
        dominoes="06 55 14 56 11 61 01 26"),
    "hard": dict(
        board=["ABB......",
               "_........",
               "C_DDEFGGG",
               "..HI.JG.K",
               "..HH.JJ._",
               "LLH_MNOPP"],
        rules={"A": (">", 2), "B": ("<", 6), "C": ("sum", 3),
               "D": ("<", 3), "E": ("sum", 2), "F": ("sum", 1),
               "G": ("=", None), "H": ("=", None), "I": ("sum", 0),
               "J": ("=", None), "K": ("sum", 1), "L": ("=", None),
               "M": ("sum", 5), "N": ("sum", 0), "O": ("sum", 0),
               "P": ("=", None)},
        dominoes="03 06 26 14 34 40 13 55 25 51 33 54 42 22 12 32"),
}


def feasible(op, target, vals, size):
    """Can a partially filled region still satisfy its rule?"""
    left = size - len(vals)
    if op == "=":
        return len(set(vals)) <= 1
    if op == "!=":
        return len(set(vals)) == len(vals)
    low, high = sum(vals), sum(vals) + 6 * left
    if op == "sum":
        return low <= target <= high
    if op == "<":
        return low < target
    if op == ">":
        return high > target
    raise ValueError(op)


def solve(board, rules, dominoes):
    """Yield (values, placements) for every distinct solution."""
    cells = {(r, c): ch for r, row in enumerate(board)
             for c, ch in enumerate(row) if ch != "."}
    sizes = Counter(cells.values())
    tray = Counter(tuple(sorted(map(int, d))) for d in dominoes.split())
    assert len(cells) == 2 * sum(tray.values()), "cell/domino count mismatch"
    assert set(rules) == set(cells.values()) - {"_"}, "region/rule mismatch"
    vals = {}
    region = {k: [] for k in sizes}
    placed = []

    def neighbors(cell):
        r, c = cell
        return [n for n in ((r, c + 1), (r + 1, c), (r, c - 1), (r - 1, c))
                if n in cells and n not in vals]

    def put(cell, v):
        k = cells[cell]
        vals[cell] = v
        region[k].append(v)
        return k == "_" or feasible(*rules[k], region[k], sizes[k])

    def take(cell):
        region[cells[cell]].pop()
        del vals[cell]

    def step():
        if len(vals) == len(cells):
            yield dict(vals), list(placed)
            return
        # Most constrained empty cell first: fewest open neighbors.
        a = min((c for c in cells if c not in vals),
                key=lambda c: (len(neighbors(c)), c))
        for b in neighbors(a):
            for d in list(tray):
                if not tray[d]:
                    continue
                tray[d] -= 1
                for x, y in {d, d[::-1]}:
                    ok = put(a, x)
                    ok = put(b, y) and ok
                    if ok:
                        placed.append((a, b, x, y))
                        yield from step()
                        placed.pop()
                    take(b)
                    take(a)
                tray[d] += 1

    yield from step()


def main():
    for name, p in PUZZLES.items():
        start = time.perf_counter()
        sols = list(solve(**p))
        ms = (time.perf_counter() - start) * 1000
        grids = {tuple(sorted(v.items())) for v, _ in sols}
        print(f"{name}: {len(sols)} placement(s), "
              f"{len(grids)} distinct value grid(s), {ms:.1f} ms")
        if "--show" in sys.argv and sols:
            v, placed = sols[0]
            for r, row in enumerate(p["board"]):
                print("  " + " ".join(str(v.get((r, c), "."))
                                      for c in range(len(row))))
            for a, b, x, y in placed:
                print(f"  [{x}|{y}] at {a} -> {b}")


if __name__ == "__main__":
    main()
