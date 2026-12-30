"""Bit-vector check for the specific packing expression in rank_key."""
import re
from pathlib import Path
from z3 import BitVec, BitVecVal, Extract, If, Or, And, Not, ULT, SolverFor, ZeroExt, unsat

source = (Path(__file__).parents[1]/"src/search/matcher.rs").read_text()
body = source.split("pub fn rank_key(",1)[1].split("{",1)[1].split("}",1)[0]
expected = """(u64::from(stratum & 15) << 60)
| (((posterior.clamp(-32768, 32767) + 32768) as u64) << 44)
| ((lexical.clamp(0, 65535) as u64) << 28)
| ((health.clamp(0, 4095) as u64) << 16)
| u64::from(tie)"""
if re.sub(r"\s","",body)!=re.sub(r"\s","",expected):
    raise RuntimeError("Packing changed. Review the model before continuing.")

def clamp(v,lo,hi):
    return If(v<lo,BitVecVal(lo,64),If(v>hi,BitVecVal(hi,64),v))

def row(name):
    s,p,l,h,t=[BitVec(name+k,n) for k,n in zip("splht",(8,64,64,64,16))]
    fields=[ZeroExt(56,s & 15),clamp(p,-32768,32767)+32768,
            clamp(l,0,65535),clamp(h,0,4095),ZeroExt(48,t)]
    key=(fields[0]<<60)|(fields[1]<<44)|(fields[2]<<28)|(fields[3]<<16)|fields[4]
    return fields,key

def check(label,violates):
    solver=SolverFor("QF_BV")
    solver.add(violates)
    status=solver.check()
    if status != unsat:
        raise RuntimeError(f"{label} failed: {status}")
    print(label,"proved")

x,a=row("a")
y,b=row("b")
parts = [(63,60),(59,44),(43,28),(27,16),(15,0)]
check("fields round trip",Or(*[ZeroExt(63-hi+lo,Extract(hi,lo,a))!=field
                               for (hi,lo),field in zip(parts,x)]))
less=ULT(x[-1],y[-1])
for u,v in reversed(list(zip(x[:-1],y[:-1]))):
    less=Or(ULT(u,v),And(u==v,less))
check("lexicographic order", ULT(a,b)!=less)
check("equality", (a==b)!=And(*[u==v for u,v in zip(x,y)]))

# For an empty query without pins and usage, every eligible row has the
# same tier, posterior, lexical score and health. After the u16 tie field
# saturates, ascending original position breaks ties in the sorted tuple.
search = (Path(__file__).parents[1] / "src/search.rs").read_text()
profile = (Path(__file__).parents[1] / "src/search/profile.rs").read_text()
for snippet, code in [
    ("terms.is_empty() && profile.default_order()", search),
    ("self.pins.is_empty() && self.scores.is_empty()", profile),
    ("u16::MAX.saturating_sub(u16::try_from(i).unwrap_or(u16::MAX))", search),
    ("hits.push((Reverse(key), i))", search),
]:
    if snippet not in code:
        raise RuntimeError("Empty-query ranking changed. Review the model.")

i, j = BitVec("earlier", 64), BitVec("later", 64)
def tie(position):
    return If(ULT(position, 65535), 65535 - position, BitVecVal(0, 64))

check("empty-query order including saturated ties",
      And(ULT(i, j), ULT(tie(i), tie(j))))
check("strict order before saturation",
      And(ULT(i, j), ULT(i, 65535), tie(i) == tie(j)))

# The heap maximum is the worst retained (Reverse(rank), index). Treat
# indices as unsigned 64-bit values, also covering every 32-bit position.
page = (Path(__file__).parents[1]/"src/search.rs").read_text()
for fragment in [
    "type Hit = (Reverse<u64>, usize);",
    """self.total += 1;
       if self.best.len() < self.limit { self.best.push(candidate); }
       else if let Some(mut worst) = self.best.peek_mut() && candidate < *worst {
           *worst = candidate;
       }""",
    "let mut rows = self.best.into_vec(); rows.sort_unstable(); rows",
]:
    if "".join(fragment.split()) not in "".join(page.split()):
        raise RuntimeError("Review heap invariants against the changed search code")


def hit(name):
    return BitVec(name + "_rank", 64), BitVec(name + "_position", 64)


def better(left, right):
    return Or(ULT(right[0], left[0]),
              And(left[0] == right[0], ULT(left[1], right[1])))


candidate, worst, retained, rejected = [hit(n) for n in ("new", "worst", "kept", "old")]
# Induction step for a full, positive-capacity page. The partial-page
# case retains every input. All rejected rows come after the old maximum.
invariant = And(Not(better(worst, retained)), Not(better(rejected, worst)))
replace = better(candidate, worst)
check("discarded arrival cannot beat any kept row",
      And(invariant, Not(replace), better(candidate, retained)))
check("old rejection cannot beat the replacement",
      And(invariant, replace, better(rejected, candidate)))
check("old rejection cannot beat any retained row",
      And(invariant, better(rejected, retained)))
check("replacement respects saturated position ties",
      And(candidate[0] == worst[0], replace != ULT(candidate[1], worst[1])))
