//! `--todo`, end to end. The cases that need a smell are in
//! `tests/smells.rs`.
//!
//! ref: features/todo_list.feature

mod common;

use common::{CLEAN, GREETER, Project};

#[test]
fn no_smells_means_nothing_to_do() {
    // ref: features/todo_list.feature:43
    let p = Project::new("todo-clean");
    p.file("clean.rb", CLEAN);
    let r = p.run(&["--todo", "clean.rb"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stdout, "\nNo smells found - nothing to do, exiting.\n");
    assert_eq!(p.read(".reek.yml"), None);
}

#[test]
fn the_success_code_is_returned_whatever_happens() {
    let p = Project::new("todo-code");
    p.file("clean.rb", CLEAN);
    assert_eq!(
        p.run(&["-t", "--success-exit-code", "5", "clean.rb"]).code,
        5
    );
}

#[test]
fn a_broken_source_aborts_without_writing() {
    // The gem has no error handler here: the error ends the run.
    let p = Project::new("todo-broken");
    p.file("a.rb", GREETER).file("bad.rb", "def x(\n");
    let r = p.run(&["--todo", "a.rb", "bad.rb"]);
    assert_eq!(r.code, 1);
    assert_eq!(r.stdout, "");
    assert!(
        r.stderr
            .contains("Source 'bad.rb' cannot be processed by Reek due to a syntax error"),
        "{}",
        r.stderr
    );
    assert_eq!(p.read(".reek.yml"), None);
}

#[test]
fn shows_the_configuration_path_first() {
    let p = Project::new("todo-config-path");
    p.file("clean.rb", CLEAN);
    let r = p.run(&["--todo", "--show-configuration-path", "clean.rb"]);
    assert_eq!(
        r.stdout,
        "Not using any configuration file.\n\nNo smells found - nothing to do, exiting.\n"
    );
}
