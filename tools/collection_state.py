"""Compare stateful MCP collection edits in independent disposable profiles."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from import_differential import environment


SEEDS = (1, 7, 29, 41, 73, 103, 211, 997)
BATCH = 8
STEPS = BATCH * 3
KEYS = ("atlas", "DÖcs", "wikiq", "manual")
SNIPS = (";tea", ";Édition", ";予定", "-hello")
BODIES = ("Hello {date}", "Hello\n{cursor}world", "雪 & café", "A\tB\\C")
LISTS = (("snippets_list", {}), ("quicklinks_list", {}))


def trace(seed):
    # Fixed-width xorshift independent of Python's random implementation.
    state = seed

    def draw(n):
        nonlocal state
        state ^= (state << 13) & 0xffffffff
        state ^= state >> 17
        state ^= (state << 5) & 0xffffffff
        return state % n

    ops = []
    for _ in range(STEPS):
        slot, version = draw(4), draw(4)
        key = KEYS[slot]
        trigger = SNIPS[slot]
        if draw(2):
            key, trigger = key.lower(), trigger.lower()
        url = f"https://example.invalid/{version}/{{query}}"
        op = draw(10)
        if op < 2:
            ops.append(("import", {"path": slot, "dry_run": op == 0}))
        elif op < 4:
            ops.append(("snippets_add", dict(name=f"Text {slot}", keyword=trigger,
                                              content=BODIES[version])))
        elif op == 4:
            ops.append(("snippets_remove", {"keyword": trigger}))
        elif op == 5:
            ops.append(("quicklinks_remove", {"keyword": key}))
        elif op == 6:
            ops.append(("quicklinks_add", dict(keyword=key, url=url, name=f"Guide {slot}",
                                                symbol="book", app="Browser")))
        else:
            destination = KEYS[(slot + 1) % len(KEYS)] if op == 9 else key
            data = dict(keyword=destination, orig_keyword=key, url=url)
            if op == 8:
                data.update(name="", app="", symbol="")
            ops.append(("quicklinks_add", data))
    return ops


def exports(root):
    paths = []
    for i, (key, trigger) in enumerate(zip(KEYS, SNIPS, strict=True)):
        path = root / f"export {i}.json"
        path.write_text(json.dumps([
            dict(keyword=trigger, name=f"Import {i}", text=BODIES[i]),
            dict(keyword=key, name=f"Website {i}", openWith="Browser",
                 url=f"https://example.invalid/docs/{i}/{{query}}"),
        ]), encoding="utf-8")
        paths.append(str(path))
    return paths


def session(binary, home, env, calls, paths):
    requests = []
    for i, (_, method, args) in enumerate(calls):
        if method == "import":
            args = dict(args, path=paths[args["path"]])
        requests.append(json.dumps(dict(jsonrpc="2.0", id=i, method="tools/call",
                                        params=dict(name="switchblade_" + method, arguments=args))))
    result = subprocess.run([binary, "mcp"], cwd=home, env=env, capture_output=True,
                            input=("\n".join(requests) + "\n").encode(), timeout=15)
    lines = result.stdout.splitlines()
    if result.returncode or len(lines) != len(calls):
        raise SystemExit("Incomplete MCP collection session")
    replies = []
    for i, line in enumerate(lines):
        reply = json.loads(line)
        if reply["id"] != i or "result" not in reply:
            raise SystemExit("Unexpected MCP response order or envelope")
        value = reply["result"]
        replies.append((value["isError"], json.loads(value["content"][0]["text"])))
    return replies


def invariant(calls, replies, previous):
    state = replies[:2]
    if previous is not None and state != previous:
        return calls[0][0], "collections", "restart"
    for i in range(2, len(calls), 3):
        index, method, args = calls[i]
        rejected, _ = replies[i]
        updated = replies[i + 1:i + 3]
        for slot, (collection, _) in enumerate(LISTS):
            if updated[slot][0]:
                return index, collection, "list failure"
            other = method != "import" and method.split("_")[0] != collection.split("_")[0]
            if (other or rejected or args.get("dry_run")) and state[slot] != updated[slot]:
                return index, collection, "unexpected write"
        state = updated
    return None


def compare(binaries, operations):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        paths = exports(root)
        homes = [root / "reference", root / "candidate"]
        targets = [(binary, home, environment(home)) for binary, home in zip(binaries, homes, strict=True)]
        previous = None
        for start in range(0, len(operations), BATCH):
            calls = [(start, name, args) for name, args in LISTS]
            for index, op in enumerate(operations[start:start + BATCH], start):
                calls.extend((index, name, args) for name, args in (op, *LISTS))
            left, right = [session(*target, calls, paths) for target in targets]
            if failure := invariant(calls, right, previous):
                return failure
            previous = right[-2:]
            for i, (a, b) in enumerate(zip(left, right, strict=True)):
                if a != b:
                    index, method, _ = calls[i]
                    return index, method, operations[index][0] if i >= 2 else "reload"
    return None


def reduce_failure(binaries, ops, failure):
    # Preserve the error category, even if deleting earlier edits shifts its index.
    kept = list(range(failure[0] + 1))
    width = len(kept) // 2
    while width:
        for i in range(len(kept) - width + 1):
            trial = kept[:i] + kept[i + width:]
            result = compare(binaries, [ops[j] for j in trial])
            if result and result[1:] == failure[1:] and trial[result[0]] == failure[0]:
                kept = trial
                break
        else:
            width //= 2
    return kept


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--seed", type=int)
    replay = parser.add_mutually_exclusive_group()
    replay.add_argument("--reduce", action="store_true")
    replay.add_argument("--steps", type=int, nargs="+")
    args = parser.parse_args()
    if args.seed is not None and not 0 < args.seed <= 0xffffffff:
        parser.error("seed must be a nonzero unsigned 32-bit integer")
    if args.steps and (args.seed is None or any(not 0 <= i < STEPS for i in args.steps)
                       or args.steps != sorted(set(args.steps))):
        parser.error("use --seed and strictly increasing zero-based indices for --steps")
    binaries = (args.reference.resolve(), args.candidate.resolve())
    seeds = SEEDS if args.seed is None else (args.seed,)
    for seed in seeds:
        ops = trace(seed)
        if args.steps:
            ops = [ops[i] for i in args.steps]
        failure = compare(binaries, ops)
        if failure:
            index, method, action = failure
            replay_args = f"--seed {seed}"
            if args.reduce or args.steps:
                steps = args.steps or reduce_failure(binaries, ops, failure)
                replay_args += " --steps " + " ".join(map(str, steps))
            raise SystemExit(f"Collection mismatch at step {index} during {action} ({method}). Replay with {replay_args}")
    size = len(args.steps) if args.steps else STEPS
    sessions = len(seeds) * ((size + BATCH - 1) // BATCH)
    print(f"{len(seeds) * size} collection transitions matched across {sessions} MCP sessions per binary")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, IndexError, KeyError):
        raise SystemExit("Unable to run an isolated collection session or decode its replies") from None
