//! Prints the smells `reek-rs` finds in each file, one JSON object per line,
//! in the format of `scripts/smells.rb`, for `scripts/diff_smells.rb`.
//!
//! Usage: `cargo run --release --example smells -- [--all] [--smell Name,...] FILE...`
//! (or `-` to read paths from stdin).

use reek_rs::config::value::{Map, Value as Opt};
use reek_rs::{detectors, examiner};
use serde_json::{Value, json};
use std::io::{BufRead, Write};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let enable_all = args.iter().any(|a| a == "--all");
    args.retain(|a| a != "--all");
    let mut filter = Vec::new();
    if let Some(i) = args.iter().position(|a| a == "--smell") {
        if let Some(list) = args.get(i + 1) {
            filter = list.split(',').map(str::to_string).collect();
        }
        args.drain(i..(i + 2).min(args.len()));
    }
    let paths: Vec<String> = if args == ["-"] {
        std::io::stdin()
            .lock()
            .lines()
            .map_while(Result::ok)
            .collect()
    } else {
        args
    };
    let chosen = detectors::eligible(&filter);
    let mut directive = Map::new();
    if enable_all {
        // UnusedPrivateMethod is the one detector disabled by default.
        let mut on = Map::new();
        on.insert("enabled", Opt::Bool(true));
        directive.insert("UnusedPrivateMethod", Opt::Map(on));
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for path in paths {
        let line = match std::fs::read(&path).map(String::from_utf8) {
            Ok(Ok(text)) => match examiner::examine(&text, &path, &directive, &chosen) {
                Ok(smells) => {
                    let list: Vec<Value> = smells
                        .iter()
                        .map(|s| Value::Object(s.to_hash().into_iter().collect()))
                        .collect();
                    json!({ "path": path, "smells": list })
                }
                Err(e) => json!({ "path": path, "error": e.message }),
            },
            _ => json!({ "path": path, "error": "unreadable" }),
        };
        if writeln!(out, "{line}").is_err() {
            return;
        }
    }
}
