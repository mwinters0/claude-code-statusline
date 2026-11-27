# claude-statusline

A status line command for [Claude Code](https://code.claude.com).  Uses
Ansi256 colors that fit the gruvbox dark theme.

```
Opus 5.5 h | Ctx: 15.5k, Tc: 7.0k 🟢 59:54 | 23.5% 2h3m | W:41.2% 3d11h19m
```

## Install

```sh
cargo install --git https://github.com/mwinters0/claude-code-statusline --root ~/.local
```

This puts the binary at `~/.local/bin/claude-statusline`.

Here's a one-liner to configure it globally with `jq`:

```sh
f=~/.claude/settings.json; mkdir -p "$(dirname "$f")" && t=$(mktemp) && { [ -s "$f" ] && cat "$f" || echo '{}'; } | jq '.statusLine = {type: "command", command: "~/.local/bin/claude-statusline", padding: 0, refreshInterval: 10}' > "$t" && cat "$t" > "$f"; rm -f "$t"
```
