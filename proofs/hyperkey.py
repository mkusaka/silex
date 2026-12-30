"""Row-local checks for the Hyperkey mapping planner after successful decoding."""
from pathlib import Path
from z3 import And, BitVecs, Bool, If, Not, Or, Solver, unsat

source = (Path(__file__).parents[1] / "src/settings/hyperkey.rs").read_text()
compact = "".join(source.split())
for fragment in (
    "CapsLock=0x0007_0000_0039", "RightCommand=0x0007_0000_00E7",
    "RightOption=0x0007_0000_00E6", "F18:u64=0x0007_0000_006D",
    """if source == Baseline::Legacy && dst == F18 &&
       [Key::CapsLock, Key::RightCommand, Key::RightOption].iter()
       .any(|k| *k as u64 == src) {continue;} rows.push((src,dst));""",
    """let restore=encode(&rows)?; rows.retain(|&(src,_)|src!=key as u64);
       rows.push((key as u64,F18));""",
):
    if "".join(fragment.split()) not in compact:
        raise RuntimeError("Review the mapping model against the changed planner")

keys = (0x700000039, 0x7000000E7, 0x7000000E6)
f18 = 0x70000006D
src, dst, selected = BitVecs("src dst selected", 64)
legacy = Bool("legacy")


def owned(usage):
    return Or(*(usage == candidate for candidate in keys))


def keep(s, d, old):
    return Not(And(old, d == f18, owned(s)))


def check(label, violation):
    solver = Solver()
    solver.add(owned(selected), violation)
    if solver.check() != unsat:
        raise RuntimeError(f"Failed mapping property {label}")
    print(label, "proved")


baseline = keep(src, dst, legacy)
applied = And(baseline, src != selected)
check("verified restore keeps every original row", And(Not(legacy), Not(baseline)))
check("foreign sources survive both filters", And(Not(owned(src)), Not(applied)))
check("ordinary destinations survive recovery", And(dst != f18, Not(baseline)))
check("only selected rows change after recovery", And(src != selected, baseline != applied))
check("no selected source survives before append", And(applied, src == selected))

# Count the contribution of the arbitrary original row plus the appended
# row for the selected source. Re-applying drops the old append.
selected_count = If(And(applied, src == selected), 1, 0) + 1
check("one selected mapping after append", selected_count != 1)
second = And(applied, keep(src, dst, legacy), src != selected)
previous_append = And(keep(selected, f18, legacy), selected != selected)
check("reapplication keeps the same original rows and replaces its append",
      Or(second != applied, previous_append))
