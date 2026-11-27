# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Purpose

A small Rust binary used as the Claude Code `statusLine` command. It reads the
status line JSON from stdin and prints one formatted line to stdout. It
replaced `bunx ccstatusline@2.2.29` with a fixed, hard-coded layout; there is
deliberately no configuration file, TUI, or widget system.

All logic is in `src/lib.rs` (`Input` serde types and `render(&Input, now)`);
`src/main.rs` only does stdin/stdout and the clock.

## Installation

The release binary is installed to `~/.local/bin/claude-statusline`, and the
user's global `~/.claude/settings.json` points at it:

```json
"statusLine": {
  "type": "command",
  "command": "~/.local/bin/claude-statusline",
  "padding": 0,
  "refreshInterval": 10
}
```

After changing the code, reinstall so the live status line picks it up:

```sh
cargo build --release && install -m755 target/release/claude-statusline ~/.local/bin/
```

## Reference material (`docs/`)

- `docs/format.md` — the spec: groups, colours, how each value is derived,
  and how it intentionally differs from ccstatusline. Keep it in sync with
  `src/lib.rs`.
- `docs/statusline.md` — upstream Claude Code status line docs
  (from `https://code.claude.com/docs/en/statusline.md`). Upstream publishes
  no formal JSON Schema, only the example object.
- `docs/statusline-input.example.json` — the "Full JSON schema" example
  extracted from that page; the tests use it as a fixture.

To refresh the upstream docs:

```sh
curl -sSL https://code.claude.com/docs/en/statusline.md -o docs/statusline.md
awk '/\[accordion\] Full JSON schema/{f=1;next} f && /^> ```json/{g=1;next} g && /^> ```/{exit} g{sub(/^> ?/,"");print}' \
  docs/statusline.md > docs/statusline-input.example.json
```

## Toolchain and commands

Rust stable is pinned through `mise.toml`; run cargo through mise
(`mise exec -- cargo …`) if it is not already on `PATH`.

```sh
cargo test
cargo test cache_states      # single test
cargo clippy --all-targets
cargo fmt
cargo run -q < docs/statusline-input.example.json | cat -v
```

## Constraints

- Runs on every status line refresh, so startup must be fast: no async
  runtime, no network, no transcript reads.
- Every field in the stdin JSON may be absent or null; parse into `Option`s
  and drop a segment rather than fail. On malformed input print nothing; never
  print errors to stdout.
- Time-dependent output (cache timer, reset countdowns) takes `now` as a
  parameter so tests are deterministic.
