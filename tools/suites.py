"""Inventory reference test declarations and validate selected Rust test pointers."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
# Pointers identify a related concern, without mapping individual test cases.
EXAMPLES = {
    "updater": ("src/update.rs", "signed_profile_rechecks_artifact_and_backup"),
    "tabs": ("src/browser.rs", "synthetic_order_and_actions"),
    "speedtest": ("src/extensions/speedtest.rs", "apple_final_does_not_inherit_progress"),
    "menus": ("src/browser.rs", "native_row_limits_and_parser"),
    "main": ("src/desktop.rs", "every_reference_command_activates_and_draws_in_an_isolated_demo"),
    "link_preview": ("src/link_preview.rs", "offline_cards_are_structured_and_utf8_safe"),
    "gif": ("src/services.rs", "local_tags_order_and_limits"),
    "dictionary": ("src/services.rs", "dictionary_wire_and_providers"),
    "dev_session": ("src/dev_session.rs","tsv_roundtrip_and_boundary_repair"),
    "devtools": ("src/devtools.rs", "offline_transforms"),
    "camera": ("src/desktop/native_ui/camera.rs", "primer_and_demo_never_start_capture"),
    "chat": ("src/services.rs", "opencode_profile_and_switching"),
    "confetti": ("src/desktop/studio.rs", "confetti_stops_painting_and_can_restart"),
    "app": ("src/desktop.rs", "desktop_actions_are_isolated_in_demo"),
    "audio": ("src/media.rs", "every_menu_action_is_mapped_without_running_a_process"),
    "calc": ("src/answers/calc.rs", "upstream_vectors"),
    "calendar": ("src/agenda.rs", "day_boundaries_and_status"),
    "clipboard": ("src/clipboard/tests.rs", "privacy_precedes_insertion"),
    "contacts": ("src/agenda.rs", "contacts_groups_and_phone_digits"),
    "control": ("tests/e2e.rs", "mcp_keeps_framing_after_errors"),
    "emoji": ("src/emoji.rs", "multi_term_slang_and_exclusions"),
    "extensions": ("src/extensions.rs", "validate_and_normalize"),
    "host": ("src/plugin.rs", "call_permission_and_cbor_view"),
    "input": ("src/settings.rs", "shortcut_validation_and_default_restore"),
    "migration": ("tests/migration_properties.rs", "equivalent_json_and_plist_preserve_special_characters"),
    "platform": ("src/platform.rs", "desktop_sections_and_visibility"),
    "plugins": ("src/plugin.rs", "upstream_samples"),
    "quicklinks": ("src/productivity.rs", "link_overrides_and_tombstones"),
    "search": ("src/search/tests.rs", "randomized_file_order"),
    "settings": ("src/preferences.rs", "settings_clicks_persist_in_an_isolated_profile"),
    "simulation": ("src/forecast.rs", "successful_failed_and_disconnected_jobs"),
    "snippets": ("src/productivity.rs", "injected_values_never_expand_recursively"),
    "storage": ("tests/utilities.rs", "explicit_storage_scan_preserves_contents"),
    "system": ("tests/utilities.rs", "process_snapshot_is_bounded_and_sorted"),
    "timers": ("src/timers.rs", "freeze_resume_expire_once"),
    "translator": ("src/translate.rs", "local_transport_fixture"),
    "ui": ("src/desktop.rs", "render_and_type_without_display"),
    "views": ("src/people.rs", "synthetic_people_panel"),
    "weather": ("tests/online_cli.rs", "weather_encodes_city_and_requests_selected_units"),
    "widgets": ("tests/utilities.rs", "offline_currency_snapshot_is_shared_and_expires"),
    "windows": ("src/windows.rs", "rounded_edges_tile_without_seams"),
}

BLOOD_TEST = re.compile(r'^[ \t]*test[ \t]+"', re.MULTILINE)
RUST_TEST = re.compile(r"^\s*#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn\s+(\w+)\s*\(", re.MULTILINE)


def scan(checkout):
    src = checkout / "src"
    suites = {}
    for path in sorted(src.rglob("*.blood")):
        name = path.relative_to(src).as_posix()
        count = len(BLOOD_TEST.findall(path.read_text(encoding="utf-8")))
        if name.endswith("_tests.blood") or count:
            suites[name] = count
    return suites


def verify(expected, actual):
    changed = sorted(k for k in expected.keys() | actual.keys()
                     if expected.get(k) != actual.get(k))
    if changed:
        raise SystemExit(f"{len(changed)} file counts differ, starting with {changed[0]}")


def report(reference):
    suites = reference["suites"]
    groups = defaultdict(list)
    for name, count in suites.items():
        topic = name.split("/", 1)[0].removesuffix("_tests.blood")
        groups[topic].append(count)
    if not suites or EXAMPLES.keys() - groups.keys():
        raise SystemExit("Review topic mappings against the reference")
    lines = [
        "# Test inventory", "",
        f"Switchblade `{reference['ref']}` has {sum(suites.values()):,} test declarations "
        f"in {len(suites)} files under `src`. The file count includes "
        f"{sum(n == 0 for n in suites.values())} simulation helpers without direct declarations.",
        "",
        "Topics use the first source directory or the root suite stem. Each link "
        "points to one related Rust test. A dash means no example was selected. "
        "The examples include ignored and platform-specific tests. They do not "
        "establish execution, equivalence or coverage of the corresponding suite.",
        "",
        "Run `python3 tools/suites.py --check` to validate the example names and "
        "this report against [the inventory](reference.json). Add "
        "`--upstream PATH` to recount all Blood sources in a pinned checkout and "
        "compare each relative filename and count. Both scans are textual. "
        "The Rust check only recognizes explicit `#[test]` functions. "
        "Omit `--check` to print the report.", "",
        "| Topic | Files | Declarations | Related Silex test |",
        "| --- | ---: | ---: | --- |",
    ]
    for topic, counts in sorted(groups.items()):
        link = "—"
        if topic in EXAMPLES:
            path, function = EXAMPLES[topic]
            source = (ROOT / path).read_text(encoding="utf-8")
            if RUST_TEST.findall(source).count(function) != 1:
                raise SystemExit(f"Missing or ambiguous test in {path} for {topic}")
            link = f"[`{function}`](../{path})"
        lines.append(f"| {topic} | {len(counts)} | {sum(counts)} | {link} |")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, help="Switchblade checkout root")
    parser.add_argument("--check", action="store_true", help="Verify docs/suites.md")
    args = parser.parse_args()
    reference = json.loads((ROOT / "docs/reference.json").read_text(encoding="utf-8"))
    if args.upstream:
        verify(reference["suites"], scan(args.upstream))
    text = report(reference)
    if args.check:
        if (ROOT / "docs/suites.md").read_text(encoding="utf-8") != text:
            raise SystemExit("Regenerate docs/suites.md with tools/suites.py")
        print("Test suite inventory and Rust examples verified")
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
