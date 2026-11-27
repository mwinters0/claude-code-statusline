# Status line format

The output is one line, built only from the stdin JSON (no transcript reads,
no network). On the example fixture, with the timestamps moved into the
future:

```
Opus h | Ctx: 15.5k, Tc: 7.0k 🟢 59:54 | 23.5% 2h3m | W:41.2% 3d11h19m
```

## Layout

The line is up to four groups joined by `␣|␣`. A group with nothing to show
is dropped together with its separator; empty or malformed input prints an
empty line.

| Group | Content | Source |
|-------|---------|--------|
| model | `Opus h` | `model.display_name`, else `model.id`, with a trailing ` (…)` removed; then a space and the effort marker from `effort.level` |
| context | `Ctx: 15.5k, Tc: 7.0k 🟢 59:54` | `context_window`, `prompt_cache` |
| 5-hour | `23.5% 2h3m` | `rate_limits.five_hour` |
| 7-day | `W:41.2% 3d11h19m` | `rate_limits.seven_day` |

Colours are 256-colour foreground (`ESC[38;5;Nm` … `ESC[39m`); separators,
spaces and `, ` are uncoloured.

| Piece | Colour |
|-------|--------|
| model name and effort marker | 59 |
| labels `Ctx: `, `Tc: `, `W:` | 242 |
| context tokens | 172 |
| cached tokens | 31 |
| cache timer, usage percentages | 179 |
| reset countdowns | 31 |

## Values

**Effort marker.** `effort.level` maps to one character: `low` → `l`,
`medium` → `m`, `high` → `h`, `xhigh` → `E`, `max` → `!`. When `effort` is
absent (models without the effort parameter) or the level is unknown, the
marker and its space are omitted.

**Ctx.** Tokens in context from the last request:
`input_tokens + cache_creation_input_tokens + cache_read_input_tokens` of
`context_window.current_usage` (a bare number there, from older Claude Code
versions, is used as is). Without `current_usage`:
`used_percentage / 100 * context_window_size`. Otherwise omitted.

**Tc.** Cached tokens of the last request:
`cache_creation_input_tokens + cache_read_input_tokens` of
`context_window.current_usage`. Omitted without an object `current_usage`.

Tokens: `n >= 999_950` → `1.6M`; `n >= 1000` → `15.5k` (always one decimal);
else the integer.

**Cache timer.** From `prompt_cache`, which Claude Code adds after the first
API response; omitted before that. If `warm` is false, `expires_at` is null,
or `expires_at <= now`, it shows `❄️ COLD`. Otherwise
`remaining = expires_at - now` is shown as `M:SS` (minutes unbounded) with a
glyph chosen by `remaining / ttl` (`ttl` parsed from `"5m"`/`"1h"`, default
1 h): `> 0.5` 🟢, `> 0.2` 🟡, else 🔴. Claude Code re-runs the command when
`expires_at` passes, and `refreshInterval` keeps the countdown moving.

**Usage.** `rate_limits.<window>.used_percentage`, clamped to 0–100, one
decimal (`23.5%`); the 7-day value trims a trailing `.0` (`41%`). The group is
omitted without a percentage (for example, API-key sessions have no
`rate_limits`).

**Reset countdown.** `resets_at - now`, clamped to 0 and the window length,
floored to minutes and written compactly with zero parts left out: `2h3m`,
`26h` for the 5-hour window, `3d11h19m` for the 7-day window, `0m` when nothing
is left. Omitted without `resets_at`.

## Differences from ccstatusline 2.2.29

This program replaced `bunx ccstatusline@2.2.29` and deliberately differs:

- Plain spaces instead of U+00A0, and no leading `ESC[0m`.
- The model name is followed by an effort marker.
- `Tc` was the session's cumulative cache tokens, summed from the whole
  transcript on every refresh. It is now the last request's cache tokens.
- The cache timer scanned the transcript tail and assumed a fixed TTL; it now
  uses `prompt_cache`, so there is no `🔥 HOT` (turn in progress) state.
- Missing rate limits hide the group instead of querying the usage API or
  showing a loading message.
