"""Integer grid partition checks for valid spans in src/windows.rs."""
from pathlib import Path
import re
from z3 import And, Ints, Not, SolverFor, unsat

source = (Path(__file__).parents[1] / "src/windows.rs").read_text()
body = source.split("fn span(", 1)[1].split("{", 1)[1].split("}", 1)[0]
expected = """
    let available = width - (n + 1) * gap;
    let boundary = |i| origin + gap + (available * i + n / 2) / n + i * gap;
    let x = boundary(start);
    (x, boundary(end) - gap - x)
"""
if re.sub(r"\s", "", body) != re.sub(r"\s", "", expected):
    raise RuntimeError("Review the grid model after changes to span")

origin, width, gap = Ints("origin width gap")
for n in range(1, 4):
    available = width - (n + 1) * gap
    # Nonnegative numerators give the same division in Rust and SMT-LIB.
    edges = [origin + gap + (available * i + n // 2) / n + i * gap
             for i in range(n + 1)]
    sizes = [edges[i+1] - gap - edges[i] for i in range(n)]
    claims = [edges[0] == origin + gap, edges[-1] == origin + width,
              sum(sizes) == available]
    for a in sizes:
        claims += [a >= 1, a <= width]
        claims.extend(a - b <= 1 for b in sizes)
    for i in range(n):
        for j in range(i+1, n+1):
            span = edges[j] - gap - edges[i]
            claims += [edges[i] >= origin + gap,
                       edges[i] + span <= origin + width - gap,
                       span == sum(sizes[i:j]) + (j-i-1) * gap]
    solver = SolverFor("QF_LIA")
    solver.add(origin >= -1000000, origin <= 1000000, width <= 1000000,
               gap >= 0, gap <= 64, available >= n, Not(And(*claims)))
    if solver.check() != unsat:
        raise RuntimeError(f"Grid proof failed for {n} cells")
    print(f"{n} cells: positive, balanced, contained and adjacent spans proved")
