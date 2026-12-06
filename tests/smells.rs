//! Reports of smelly sources, end to end. Every expected output here is
//! the gem's (`bundle exec bin/reek` on the same files), limited to
//! `TooManyStatements` so it stays the same as more detectors are ported.

mod common;

use common::{CLEAN, GREETER, GREETER_LINK, Project, TWICE};

fn project(name: &str) -> Project {
    let p = Project::new(name);
    p.file("lib/greeter.rb", GREETER)
        .file("lib/clean.rb", CLEAN);
    p
}

#[test]

fn text_report() {
    let p = project("smelly-text");
    let r = p.run(&["--smell", "TooManyStatements", "lib/greeter.rb"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        format!(
            "lib/greeter.rb -- 1 warning:\n  [4]:TooManyStatements: Greeter#greet has approx 6 statements [{GREETER_LINK}]\n"
        )
    );
    assert_eq!(r.stderr, "");
}

#[test]

fn exit_code_and_plain_warnings() {
    // ref: features/command_line_interface/options.feature:16
    let p = project("smelly-exit");
    let r = p.run(&[
        "--smell",
        "TooManyStatements",
        "--failure-exit-code",
        "7",
        "--no-documentation",
        "--no-line-numbers",
        "lib/greeter.rb",
    ]);
    assert_eq!(r.code, 7);
    assert_eq!(
        r.stdout,
        "lib/greeter.rb -- 1 warning:\n  TooManyStatements: Greeter#greet has approx 6 statements\n"
    );
}

#[test]

fn progress_marks_the_smelly_source() {
    // ref: features/command_line_interface/show_progress.feature:9
    let p = project("smelly-progress");
    let r = p.run(&["--smell", "TooManyStatements", "-P", "lib"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        format!(
            "Inspecting 2 file(s):\n.S\n\nlib/greeter.rb -- 1 warning:\n  [4]:TooManyStatements: Greeter#greet has approx 6 statements [{GREETER_LINK}]\n1 total warning\n"
        )
    );
}

#[test]

fn colored_single_line_report() {
    let p = project("smelly-color");
    let r = p.run(&["--smell", "TooManyStatements", "--color", "-P", "-s", "lib"]);
    assert_eq!(
        r.stdout,
        format!(
            "Inspecting 2 file(s):\n\x1b[32m.\x1b[0m\x1b[31mS\x1b[0m\n\n\
             \x1b[36mlib/greeter.rb -- \x1b[0m\x1b[33m1 warning\x1b[0m:\n\
             \x20 lib/greeter.rb:4: TooManyStatements: Greeter#greet has approx 6 statements [{GREETER_LINK}]\n\
             \x1b[31m1 total warning\n\x1b[0m"
        )
    );
}

#[test]

fn piped_smelly_source() {
    let p = Project::new("smelly-stdin");
    let r = p.pipe(GREETER, &["--smell", "TooManyStatements"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        format!(
            "STDIN -- 1 warning:\n  [4]:TooManyStatements: Greeter#greet has approx 6 statements [{GREETER_LINK}]\n"
        )
    );
}

#[test]

fn sorting_by_smelliness() {
    // ref: features/reports/reports.feature:47
    let p = project("smelly-sort");
    p.file("lib/twice.rb", TWICE);
    let first =
        format!("  [4]:TooManyStatements: Twice#first has approx 6 statements [{GREETER_LINK}]\n");
    let second = format!(
        "  [14]:TooManyStatements: Twice#second has approx 7 statements [{GREETER_LINK}]\n"
    );
    let greet = format!(
        "  [4]:TooManyStatements: Greeter#greet has approx 6 statements [{GREETER_LINK}]\n"
    );
    let sorted = p.run(&[
        "--smell",
        "TooManyStatements",
        "--sort-by",
        "smelliness",
        "-V",
        "lib",
    ]);
    assert_eq!(sorted.code, 2);
    assert_eq!(
        sorted.stdout,
        format!(
            "lib/twice.rb -- 2 warnings:\n{first}{second}lib/greeter.rb -- 1 warning:\n{greet}lib/clean.rb -- 0 warnings\n3 total warnings\n"
        )
    );
    let unsorted = p.run(&["--smell", "TooManyStatements", "-V", "lib"]);
    assert_eq!(
        unsorted.stdout,
        format!(
            "lib/clean.rb -- 0 warnings\nlib/greeter.rb -- 1 warning:\n{greet}lib/twice.rb -- 2 warnings:\n{first}{second}3 total warnings\n"
        )
    );
}

#[test]

fn json_report() {
    let p = project("smelly-json");
    let r = p.run(&[
        "--smell",
        "TooManyStatements",
        "-f",
        "json",
        "lib/greeter.rb",
    ]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        format!(
            r#"[{{"context":"Greeter#greet","lines":[4],"message":"has approx 6 statements","smell_type":"TooManyStatements","source":"lib/greeter.rb","count":6,"documentation_link":"{GREETER_LINK}"}}]"#
        )
    );
}

#[test]

fn yaml_report() {
    let p = project("smelly-yaml");
    let r = p.run(&[
        "--smell",
        "TooManyStatements",
        "-f",
        "yaml",
        "lib/greeter.rb",
    ]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        format!(
            "---\n- context: Greeter#greet\n  lines:\n  - 4\n  message: has approx 6 statements\n  smell_type: TooManyStatements\n  source: lib/greeter.rb\n  count: 6\n  documentation_link: {GREETER_LINK}\n"
        )
    );
}

#[test]

fn xml_report() {
    let p = project("smelly-xml");
    let r = p.run(&[
        "--smell",
        "TooManyStatements",
        "-f",
        "xml",
        "lib/greeter.rb",
    ]);
    assert_eq!(r.code, 2);
    let real = std::fs::canonicalize(p.root.join("lib/greeter.rb")).unwrap();
    assert_eq!(
        r.stdout,
        format!(
            "<?xml version='1.0'?>\n<checkstyle>\n  <file name='{}'>\n    <error column='0' line='4' message='has approx 6 statements' severity='warning' source='TooManyStatements'/>\n  </file>\n</checkstyle>\n",
            real.display()
        )
    );
}

#[test]

fn github_report() {
    let p = project("smelly-github");
    let r = p.run(&[
        "--smell",
        "TooManyStatements",
        "-f",
        "github",
        "lib/greeter.rb",
    ]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.stdout,
        "::warning file=lib/greeter.rb,line=4::TooManyStatements: Greeter#greet has approx 6 statements\n"
    );
}

#[test]

fn html_report() {
    // tests/fixtures/greeter.html is the gem's page for the same file.
    let p = project("smelly-html");
    let r = p.run(&[
        "--smell",
        "TooManyStatements",
        "-f",
        "html",
        "lib/greeter.rb",
    ]);
    assert_eq!(r.code, 2);
    assert_eq!(r.stdout, include_str!("fixtures/greeter.html"));
}

#[test]

fn todo_writes_the_gems_file() {
    // ref: features/todo_list.feature:8
    let p = project("smelly-todo");
    p.file("lib/twice.rb", TWICE);
    let r = p.run(&["--todo", "--smell", "TooManyStatements", "lib"]);
    assert_eq!(r.code, 0);
    assert_eq!(
        r.stdout,
        "\n'.reek.yml' generated! You can now use this as a starting point.\n"
    );
    assert_eq!(
        p.read(".reek.yml").unwrap(),
        "# Auto generated by Reeks --todo flag\n---\ndetectors:\n  TooManyStatements:\n    exclude:\n    - initialize\n    - Greeter#greet\n    - Twice#first\n    - Twice#second\n"
    );
    // ref: features/todo_list.feature:50 — an existing file is kept.
    let again = p.run(&["--todo", "--smell", "TooManyStatements", "lib"]);
    assert_eq!(
        (again.code, again.stdout.as_str()),
        (0, "\nExisting '.reek.yml' detected - aborting.\n")
    );
}

/// Also needs `.reek.yml` loading (`config::AppConfiguration`).
#[test]

fn the_todo_file_silences_what_it_lists() {
    // ref: features/todo_list.feature:34
    let p = project("smelly-todo-rerun");
    assert_eq!(
        p.run(&["--todo", "--smell", "TooManyStatements", "lib"])
            .code,
        0
    );
    let r = p.run(&["--smell", "TooManyStatements", "lib"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "0 total warnings\n"));
}
