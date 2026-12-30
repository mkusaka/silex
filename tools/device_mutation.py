"""Compile production device filters with targeted faults, without touching devices."""

import argparse
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FILTERS = ROOT / "src/desktop/native_ui/devices"
CASES = {
    "hyperkey": {
        "stale": ("source == Baseline::Legacy", "source == Baseline::Verified"),
        "preserve": ("src != key as u64", "src == key as u64"),
        "destination": ("dst == F18", "dst != F18"),
        "remap": ("rows.push((key as u64, F18))", "rows.push((key as u64, 0))"),
        "undo": ("let restore = encode(&rows)?", "let restore = encode(&[])?"),
        "capacity": ("text.len() > 4096", "text.len() > 65536"),
        "reorder": ("rows.push((src, dst))", "rows.insert(0, (src, dst))"),
    },
    "audio": {
        "direction": ("d.kind == kind", "d.kind != kind"),
        "case_fold": ("query.to_lowercase()", "query.to_owned()"),
        "all_terms": ("terms.iter().all(|term| hay.contains(term))",
                      "terms.iter().any(|term| hay.contains(term))"),
        "transport": ("device.transport_keyword()", '""'),
        "subsequence": ("loose.push(device)", "loose.clear()"),
        "precedence": ("if exact.is_empty() { loose } else { exact }",
                       "if loose.is_empty() { exact } else { loose }"),
    },
    "bluetooth": {
        "aliases": ("aliases.contains(term)", "false"),
        "connection": ("state.contains(term)", "false"),
        "level": ("level.to_lowercase().contains(term)", "false"),
        "tie": ("!d.active", "d.active"),
        "best_first": ("Reverse(*score)", "Reverse(-*score)"),
    },
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", type=Path, default=ROOT / "target/debug")
    args = parser.parse_args()
    target = args.target.resolve()
    library = target / "libsilex.rlib"
    deps = [target / "deps"]
    if not deps[0].exists():
        # Ohm stores outputs under per-package build directories.
        deps = list((target / "build").glob("*/*/out"))
        library = max((target / "build/silex").glob("*/out/libsilex-*.rlib"),
                      key=lambda p: p.stat().st_mtime_ns)
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        modules = ["use silex::native::devices::{Device, Kind, Snapshot};"]
        for name, mutations in CASES.items():
            directory = ROOT / "src/settings" if name == "hyperkey" else FILTERS
            original = (directory / f"{name}.rs").read_text()
            variants = {name: original}
            for label, (old, new) in mutations.items():
                if original.count(old) != 1:
                    raise SystemExit(f"Review mutation {name}/{label}")
                variants[label] = original.replace(old, new)
            for label, variant in variants.items():
                (work / f"{label}.rs").write_text(variant)
                modules.append(f"mod {label};")
        (work / "suite.rs").write_text("\n".join(modules))
        subprocess.run(["rustc", "--edition=2024", "--test", "-Aunused", "-C",
                        "link-arg=-fuse-ld=mold", "--extern", f"silex={library}",
                        *(f"-Ldependency={p}" for p in deps), "suite.rs"],
                       cwd=work, timeout=180, check=True)
        for name, mutations in CASES.items():
            for label in [name, *mutations]:
                result = subprocess.run(["./suite", f"{label}::tests::"], cwd=work, timeout=15,
                                        text=True, capture_output=True)
                baseline = label == name
                line = " ... ok" if baseline else " ... FAILED"
                if result.returncode != (0 if baseline else 101) or not any(
                    row.startswith(f"test {label}::tests::") and row.endswith(line)
                    for row in result.stdout.splitlines()
                ):
                    raise SystemExit(f"Unexpected outcome for {name}/{label}")
            print(f"{name} detected {len(mutations)}/{len(mutations)} mutations")


if __name__ == "__main__":
    main()
