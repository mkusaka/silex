# Test inventory

Switchblade `879c5aacf2e1ba1237c913aee35e36ca29a96b40` has 2,044 test declarations in 188 files under `src`. The file count includes 8 simulation helpers without direct declarations.

Topics use the first source directory or the root suite stem. Each link points to one related Rust test. A dash means no example was selected. The examples include ignored and platform-specific tests. They do not establish execution, equivalence or coverage of the corresponding suite.

Run `python3 tools/suites.py --check` to validate the example names and this report against [the inventory](reference.json). Add `--upstream PATH` to recount all Blood sources in a pinned checkout and compare each relative filename and count. Both scans are textual. The Rust check only recognizes explicit `#[test]` functions. Omit `--check` to print the report.

| Topic | Files | Declarations | Related Silex test |
| --- | ---: | ---: | --- |
| app | 10 | 59 | [`desktop_actions_are_isolated_in_demo`](../src/desktop.rs) |
| audio | 3 | 37 | [`every_menu_action_is_mapped_without_running_a_process`](../src/media.rs) |
| calc | 6 | 109 | [`upstream_vectors`](../src/answers/calc.rs) |
| calendar | 4 | 68 | [`day_boundaries_and_status`](../src/agenda.rs) |
| camera | 1 | 28 | [`primer_and_demo_never_start_capture`](../src/desktop/native_ui/camera.rs) |
| chat | 7 | 101 | [`opencode_profile_and_switching`](../src/services.rs) |
| clipboard | 10 | 103 | [`privacy_precedes_insertion`](../src/clipboard/tests.rs) |
| confetti | 2 | 21 | [`confetti_stops_painting_and_can_restart`](../src/desktop/studio.rs) |
| contacts | 1 | 31 | [`contacts_groups_and_phone_digits`](../src/agenda.rs) |
| control | 5 | 55 | [`mcp_keeps_framing_after_errors`](../tests/e2e.rs) |
| dev_session | 1 | 4 | [`tsv_roundtrip_and_boundary_repair`](../src/dev_session.rs) |
| devtools | 2 | 18 | [`offline_transforms`](../src/devtools.rs) |
| dictionary | 1 | 34 | [`dictionary_wire_and_providers`](../src/services.rs) |
| emoji | 5 | 54 | [`multi_term_slang_and_exclusions`](../src/emoji.rs) |
| extensions | 6 | 59 | [`validate_and_normalize`](../src/extensions.rs) |
| gif | 3 | 34 | [`local_tags_order_and_limits`](../src/services.rs) |
| host | 6 | 25 | [`call_permission_and_cbor_view`](../src/plugin.rs) |
| input | 12 | 131 | [`shortcut_validation_and_default_restore`](../src/settings.rs) |
| link_preview | 1 | 21 | [`offline_cards_are_structured_and_utf8_safe`](../src/link_preview.rs) |
| main | 1 | 26 | [`every_reference_command_activates_and_draws_in_an_isolated_demo`](../src/desktop.rs) |
| menus | 2 | 21 | [`native_row_limits_and_parser`](../src/browser.rs) |
| migration | 4 | 36 | [`equivalent_json_and_plist_preserve_special_characters`](../tests/migration_properties.rs) |
| platform | 1 | 17 | [`desktop_sections_and_visibility`](../src/platform.rs) |
| plugins | 3 | 18 | [`upstream_samples`](../src/plugin.rs) |
| quicklinks | 3 | 42 | [`link_overrides_and_tombstones`](../src/productivity.rs) |
| search | 16 | 200 | [`randomized_file_order`](../src/search/tests.rs) |
| settings | 11 | 87 | [`settings_clicks_persist_in_an_isolated_profile`](../src/preferences.rs) |
| simulation | 12 | 20 | [`successful_failed_and_disconnected_jobs`](../src/forecast.rs) |
| snippets | 5 | 73 | [`injected_values_never_expand_recursively`](../src/productivity.rs) |
| speedtest | 1 | 13 | [`apple_final_does_not_inherit_progress`](../src/extensions/speedtest.rs) |
| storage | 6 | 74 | [`explicit_storage_scan_preserves_contents`](../tests/utilities.rs) |
| system | 3 | 50 | [`process_snapshot_is_bounded_and_sorted`](../tests/utilities.rs) |
| tabs | 2 | 16 | [`synthetic_order_and_actions`](../src/browser.rs) |
| timers | 1 | 32 | [`freeze_resume_expire_once`](../src/timers.rs) |
| translator | 3 | 32 | [`local_transport_fixture`](../src/translate.rs) |
| ui | 6 | 57 | [`render_and_type_without_display`](../src/desktop.rs) |
| updater | 2 | 18 | [`signed_profile_rechecks_artifact_and_backup`](../src/update.rs) |
| views | 4 | 51 | [`synthetic_people_panel`](../src/people.rs) |
| weather | 3 | 49 | [`weather_encodes_city_and_requests_selected_units`](../tests/online_cli.rs) |
| widgets | 5 | 47 | [`offline_currency_snapshot_is_shared_and_expires`](../tests/utilities.rs) |
| windows | 8 | 73 | [`rounded_edges_tile_without_seams`](../src/windows.rs) |
