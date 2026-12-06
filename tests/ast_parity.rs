//! The lowering against the gem: each `tests/ast_golden/NAME.rb` must dump to
//! `NAME.sexp`, which the gem made (`scripts/regen_ast_golden.sh`): the tree
//! with lines and byte ranges, and the comments each node gets.
//!
//! `tests/ast_golden/departures/` holds the places reek-rs departs from the
//! gem on purpose (docs/accepted-diffs.md); its `.sexp` files are written by
//! hand.

#[path = "../examples/dump_ast.rs"]
#[allow(dead_code)]
mod dump_ast;

use dump_ast::{Mode, dump_source};
use std::path::{Path, PathBuf};

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ast_golden")
}

fn snippets(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rb"))
        .collect();
    out.sort();
    out
}

/// The first line where `expected` and `actual` differ, both sides.
fn first_difference(expected: &str, actual: &str) -> String {
    let mut e = expected.lines();
    let mut a = actual.lines();
    for n in 1.. {
        match (e.next(), a.next()) {
            (None, None) => break,
            (x, y) if x == y => {}
            (x, y) => {
                let (x, y) = (x.unwrap_or("<none>"), y.unwrap_or("<none>"));
                let at = x
                    .bytes()
                    .zip(y.bytes())
                    .position(|(p, q)| p != q)
                    .unwrap_or(x.len().min(y.len()));
                let from = at.saturating_sub(60);
                let clip = |s: &str| {
                    s.get(from..(at + 120).min(s.len()))
                        .unwrap_or(s)
                        .to_string()
                };
                return format!(
                    "line {n}, byte {at}:\n  gem:  …{}\n  rust: …{}",
                    clip(x),
                    clip(y)
                );
            }
        }
    }
    String::new()
}

fn check_dir(dir: &Path) -> (usize, Vec<String>) {
    let files = snippets(dir);
    let mut failures = vec![];
    for rb in &files {
        let name = rb.file_name().unwrap().to_str().unwrap();
        let text = std::fs::read_to_string(rb).unwrap();
        let expected = std::fs::read_to_string(rb.with_extension("sexp"))
            .unwrap_or_else(|_| panic!("{name} has no .sexp: run scripts/regen_ast_golden.sh"));
        let actual = dump_source(&text, name, Mode::Ranges, true);
        if actual != expected {
            failures.push(format!("{name}: {}", first_difference(&expected, &actual)));
        }
    }
    (files.len(), failures)
}

#[test]
fn lowering_matches_the_gem() {
    let (count, failures) = check_dir(&golden_dir());
    assert!(count > 40, "only {count} golden snippets found");
    assert!(
        failures.is_empty(),
        "{} of {count} golden files differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn departures_match_their_hand_written_dumps() {
    let (count, failures) = check_dir(&golden_dir().join("departures"));
    assert!(count > 0, "no departure snippets found");
    assert!(
        failures.is_empty(),
        "{} of {count} departure files differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn every_snippet_has_a_dump_and_the_gem_could_parse_it() {
    for rb in snippets(&golden_dir()) {
        let sexp = std::fs::read_to_string(rb.with_extension("sexp")).unwrap();
        assert!(
            !sexp.starts_with("!! "),
            "the gem cannot parse {}: {sexp}",
            rb.display()
        );
    }
}
