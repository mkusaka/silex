"""Bit-vector check for the specific packing expression in rank_key."""
import re
from pathlib import Path
from z3 import BitVec, BitVecVal, Extract, If, Or, And, ULT, SolverFor, ZeroExt, unsat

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
