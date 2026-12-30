"""Offline mutation checks for clipboard policy and ranking."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

SOURCE = Path(__file__).resolve().parents[1] / "src"
MUTATIONS = {
    "recording": ("if !self.recording", "if self.recording"),
    "ignore_app": ("[&clip.bundle, &clip.app]", "[&clip.bundle]"),
    "ignore_bundle": ("[&clip.bundle, &clip.app]", "[&clip.app]"),
    "html": ("&clip.html,", "&clip.text,"),
    "case": ("ci.is_some()", "ci.is_none()"),
    "one_char": ("p == '?'", "p == '!'"),
    "anchor_start": ("if !start {", "if start {"),
    "anchor_end": ("if !end {", "if end {"),
}
TESTS = ("privacy_precedes_insertion", "denied_writes_leave_history_unchanged")

# Two additional negative controls distinguish a full match from a substring.
CONTROLS = """
#[test]
fn start_anchor() {
    assert!(!policy::glob_for_test("^row", "new row"));
    assert!(policy::glob_for_test("^row", "row one"));
}
#[test]
fn end_anchor() {
    assert!(!policy::glob_for_test("row$", "row one"));
    assert!(policy::glob_for_test("row$", "new row"));
}
"""


def prepare(root):
    original = (SOURCE / "clipboard/policy.rs").read_text()
    variants = {"baseline": original}
    for name, (old, new) in MUTATIONS.items():
        if original.count(old) != 1:
            raise SystemExit(f"Review mutation {name} after source changes")
        variants[name] = original.replace(old, new)
    # Each mutation uses the same default storage policy without a profile.
    modules = ["""
#![allow(dead_code, unused_imports)]
mod settings { pub mod registry {
    pub fn clipboard_rules(_: &std::path::Path)
    -> Result<(bool, Vec<String>, Vec<String>, i64, usize, u64), String> {
        Ok((true, vec![], vec![], 7776000, 2000, 536870912))
    }
}}
"""]
    # Only policy regressions run per mutant. Retention tests call the actual
    # settings writer, and the asset tests refer to the top-level clipboard
    # module. Both run separately in the ordinary library suite.
    support, *tests = (SOURCE / "clipboard/tests.rs").read_text().split("#[test]")
    selected = [support]
    for test in TESTS:
        (body,) = [case for case in tests if case.lstrip().startswith(f"fn {test}()")]
        selected.append(body)
    assets, marker, _ = (SOURCE / "clipboard/assets.rs").read_text().partition("#[cfg(test)]\nmod tests")
    if not marker:
        raise SystemExit("Review clipboard asset test boundary")
    for name, source in variants.items():
        folder = root / name
        (folder / "clipboard").mkdir(parents=True)
        for module in ("codec", "query"):
            shutil.copyfile(SOURCE / f"clipboard/{module}.rs", folder / f"{module}.rs")
        (folder / "assets.rs").write_text(assets)
        (folder / "clipboard/tests.rs").write_text("#[test]".join(selected))
        wrapper = "\npub(super) fn glob_for_test(p:&str,t:&str)->bool { glob(p,t) }\n"
        (folder / "policy.rs").write_text(source + wrapper)
        # Demo cards depend on the link preview service and are never exercised
        # by policy tests. Keep the complete history, codec and policy code.
        history = (SOURCE / "clipboard.rs").read_text().replace("pub mod demo;", "")
        (folder / "mod.rs").write_text(history + CONTROLS)
        modules.append(f"mod {name};")
    (root / "check.rs").write_text("\n".join(modules))
    # Reuse versions from the project lockfile. CI has already fetched the
    # crates during the main test build. Keep all generated files private.
    shutil.copyfile(SOURCE.parent / "Cargo.lock", root / "Cargo.lock")
    (root / "Cargo.toml").write_text("""[package]
