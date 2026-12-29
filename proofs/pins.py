"""Index-level proof for moving a unique pin and reversing that move."""

from pathlib import Path

from z3 import And, If, Ints, Not, Solver, unsat

root = Path(__file__).resolve().parents[1] / "src"
profile = (root / "search/profile.rs").read_text()
launcher = (root / "lib.rs").read_text()
for source, fragment in [
    (profile, "self.unpin(id); self.pins.insert(position.min(self.pins.len()), id.into());"),
    (profile, "self.pins.retain(|k| k != id)"),
    (launcher, 'let at = pins.iter().position(|id| id == target).ok_or("Unknown target pin")?;'),
    (launcher, "self.place_pin(key, Some(at))"),
    (launcher, """self.profile.unpin(key);
        if let Some(at) = before.iter().position(|id| id == key) {
            self.profile.pin(key, at);
        }"""),
]:
    compact = lambda text: "".join(text.split())
    if compact(fragment) not in compact(source):
        raise RuntimeError("Review the pin move model against the updated Rust implementation.")


def moved(i, old, new):
    # Removing a unique key shifts its successors down one index.
    # Reinsertion shifts every survivor at or beyond the destination up one.
    after_remove = If(i > old, i - 1, i)
    return If(i == old, new, If(after_remove >= new, after_remove + 1, after_remove))


n, a, b, i, j = Ints("n a b i j")
valid = And(n > 0, *[And(0 <= x, x < n) for x in (a, b, i, j)])
x, y = moved(i, a, b), moved(j, a, b)
checks = [
    ("destination", True, moved(a, a, b) == b),
    ("bounds", True, And(0 <= x, x < n)),
    ("no collision", i != j, x != y),
    ("stable survivors", And(i < j, i != a, j != a), x < y),
    ("rollback", True, moved(x, b, a) == i),
]
for name, assumption, conclusion in checks:
    solver = Solver()
    solver.add(valid, assumption, Not(conclusion))
    if solver.check() != unsat:
        raise AssertionError(name)
    print("proved", name)
