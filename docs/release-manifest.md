# Release metadata

Silex reads Anomaly Release Protocol v1 desktop manifests in memory.
The reference is [Switchblade v0.1.3](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/updater/release_protocol.blood).
The parser handles the validation and direct-install selection portion
of that protocol. Callers supply the expected app, channel and target
independently. Silex staging always expects the app `silex`.

## Validation

| Field | Accepted input |
| --- | --- |
| Identity | Integer schema 1, artifact `desktop`, exact app and channel. Names start with a lowercase ASCII letter and contain lowercase letters, digits and hyphens, up to 32 bytes. |
| Sequence | JSON integer from 1 through 9,007,199,254,740,991. Strings, fractions and exponent notation are rejected. |
| Publication | `published_at` is a string up to 2,048 bytes. The protocol does not use it for ordering. |
| Version | SemVer up to 128 bytes with optional prerelease and no build metadata. Numeric identifiers fit the same safe integer range, including zero, without leading zeros. |
| Rollout | Integer `rollout_percent` from 0 through 100. Optional `required` is a Boolean and defaults to false. |
| Artifacts | At most 64 named targets. Each needs a lowercase SHA-256 digest, an integer byte count from zero through 8 GiB and an exact digest-bound path. |
| Distributions | At most 32 distinct kinds. Managed package fields, versions and command strings are validated and discarded. The parser never runs a command. |
| Optional metadata | Release notes use HTTPS. Signature aliases at the root and in the release must agree. Each target has its own independent aliases. |

Target names have one to four hyphen-separated components using
lowercase ASCII letters and digits. Underscores are allowed after
the first component. The full name is limited to 64 bytes.

A target path has the form `/release/<app>/files/<sha256>/<filename>`.
The filename starts with an ASCII letter or digit and can also contain
dots, underscores, plus signs and hyphens. It is limited to 200 bytes.
Encoded separators, absolute URLs, traversal, query strings and fragments
are rejected. The path is metadata only. No request is made.

All targets are validated, even when a different target is selected.
A direct install chooses by exact target name. Managed distributions
cannot substitute for a missing direct artifact. Both an empty distribution
list and a list without the direct entry are valid.

## Input integrity

After parsing valid JSON, Silex compares the number of unquoted colons
in the original bytes with the number of object members in the decoded
tree. Every syntactic object member has one colon. Repeating any key
causes the decoder to drop a member, including when one spelling uses
a Unicode escape. This also rejects duplicates inside extension fields
and nested arrays. Server values never appear in validation errors.

The fields `signature` and `ed25519_sig` accept matching strings of
up to 256 bytes. These checks cover structure only. A parsed record
does not establish authenticity. The [offline staging command](updates.md)
verifies detached OpenSSH signatures on the exact manifest and artifact
bytes. This differs from the upstream embedded signature format.
The command also imposes a 1 MiB metadata limit and a file size of
1 byte through 512 MiB.

## Tests

Use Ohm's Cargo executable to run `cargo test --locked --lib update::manifest`.
The cases cover identity mismatches, malformed unselected targets,
decoded duplicates, bounds, paths and signature conflicts.
