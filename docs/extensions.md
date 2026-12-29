# Local extensions

Silex reads a subset of [Switchblade schema 1](https://github.com/anomalyco/switchblade/blob/v0.1.3/docs/EXTENSIONS.md). Use a local directory containing `switchblade.toml`, or pass the manifest path directly.

```toml
schema = 1
slug = "docs"
title = "Documentation"

[[commands]]
name = "find"
title = "Find documentation"
arg = "Topic"
url = "https://example.org/?q={query}"
```

```sh
silex ext validate ./switchblade.toml
silex ext install ./switchblade.toml
silex ext list
silex ext inspect docs
```

An install copies only the validated manifest, refuses to replace an existing extension and never runs a command. Discovery reads user configuration from `extensions/<slug>/switchblade.toml` (fallback `manifest.toml`) and `providers.d/*.toml`. Extension folders take precedence over provider files with the same slug.

Only fixed-host HTTP(S) URL commands enter launcher search. The command name acts as its keyword. A single named argument, `{arg}` and `{query}` normalize to the launcher's query template. URLs requesting clipboard or selection data and packs marked sensitive stay out of search. Inspect lists command target kinds without printing target values.

The manifest size limit is 1 MiB. Direct program, AppleScript and prompt targets are parsed for inspection only. Additional upstream metadata, app manifests, remote installation and schema 2 require separate support.
