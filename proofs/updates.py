"""Single-profile staging transitions. No artifact bytes or signature algorithms."""

from pathlib import Path
from z3 import And, Bool, Function, If, Implies, IntSort, Ints, Not, Or, Solver, sat, unsat

src = Path(__file__).resolve().parents[1] / "src"


def guard(name, *fragments):
    text = "".join((src / name).read_text(encoding="utf-8").split())
    for expected, count in fragments:
        if text.count("".join(expected.split())) != count:
            raise RuntimeError(f"Review staging proof after change in {name}: {expected}")


# Cover both restoration paths, the high-water assignment, slot rotation,
# and argument order at the call sites. Rust integration tests run separately.
guard("update.rs",
      ("state.stream =", 1),
      ("Some((c, t, n)) if c == channel && t == target => *n, None => 0,", 1),
      ("policy::Policy::new(0, channel, true, false, sequence, cohort)", 1),
      ("if check.phase() != policy::Phase::Available", 1),
      ("""state.stream = Some((channel.clone(), target.clone(), r.sequence));
          state.stage(root, Path::new(source), &r.sha256, Some(Path::new(signature)),
                      Some((r.size, hash)),)?;""", 1),
      ("state.stage(root, Path::new(source), pin, None, None)?", 1),
      ("state.stage(root, Path::new(source), pin, Some(Path::new(sig)), None)?", 1),
      ("""self.backup = std::mem::replace(&mut self.staged, pin);
          self.previous = std::mem::replace(&mut self.current, release.map(|(_, proof)| proof));
          self.save(root)""", 1),
      ("""state.staged = std::mem::replace(&mut state.backup, "-".into());
          state.current = state.previous.take();
          state.save(root)?;""", 2),
      ("receipt(a, current)?, receipt(b, previous)?", 1),
      ('self.current.as_deref().unwrap_or("-"), self.previous.as_deref().unwrap_or("-")', 1))
guard("update/policy.rs",
      ("if r.sequence <= self.sequence || (!r.required && self.cohort >= r.rollout)", 1))
guard("update/manifest.rs",
      ("const MAX_SAFE: u64 = (1 << 53) - 1;", 1),
      ("(1..=MAX_SAFE).contains(n)", 1))
guard("update/receipt.rs",
      ("if r.sha256 != *pin || r.size != size || r.sequence > *sequence", 1))

MAX = (1 << 53) - 1
# One fixed channel and target. Positive tokens denote objects. Zero denotes
# absence. A receipt can describe only one artifact and one sequence here.
owner = Function("owner", IntSort(), IntSort())
number = Function("number", IntSort(), IntSort())
high, active, current, backup, previous, incoming, receipt = Ints(
    "high active current backup previous incoming receipt")


def associated(pin, proof, bound):
    return And(pin >= 0, proof >= 0,
               Implies(proof != 0, And(pin > 0, owner(proof) == pin,
                                       number(proof) >= 1, number(proof) <= bound)))


def valid(bound, pin, proof, old_pin, old_proof):
    return And(bound >= 0, bound <= MAX, associated(pin, proof, bound),
               associated(old_pin, old_proof, bound),
               Implies(old_pin != 0, And(pin != 0, old_pin != pin)))


def prove(name, premise, claim):
    check = Solver()
    check.add(premise)
    if check.check() != sat:
        raise AssertionError(f"Unreachable case: {name}")
    check.add(Not(claim))
    if check.check() != unsat:
        raise AssertionError(f"Unproved: {name}")
    print("proved", name)


before = (high, active, current, backup, previous)
prove("fresh profile", True, valid(0, 0, 0, 0, 0))
stage = And(incoming > 0, incoming != active)
verified = And(receipt > 0, associated(incoming, receipt, MAX))
seq = number(receipt)
# Required releases bypass rollout limits. Model the exact disjunction
# from Policy::decide and allow all outcomes of other eligibility checks.
cohort, rollout, earlier = Ints("cohort rollout earlier")
required = Bool("required")
excluded = Or(seq <= high, And(Not(required), cohort >= rollout))
accept = And(stage, verified, Not(excluded))
prove("no replay even after restore",
      And(valid(*before), stage, verified, earlier > 0, earlier <= high, seq <= earlier),
      Not(accept))
prove("required releases still advance",
      And(valid(*before), stage, verified, required, cohort >= rollout, accept), seq > high)

# The high-water mark is an inductive summary of the maximum accepted
# sequence. Every other operation contributes zero to the running maximum.
cases = [
    ("release", accept, (seq, incoming, receipt, active, current), seq),
    ("direct", stage, (high, incoming, 0, active, current), 0),
    ("rollback or recovery", backup > 0, (high, backup, previous, 0, 0), 0),
    ("rejection or intact recovery", True, before, 0),
]
for name, enabled, after, event in cases:
    prove(name, And(valid(*before), enabled),
          And(valid(*after), after[0] >= high, after[0] == If(event > high, event, high)))
