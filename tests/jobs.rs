//! The parallel examination must not change a single byte.
//!
//! Sources are examined on the rayon pool, so they finish in any order.
//! Every report, progress mark and error message must still come out in the
//! order the source locator found the files. `RAYON_NUM_THREADS` sets the
//! pool size; one thread is the sequential run.

mod common;

use common::{CLEAN, GREETER, Project, TWICE};

/// Enough sources that the pool hands work to several threads, smelly,
/// clean and broken ones interleaved across nested directories.
fn project(name: &str) -> Project {
    let p = Project::new(name);
    for i in 0..150 {
        let dir = format!("lib/d{}", i % 7);
        let (name, content) = match i % 5 {
            0 => (format!("{dir}/greeter_{i:03}.rb"), GREETER),
            1 => (format!("{dir}/twice_{i:03}.rb"), TWICE),
            2 => (format!("{dir}/broken_{i:03}.rb"), "def x(\n"),
            _ => (format!("{dir}/clean_{i:03}.rb"), CLEAN),
        };
        p.file(&name, content);
    }
    p
}

fn run(p: &Project, args: &[&str], threads: Option<&str>) -> (i32, String, String) {
    let r = match threads {
        Some(n) => p.run_env(args, "RAYON_NUM_THREADS", n),
        None => p.run(args),
    };
    (r.code, r.stdout, r.stderr)
}

#[test]
fn every_format_is_byte_identical_at_every_thread_count() {
    let p = project("jobs-identical");
    let text = ["--smell", "TooManyStatements", "-V", "-P", "--color", "lib"];
    let sorted = [
        "--smell",
        "TooManyStatements",
        "--sort-by",
        "smelliness",
        "-V",
        "lib",
    ];
    let todo = [
        "--smell",
        "TooManyStatements",
        "--todo",
        "lib/d3/clean_003.rb",
        "lib/d1/clean_008.rb",
    ];
    let mut runs: Vec<Vec<&str>> = vec![text.to_vec(), sorted.to_vec(), todo.to_vec()];
    for format in ["json", "yaml", "xml", "github", "html"] {
        runs.push(vec!["--smell", "TooManyStatements", "-f", format, "lib"]);
    }
    for args in &runs {
        let single = run(&p, args, Some("1"));
        // GitHub's report is empty until there are smells; the errors are not.
        assert!(
            !(single.1.is_empty() && single.2.is_empty()),
            "{args:?} printed nothing"
        );
        for threads in [Some("2"), Some("8"), Some("16"), None] {
            let parallel = run(&p, args, threads);
            assert_eq!(parallel, single, "{args:?} differs at {threads:?} threads");
        }
    }
}

#[test]
fn sources_are_reported_in_the_order_they_were_found() {
    let p = project("jobs-order");
    let (_, stdout, stderr) = run(
        &p,
        &["-V", "--smell", "TooManyStatements", "lib"],
        Some("16"),
    );
    let headings: Vec<&str> = stdout
        .lines()
        .filter_map(|l| l.split_once(" -- ").map(|(origin, _)| origin))
        .collect();
    assert_eq!(headings.len(), 150);
    let mut found = headings.clone();
    found.sort_unstable();
    assert_eq!(
        headings, found,
        "the locator's order is depth first, sorted"
    );
    let broken: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("cannot be processed"))
        .collect();
    assert_eq!(broken.len(), 30);
    let mut ordered = broken.clone();
    ordered.sort_unstable();
    assert_eq!(broken, ordered, "errors come out in source order");
}
