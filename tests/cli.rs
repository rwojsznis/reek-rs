//! The command line, end to end: flags, sources, exit codes and the reports
//! of sources without smells. The smelly cases are in `tests/smells.rs`.

mod common;

use common::{CLEAN, Project, run};

#[test]
fn help_lays_out_the_gems_sections() {
    // ref: features/command_line_interface/options.feature:26
    for flag in ["--help", "-h", "--he"] {
        let r = run(&[flag]);
        assert_eq!(r.code, 0, "{flag}");
        assert!(r.stdout.starts_with(
            "Usage: reek-rs [options] [files]\n\nExamples:\n\nreek-rs lib/*.rb\nreek-rs -s lib\ncat my_class.rb | reek-rs\n"
        ), "{flag}: {}", r.stdout);
        for section in [
            "\nConfiguration:\n",
            "\nGenerate a todo list:\n",
            "\nReport format:\n",
            "\nText format options:\n",
            "\nExit codes:\n",
            "\nUtility options:\n",
        ] {
            assert!(r.stdout.contains(section), "{flag} lacks {section:?}");
        }
        assert!(
            r.stdout
                .ends_with("    -v, --version                    Show version\n")
        );
        assert_eq!(r.stderr, "");
    }
}

#[test]
fn version_names_the_binary() {
    // ref: features/command_line_interface/options.feature:11
    let expected = format!(
        "reek-rs {}\n",
        option_env!("REEK_RS_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
    );
    for flag in ["--version", "-v"] {
        let r = run(&[flag]);
        assert_eq!((r.code, r.stdout.as_str()), (0, expected.as_str()));
    }
}

#[test]
fn list_names_every_detector() {
    // ref: features/command_line_interface/options.feature:83
    let r = run(&["--list"]);
    assert_eq!(r.code, 0);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(
        lines[..3],
        ["All available smell detectors:", "", "Attribute"]
    );
    assert_eq!(lines[2..31].len(), 29);
    assert!(
        lines[2..31].windows(2).all(|w| w[0] < w[1]),
        "sorted: {lines:?}"
    );
    assert_eq!(
        lines[31..],
        [
            "",
            "Check out https://github.com/troessner/reek/blob/v6.6.0/docs/Code-Smells.md for a details on each detector"
        ]
    );
}

#[test]
fn a_bad_option_is_an_error() {
    // ref: features/command_line_interface/options.feature:6
    let r = run(&["--no-such-option"]);
    assert_eq!(r.code, 1);
    assert_eq!(r.stderr, "Error: invalid option: --no-such-option\n");
    assert_eq!(r.stdout, "");
    // ref: spec/reek/cli/application_spec.rb:8
    assert_eq!(run(&["--foo"]).code, 1);
}

#[test]
fn bad_option_values_are_errors() {
    for (args, message) in [
        (
            &["-f", "foo"][..],
            "Error: invalid argument: --format foo\n",
        ),
        (
            &["--sort-by", "x"][..],
            "Error: invalid argument: --sort-by x\n",
        ),
        (
            &["--success-exit-code", "abc"][..],
            "Error: invalid argument: --success-exit-code abc\n",
        ),
        (&["-c"][..], "Error: missing argument: --config\n"),
        (&["--no"][..], "Error: ambiguous option: --no\n"),
    ] {
        let r = run(args);
        assert_eq!((r.code, r.stderr.as_str()), (1, message), "{args:?}");
        assert_eq!(r.stdout, "", "{args:?}");
    }
}

#[test]
fn a_missing_file_is_reported_and_skipped() {
    let p = Project::new("missing");
    p.file("clean.rb", CLEAN);
    let r = p.run(&["-V", "nonexistent.rb", "clean.rb"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "Error: No such file - nonexistent.rb\n");
    assert_eq!(r.stdout, "clean.rb -- 0 warnings\n");
}

#[test]
fn clean_sources_exit_with_the_success_code() {
    // ref: features/command_line_interface/options.feature:21
    let p = Project::new("success");
    p.file("clean.rb", CLEAN);
    let r = p.run(&["clean.rb"]);
    assert_eq!((r.code, r.stdout.as_str(), r.stderr.as_str()), (0, "", ""));
    assert_eq!(p.run(&["clean.rb", "--success-exit-code", "42"]).code, 42);
    // The OS keeps 8 bits, as with Ruby's `exit`.
    assert_eq!(p.run(&["clean.rb", "--success-exit-code", "300"]).code, 44);
    assert_eq!(p.run(&["clean.rb", "--success-exit-code=0x10"]).code, 16);
}

#[test]
fn several_sources_end_with_a_total() {
    // ref: features/command_line_interface/smells_count.feature:30,
    // features/reports/reports.feature:68
    let p = Project::new("total");
    p.file("clean/clean_one.rb", CLEAN)
        .file("clean/clean_two.rb", CLEAN);
    let r = p.run(&["clean"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "0 total warnings\n"));
}

#[test]
fn empty_headings() {
    // ref: features/reports/reports.feature:77..105
    let p = Project::new("headings");
    p.file("clean/clean_one.rb", CLEAN)
        .file("clean/clean_two.rb", CLEAN);
    let verbose =
        "clean/clean_one.rb -- 0 warnings\nclean/clean_two.rb -- 0 warnings\n0 total warnings\n";
    for args in [&["--empty-headings", "clean"][..], &["-V", "clean"]] {
        assert_eq!(p.run(args).stdout, verbose, "{args:?}");
    }
    for args in [
        &["--no-empty-headings", "clean"][..],
        &["-V", "--no-empty-headings", "clean"],
    ] {
        assert_eq!(p.run(args).stdout, "0 total warnings\n", "{args:?}");
    }
    // ref: features/reports/reports.feature:165 — no extra slashes.
    assert_eq!(p.run(&["-V", "clean/"]).stdout, verbose);
}

#[test]
fn piped_source_is_read_when_no_paths_are_given() {
    // ref: features/command_line_interface/stdin.feature
    let p = Project::new("stdin");
    p.file("clean.rb", CLEAN);
    let r = p.pipe(
        "def simple() @fred = 3 end",
        &["--smell", "TooManyStatements"],
    );
    assert_eq!((r.code, r.stdout.as_str()), (0, ""));
    assert_eq!(p.pipe("", &[]).stdout, "");
    assert_eq!(p.pipe("", &["-V"]).stdout, "STDIN -- 0 warnings\n");
    // Standard input wins over the working directory whenever it is not a
    // terminal, closed included. ref: spec/reek/cli/application_spec.rb:36
    assert_eq!(p.run(&["-V"]).stdout, "STDIN -- 0 warnings\n");
}

#[test]
fn stdin_filename_names_the_piped_source() {
    // ref: spec/reek/cli/application_spec.rb:47
    let p = Project::new("stdin-filename");
    let r = p.pipe(
        CLEAN,
        &[
            "-V",
            "--stdin-filename",
            "web_app/app/controllers/users_controller",
        ],
    );
    assert_eq!(
        r.stdout,
        "web_app/app/controllers/users_controller -- 0 warnings\n"
    );
    // Ignored when paths are given.
    p.file("a.rb", CLEAN);
    assert_eq!(
        p.run(&["-V", "--stdin-filename", "x.rb", "a.rb"]).stdout,
        "a.rb -- 0 warnings\n"
    );
}

#[test]
fn a_piped_syntax_error_is_reported_and_ignored() {
    // ref: features/command_line_interface/stdin.feature:39
    let p = Project::new("stdin-syntax");
    let r = p.pipe("= invalid syntax =", &[]);
    assert_eq!((r.code, r.stdout.as_str()), (0, ""));
    assert!(
        r.stderr
            .contains("Source 'STDIN' cannot be processed by Reek due to a syntax error"),
        "{}",
        r.stderr
    );
}

#[test]
fn piped_input_turns_progress_off_unless_headings_are_on() {
    // ref: application.rb#disable_progress_output_unless_verbose
    let p = Project::new("stdin-progress");
    assert_eq!(p.pipe(CLEAN, &["-P"]).stdout, "");
    assert_eq!(
        p.pipe(CLEAN, &["-P", "-V"]).stdout,
        "Inspecting 1 file(s):\n.\n\nSTDIN -- 0 warnings\n"
    );
}

#[test]
fn a_broken_source_is_reported_and_the_rest_examined() {
    let p = Project::new("syntax");
    p.file("a_bad.rb", "def x(\n").file("b_clean.rb", CLEAN);
    let r = p.run(&["-V", "."]);
    assert_eq!(r.code, 0);
    assert!(
        r.stderr
            .contains("Source 'a_bad.rb' cannot be processed by Reek due to a syntax error"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.ends_with('\n'), "{:?}", r.stderr);
    // The broken source still has its heading, with no smells.
    assert!(
        r.stdout.contains("a_bad.rb -- 0 warnings\n"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("b_clean.rb -- 0 warnings\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.ends_with("0 total warnings\n"));
}

#[test]
fn a_source_that_is_not_utf8_is_an_encoding_error() {
    // ref: lib/reek/errors/encoding_error.rb
    let p = Project::new("encoding");
    p.bytes(
        "enc.rb",
        b"# c\nclass Foo\n  def bar\n    \"\xff\xfe\"\n  end\nend\n",
    );
    let r = p.run(&["enc.rb"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, ""));
    assert!(
        r.stderr
            .contains("Source 'enc.rb' cannot be processed by Reek due to an encoding error"),
        "{}",
        r.stderr
    );
}

#[test]
fn utf8_sources_need_no_utf8_locale() {
    // ref: features/locales.feature
    let p = Project::new("locale");
    p.file("konnichiwa.rb", "puts 'こんにちは世界'\n");
    for lang in ["en_US.utf8", "POSIX"] {
        let r = p.run_env(&["-V", "konnichiwa.rb"], "LANG", lang);
        assert_eq!(
            (r.code, r.stdout.as_str(), r.stderr.as_str()),
            (0, "konnichiwa.rb -- 0 warnings\n", "")
        );
    }
}

#[test]
fn dot_lists_the_working_directory_without_a_prefix() {
    // ref: spec/reek/source/source_locator_spec.rb:144
    let p = Project::new("dot");
    p.file("lib/a.rb", CLEAN)
        .file("lib/sub/b.rb", CLEAN)
        .file(".hidden/c.rb", CLEAN)
        .file("notes.txt", "x");
    let r = p.run(&["-V", "."]);
    assert_eq!(
        r.stdout,
        "lib/a.rb -- 0 warnings\nlib/sub/b.rb -- 0 warnings\n0 total warnings\n"
    );
    assert_eq!(p.run(&["-V", "./"]).stdout, r.stdout);
    // Any other spelling is kept.
    assert_eq!(
        p.run(&["-V", "./lib"]).stdout,
        "./lib/a.rb -- 0 warnings\n./lib/sub/b.rb -- 0 warnings\n0 total warnings\n"
    );
}

#[test]
fn a_named_file_that_is_not_rb_is_skipped() {
    let p = Project::new("explicit");
    p.file("script", CLEAN).file("a.rb", CLEAN);
    // One source, so no total line.
    assert_eq!(
        p.run(&["-V", "script", "a.rb"]).stdout,
        "a.rb -- 0 warnings\n"
    );
}

#[test]
fn progress_dots() {
    // ref: features/command_line_interface/show_progress.feature
    let p = Project::new("progress");
    p.file("clean/a.rb", CLEAN).file("clean/b.rb", CLEAN);
    assert_eq!(
        p.run(&["--progress", "clean"]).stdout,
        "Inspecting 2 file(s):\n..\n\n0 total warnings\n"
    );
    assert_eq!(
        p.run(&["-P", "--color", "clean"]).stdout,
        "Inspecting 2 file(s):\n\x1b[32m.\x1b[0m\x1b[32m.\x1b[0m\n\n\x1b[32m0 total warnings\n\x1b[0m"
    );
    // Off by default when stdout is not a terminal.
    assert_eq!(p.run(&["clean"]).stdout, "0 total warnings\n");
    assert_eq!(
        p.run(&["-P", "--no-progress", "clean"]).stdout,
        "0 total warnings\n"
    );
}

#[test]
fn color_is_off_unless_asked_for_off_a_terminal() {
    // ref: spec/reek/cli/options_spec.rb:18
    let p = Project::new("color");
    p.file("a.rb", CLEAN);
    assert_eq!(p.run(&["-V", "a.rb"]).stdout, "a.rb -- 0 warnings\n");
    assert_eq!(
        p.run(&["-V", "--color", "a.rb"]).stdout,
        "\x1b[36ma.rb -- \x1b[0m\x1b[33m0 warning\x1b[0m\x1b[33ms\x1b[0m\n"
    );
    assert_eq!(
        p.run(&["-V", "--color", "--no-color", "a.rb"]).stdout,
        "a.rb -- 0 warnings\n"
    );
}

#[test]
fn every_format_reports_no_smells() {
    // ref: features/reports/json.feature:5, yaml.feature:5,
    // spec/reek/report/xml_report_spec.rb:10, github_report_spec.rb:20
    let p = Project::new("formats");
    p.file("clean/a.rb", CLEAN).file("clean/b.rb", CLEAN);
    for (format, expected) in [
        ("json", "[]"),
        ("yaml", "--- []\n"),
        ("xml", "<?xml version='1.0'?>\n<checkstyle/>\n"),
        ("github", ""),
        ("j", "[]"),
        ("y", "--- []\n"),
    ] {
        let r = p.run(&["-P", "--format", format, "clean"]);
        assert_eq!((r.code, r.stdout.as_str()), (0, expected), "-f {format}");
    }
    // Progress is a text-report thing.
    assert_eq!(p.run(&["-P", "-fjson", "clean"]).stdout, "[]");
}

#[test]
fn the_html_report_is_the_gems_page() {
    // tests/fixtures/clean.html is the gem's `reek -f html` of a clean file.
    let p = Project::new("html");
    p.file("lib/clean.rb", "# Clean.\nclass Clean\nend\n");
    let r = p.run(&["--smell", "TooManyStatements", "-f", "html", "lib/clean.rb"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stdout, include_str!("fixtures/clean.html"));
}

#[test]
fn an_unknown_smell_finds_nothing() {
    let p = Project::new("unknown-smell");
    p.file("a.rb", CLEAN);
    let r = p.run(&["--smell", "NoSuchSmell", "-V", "a.rb"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "a.rb -- 0 warnings\n"));
}

#[test]
fn flags_may_be_abbreviated_and_follow_paths() {
    let p = Project::new("abbrev");
    p.file("a.rb", CLEAN);
    assert_eq!(p.run(&["a.rb", "--empty"]).stdout, "a.rb -- 0 warnings\n");
    assert_eq!(
        p.run(&["a.rb", "--sort-by", "n", "-V"]).stdout,
        "a.rb -- 0 warnings\n"
    );
    assert_eq!(p.run(&["--form", "json", "a.rb"]).stdout, "[]");
}

#[test]
fn show_configuration_path() {
    // ref: spec/reek/cli/application_spec.rb:139
    let p = Project::new("config-path");
    p.file("a.rb", CLEAN).file("config.reek", "--- {}\n");
    let r = p.run(&["--show-configuration-path", "-V", "a.rb"]);
    assert_eq!(
        r.stdout,
        "Not using any configuration file.\na.rb -- 0 warnings\n"
    );
    let r = p.run(&["--show-configuration-path", "-c", "config.reek", "a.rb"]);
    assert_eq!(r.stdout, "Using 'config.reek' as configuration file.\n");
    let absolute = p.root.join("config.reek");
    let r = p.run(&[
        "--show-configuration-path",
        "-c",
        absolute.to_str().unwrap(),
        "a.rb",
    ]);
    assert_eq!(r.stdout, "Using 'config.reek' as configuration file.\n");
    assert_eq!(p.run(&["--no-show-configuration-path", "a.rb"]).stdout, "");
}

/// A deeply nested literal must not overflow the stack when it is the only
/// source: rayon then runs the work on the calling thread, not on the pool.
/// The gem copes with 2,000 levels (it fails at 3,000).
#[test]
fn a_single_deeply_nested_source_is_examined() {
    let depth = 2_000;
    let src = format!("x = {}1{}\n", "[".repeat(depth), "]".repeat(depth));
    let p = Project::new("deep");
    p.file("deep.rb", &src);
    let r = p.run(&["deep.rb"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = p.pipe(&src, &[]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// Output that cannot be written (a full disk) is the tool failing, not a
/// result: exit 1 and one message, whatever the smells.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_is_an_error() {
    let p = Project::new("full");
    p.file("greeter.rb", common::GREETER);
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let out = p.command(&["greeter.rb"]).stdout(full).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stderr.matches("cannot write to stdout").count(),
        1,
        "{stderr}"
    );
}
