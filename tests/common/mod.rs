//! A scratch project to run the built binary in.

#![allow(dead_code)]

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub(crate) const BIN: &str = env!("CARGO_BIN_EXE_reek-rs");

/// A source with one method of six statements: `TooManyStatements` reports
/// `Greeter#greet has approx 6 statements` on line 4.
pub(crate) const GREETER: &str = "# Greets people.
class Greeter
  # Says hello many times.
  def greet
    puts 'one'
    puts 'two'
    puts 'three'
    puts 'four'
    puts 'five'
    puts 'six'
  end
end
";

/// Two smelly methods: 6 and 7 statements, on lines 4 and 14.
pub(crate) const TWICE: &str = "# Greets people twice.
class Twice
  # Says hello many times.
  def first
    puts 'one'
    puts 'two'
    puts 'three'
    puts 'four'
    puts 'five'
    puts 'six'
  end

  # Says goodbye many times.
  def second
    puts 'one'
    puts 'two'
    puts 'three'
    puts 'four'
    puts 'five'
    puts 'six'
    puts 'seven'
  end
end
";

/// Smell-free for every detector.
pub(crate) const CLEAN: &str = "puts 'hello'\n";

pub(crate) const GREETER_LINK: &str =
    "https://github.com/troessner/reek/blob/v6.6.0/docs/Too-Many-Statements.md";

/// A temporary directory, removed on drop. The binary runs with it as the
/// working directory and with `HOME` pointing at an empty directory, so no
/// `.reek.yml` of the machine's leaks in.
pub(crate) struct Project {
    pub(crate) root: PathBuf,
}

/// What a run printed and returned.
#[derive(Debug)]
pub(crate) struct Run {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Project {
    pub(crate) fn new(name: &str) -> Project {
        let root = std::env::temp_dir().join(format!("reek-rs-it-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".home")).unwrap();
        Project { root }
    }

    pub(crate) fn file(&self, rel: &str, content: &str) -> &Project {
        self.bytes(rel, content.as_bytes())
    }

    pub(crate) fn bytes(&self, rel: &str, content: &[u8]) -> &Project {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
        self
    }

    pub(crate) fn read(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(rel)).ok()
    }

    pub(crate) fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(BIN);
        command
            .args(args)
            .current_dir(&self.root)
            .env("HOME", self.root.join(".home"))
            .env_remove("RAYON_NUM_THREADS");
        command
    }

    /// Runs with standard input closed: not a terminal, and empty.
    pub(crate) fn run(&self, args: &[&str]) -> Run {
        finish(&self.command(args).output().expect("binary runs"))
    }

    pub(crate) fn run_env(&self, args: &[&str], key: &str, value: &str) -> Run {
        finish(
            &self
                .command(args)
                .env(key, value)
                .output()
                .expect("binary runs"),
        )
    }

    /// Runs with `stdin` piped in.
    pub(crate) fn pipe(&self, stdin: &str, args: &[&str]) -> Run {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("binary runs");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        finish(&child.wait_with_output().unwrap())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn finish(out: &std::process::Output) -> Run {
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Runs the binary outside any project.
pub(crate) fn run(args: &[&str]) -> Run {
    finish(&Command::new(BIN).args(args).output().expect("binary runs"))
}
