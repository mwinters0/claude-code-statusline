use std::io::{Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let mut buf = String::new();
    if std::io::stdin().read_to_string(&mut buf).is_err() {
        return;
    }
    // On malformed input print nothing rather than an error in the status line.
    let Ok(input) = serde_json::from_str::<claude_statusline::Input>(&buf) else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let line = claude_statusline::render(&input, now);
    let _ = writeln!(std::io::stdout().lock(), "{line}");
}
