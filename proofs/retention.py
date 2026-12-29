"""Compare the clipboard scan with a bounded, declarative prefix specification."""

from itertools import product
from pathlib import Path

MAX = 2**64 - 1
LOW, HIGH = -(2**63), 2**63 - 1

# Keep the translation below tied to the actual predicate. Ignore whitespace.
EXPECTED = """
    let mut count = 0;
    let mut total = 0u64;
    let mut exhausted = false;
    let mut first = true;
    self.items.retain(|c| {
        if !c.pinned && age > 0 && now.saturating_sub(c.at) >= age {
            return false;
        }
        let newest = first;
        first = false;
        if c.pinned {
            return true;
        }
        count += 1;
        total = total.saturating_add(c.cost());
        exhausted |= (max > 0 && count > max) || (bytes > 0 && total > bytes);
        newest || !exhausted
    });
"""


def check_source():
    source = (Path(__file__).parents[1] / "src/clipboard.rs").read_text()
    body = source.split("pub fn prune(", 1)[1].split("{", 1)[1].split("pub fn search(", 1)[0]
    if body.split() != (EXPECTED + "}").split():
        raise RuntimeError("History::prune changed. Review the retention model.")


def scan(rows, count_limit, byte_limit, now=10, age=5):
    """Translation of History::prune. Costs are inputs, not re-computed here."""
    count = total = 0
    exhausted = False
    first = True
    kept = []
    for row in rows:
        _, (pin, at, cost) = row
        if not pin and age > 0 and max(LOW, min(HIGH, now - at)) >= age:
            continue
        newest = first
        first = False
        if pin:
            kept.append(row)
            continue
        count += 1
        total = min(MAX, total + cost)
        exhausted |= (count_limit > 0 and count > count_limit) or (
            byte_limit > 0 and total > byte_limit
        )
        if newest or not exhausted:
            kept.append(row)
    return kept


def spec(rows, count_limit, byte_limit, now=10, age=5):
    """Keep all pins, first survivor, and the longest affordable live prefix."""
    eligible = [r for r in rows if r[1][0] or age <= 0 or r[1][1] > now - age]
    ordinary = [r for r in eligible if not r[1][0]]
    # Saturation at u64::MAX makes a MAX cap equivalent to unlimited.
    if byte_limit not in (0, MAX):
        while sum(r[1][2] for r in ordinary) > byte_limit:
            ordinary.pop()
    allowed = ordinary[:count_limit or None] + eligible[:1]
    return [r for r in eligible if r[1][0] or r in allowed]


def check(rows, count, budget, now=10, age=5):
    actual = scan(rows, count, budget, now, age)
    expected = spec(rows, count, budget, now, age)
    repeated = scan(actual, count, budget, now, age)
    if actual != expected or actual != repeated:
        raise RuntimeError((rows, count, budget, now, age, actual, expected, repeated))
    return {r[0] for r in actual}


def main():
    check_source()
    kinds = [(True, 0, MAX), (False, 5, 1), (False, 6, 1),
             (False, 10, 2), (False, 11, 3), (False, 9, MAX)]
    cases = 0
    for length in range(6):
        for values in product(kinds, repeat=length):
            rows = list(enumerate(values))
            lower_count = {}
            for count in (1, 2, 3, 4, 0):
                lower_budget = set()
                for budget in (1, 2, 3, 4, MAX - 1, MAX, 0):
                    kept = check(rows, count, budget)
                    if not lower_budget <= kept or not lower_count.get(budget, set()) <= kept:
                        raise RuntimeError(("non-monotone", rows, count, budget))
                    lower_budget = lower_count[budget] = kept
                    cases += 1
    print(f"{cases} retention cases passed")
    boundaries = 0
    times = (LOW, LOW + 1, -1, 0, 1, HIGH - 1, HIGH)
    for now, at, age in product(times, repeat=3):
        check([(0, (False, at, 1)), (1, (True, at, MAX))], 1, 1, now, age)
        boundaries += 1
    print(f"{boundaries} signed timestamp cases passed")


if __name__ == "__main__":
    main()