name = "policy-check"
version = "0.1.0"
edition = "2024"
[lib]
path = "check.rs"
[dependencies]
chrono = "0.4"
base64 = "0.22"
sha2 = "0.10"
getrandom = "0.4"
""")
    result = subprocess.run(
        ["cargo", "test", "--offline", "--no-run", "--lib", "--message-format=json-render-diagnostics", "-j1"],
        cwd=root, check=True, timeout=420, stdout=subprocess.PIPE, text=True,
        env=dict(os.environ, RUSTFLAGS="-C link-arg=-fuse-ld=mold"),
    )
    (exe,) = [msg["executable"] for msg in map(json.loads, result.stdout.splitlines())
              if msg.get("executable") and msg["target"]["name"] == "policy_check"]
    shutil.copy2(exe, root / "check")


def failed(root, name):
    tests = [f"{name}::tests::{test}" for test in TESTS]
    tests.extend([f"{name}::start_anchor", f"{name}::end_anchor"])
    result = subprocess.run(
        ["./check", "--test-threads=1", "--exact", *tests], cwd=root,
        env=dict(os.environ, TMPDIR=str(root)), capture_output=True, text=True, timeout=15,
    )
    lines = result.stdout.splitlines()
    failures = []
    for test in tests:
        if f"test {test} ... FAILED" in lines:
            failures.append(test.split("::")[-1])
        elif f"test {test} ... ok" not in lines:
            raise SystemExit(f"Missing test result for {test}")
    if result.returncode != (101 if failures else 0):
        raise SystemExit(f"Unexpected test runner status for {name}")
    return failures


def main():
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        prepare(root)
        if failed(root, "baseline"):
            raise SystemExit("Unmodified baseline failed")
        existing = detected = 0
        for name in MUTATIONS:
            failures = failed(root, name)
            existing += any(test in TESTS for test in failures)
            detected += bool(failures)
            print(name, ", ".join(failures) or "survived")
        print(f"Existing tests detected {existing}/{len(MUTATIONS)}")
        print(f"With anchor controls detected {detected}/{len(MUTATIONS)}")
        if detected != len(MUTATIONS):
            raise SystemExit("At least one mutation survived")





def check_rank_mutants():
    """Compile the production expression with one changed field at a time."""
    source = (SOURCE / "search/matcher.rs").read_text()
    body = "pub fn rank_key(" + source.split("pub fn rank_key(", 1)[1].split("}", 1)[0] + "}"
    tests = (SOURCE.parent / "tests/rank_fields.rs").read_text()
    tests = tests.replace("use silex::search::rank_key;", "")
    mutations = {
        "tier": ("stratum & 15", "stratum & 7"),
        "minimum": ("-32768", "-32767"),
        "maximum": ("32767", "32766"),
        "posterior": ("<< 44", "<< 43"),
        "lexical": ("<< 28", "<< 27"),
        "health": ("<< 16", "<< 17"),
        "health_ceiling": ("4095", "4094"),
        "lexical_ceiling": ("65535", "65534"),
        "tie": ("u64::from(tie)", "u64::from(tie / 2)"),
    }
    variants = {"baseline": body}
    for name, (old, new) in mutations.items():
        if body.count(old) != 1:
            raise SystemExit(f"Review rank mutation {name}")
        variants[name] = body.replace(old, new)
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / "ranks.rs").write_text("\n".join(
            f"mod {name} {{\n{src}\n{tests}\n}}" for name, src in variants.items()
        ))
        subprocess.run(["rustc", "--edition=2024", "--test", "-C", "link-arg=-fuse-ld=mold",
                        "ranks.rs", "-o", "ranks"], cwd=root, check=True, timeout=180)
        for name in variants:
            case = name + "::fields_saturate_and_round_trip"
            run = subprocess.run(["./ranks", "--exact", case], cwd=root, text=True,
                                 capture_output=True, timeout=15)
            expected = (0, "ok") if name == "baseline" else (101, "FAILED")
            if run.returncode != expected[0] or f"test {case} ... {expected[1]}" not in run.stdout.splitlines():
                raise SystemExit(f"Unexpected mutation result for {case}")
        print(f"Rank field tests detected {len(mutations)}/{len(mutations)}")


if __name__ == "__main__":
    main()
    check_rank_mutants()
