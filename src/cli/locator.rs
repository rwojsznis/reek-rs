//! Finding the Ruby files to examine.
//!
//! ref: lib/reek/source/source_locator.rb
//!
//! The walk is Ruby's `Find.find`: depth first, each directory's entries
//! sorted byte-wise, symlinked directories listed but not entered. Paths keep
//! the spelling they were given (`./lib/a.rb`, `lib//a.rb`), because they are
//! the origins the reports print.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// ref: source_locator.rb
pub(crate) struct SourceLocator<'a> {
    paths: Vec<PathBuf>,
    /// `configuration.path_excluded?`
    excluded: &'a dyn Fn(&Path) -> bool,
    force_exclusion: bool,
}

impl<'a> SourceLocator<'a> {
    /// `.` (or `./`) stands for the working directory's entries, so files
    /// found there have no `./` prefix. ref: source_locator.rb#initialize
    pub(crate) fn new(
        paths: &[PathBuf],
        excluded: &'a dyn Fn(&Path) -> bool,
        force_exclusion: bool,
    ) -> SourceLocator<'a> {
        let paths = paths
            .iter()
            .flat_map(|path| {
                if current_directory(path) {
                    entries(path)
                } else {
                    vec![path.clone()]
                }
            })
            .collect();
        SourceLocator {
            paths,
            excluded,
            force_exclusion,
        }
    }

    /// The Ruby files, in the order found. `warn` gets one message per path
    /// that does not exist. ref: source_locator.rb#sources, #source_paths
    pub(crate) fn sources(&self, warn: &mut dyn FnMut(&str)) -> Vec<PathBuf> {
        let mut relevant = Vec::new();
        for given in &self.paths {
            if given.exists() {
                self.source_files_from_path(given, &mut relevant);
            } else {
                // ref: source_locator.rb#print_no_such_file_error
                warn(&format!("Error: No such file - {}", given.display()));
            }
        }
        relevant
    }

    /// ref: source_locator.rb#source_files_from_path, with `Find.find`
    /// inlined (ruby/lib/find.rb).
    fn source_files_from_path(&self, given: &Path, relevant: &mut Vec<PathBuf>) {
        let mut pending = vec![given.to_path_buf()];
        while let Some(path) = pending.pop() {
            if path.is_dir() {
                if self.ignore_path(&path) {
                    continue; // Find.prune
                }
            } else if ruby_file(&path) && !self.ignore_file(&path) {
                relevant.push(path.clone());
            }
            // Find descends by `lstat`, so a symlink to a directory is not
            // entered; an unreadable directory is skipped (`ignore_error`).
            let is_real_dir = fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir());
            if !is_real_dir {
                continue;
            }
            let Ok(dir) = fs::read_dir(&path) else {
                continue;
            };
            let mut children: Vec<OsString> =
                dir.filter_map(|e| e.ok().map(|e| e.file_name())).collect();
            children.sort();
            pending.extend(children.into_iter().rev().map(|child| path.join(child)));
        }
    }

    /// ref: source_locator.rb#ignore_file?
    fn ignore_file(&self, path: &Path) -> bool {
        if self.force_exclusion {
            // `Pathname#ascend`: the path, then each parent it names.
            path.ancestors()
                .filter(|a| !a.as_os_str().is_empty())
                .any(|a| (self.excluded)(a))
        } else {
            (self.excluded)(path)
        }
    }

    /// ref: source_locator.rb#ignore_path?
    fn ignore_path(&self, path: &Path) -> bool {
        (self.excluded)(path) || hidden_directory(path)
    }
}

/// ref: source_locator.rb#current_directory? — `Pathname` equality, so only
/// these two spellings.
fn current_directory(path: &Path) -> bool {
    path.as_os_str() == "." || path.as_os_str() == "./"
}

/// `Pathname#entries`, in the order the OS lists them, as the gem's are.
/// `.` and `..` are left out: the walk would prune them as hidden anyway.
fn entries(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map_or_else(
        |_| Vec::new(),
        |list| {
            list.filter_map(|e| e.ok().map(|e| PathBuf::from(e.file_name())))
                .collect()
        },
    )
}

/// ref: source_locator.rb#hidden_directory? — `File.basename` starts with
/// a dot, which makes `.` and `..` themselves hidden.
fn hidden_directory(path: &Path) -> bool {
    basename(path).starts_with(b".")
}

/// ref: source_locator.rb#ruby_file? — `File.extname == ".rb"`, where leading
/// dots belong to the name (`.rb` has no extension, `.a.rb` does).
fn ruby_file(path: &Path) -> bool {
    trim_leading_dots(basename(path)).ends_with(b".rb")
}

fn trim_leading_dots(name: &[u8]) -> &[u8] {
    let start = name.iter().position(|&b| b != b'.').unwrap_or(name.len());
    &name[start..]
}

/// `File.basename`: the last component, trailing slashes ignored; unlike
/// `Path::file_name`, `.` and `..` are components too.
fn basename(path: &Path) -> &[u8] {
    let bytes = path.as_os_str().as_encoded_bytes();
    let end = bytes.iter().rposition(|&b| b != b'/').map_or(0, |i| i + 1);
    if end == 0 {
        return if bytes.is_empty() { b"" } else { b"/" };
    }
    let trimmed = &bytes[..end];
    let start = trimmed
        .iter()
        .rposition(|&b| b == b'/')
        .map_or(0, |i| i + 1);
    &trimmed[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory, removed on drop.
    struct Tree {
        root: PathBuf,
    }

    impl Tree {
        fn new(name: &str, files: &[&str]) -> Tree {
            let root =
                std::env::temp_dir().join(format!("reek-rs-locator-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            for file in files {
                let path = root.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "").unwrap();
            }
            Tree { root }
        }

        fn path(&self, rel: &str) -> PathBuf {
            self.root.join(rel)
        }

        fn rel(&self, found: &[PathBuf]) -> Vec<String> {
            found
                .iter()
                .map(|p| p.strip_prefix(&self.root).unwrap().display().to_string())
                .collect()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn never(_: &Path) -> bool {
        false
    }

    fn locate(
        paths: &[PathBuf],
        excluded: &dyn Fn(&Path) -> bool,
        force: bool,
    ) -> (Vec<PathBuf>, Vec<String>) {
        let mut warnings = Vec::new();
        let found = SourceLocator::new(paths, excluded, force)
            .sources(&mut |w| warnings.push(w.to_string()));
        (found, warnings)
    }

    #[test]
    fn skips_hidden_directories() {
        // ref: spec/reek/source/source_locator_spec.rb:9
        let t = Tree::new(
            "hidden",
            &["not_hidden.rb", ".hidden/hidden.rb", ".dotfile.rb"],
        );
        let (found, _) = locate(std::slice::from_ref(&t.root), &never, false);
        assert_eq!(t.rel(&found), [".dotfile.rb", "not_hidden.rb"]);
    }

    #[test]
    fn finds_only_ruby_files() {
        // ref: spec/reek/source/source_locator_spec.rb:121
        let t = Tree::new(
            "ruby",
            &[
                "ruby.rb",
                "gibberish",
                "python_source.py",
                ".rb",
                "a.RB",
                "x.rb.bak",
            ],
        );
        let (found, _) = locate(std::slice::from_ref(&t.root), &never, false);
        assert_eq!(t.rel(&found), ["ruby.rb"]);
    }

    #[test]
    fn walks_depth_first_in_byte_order() {
        let t = Tree::new("order", &["b.rb", "a/z.rb", "a/b/c.rb", "C.rb", "a.rb"]);
        let (found, _) = locate(std::slice::from_ref(&t.root), &never, false);
        assert_eq!(
            t.rel(&found),
            ["C.rb", "a/b/c.rb", "a/z.rb", "a.rb", "b.rb"]
        );
    }

    #[test]
    fn keeps_the_given_spelling() {
        // ref: features/reports/reports.feature:165 — no extra slashes.
        let t = Tree::new("spelling", &["smelly/dirty.rb"]);
        let given = PathBuf::from(format!("{}/smelly/", t.root.display()));
        let (found, _) = locate(&[given], &never, false);
        assert_eq!(
            found,
            [PathBuf::from(format!(
                "{}/smelly/dirty.rb",
                t.root.display()
            ))]
        );
    }

    #[test]
    fn warns_about_missing_paths_and_goes_on() {
        let t = Tree::new("missing", &["a.rb"]);
        let missing = t.path("nope.rb");
        let (found, warnings) = locate(&[missing.clone(), t.path("a.rb")], &never, false);
        assert_eq!(t.rel(&found), ["a.rb"]);
        assert_eq!(
            warnings,
            [format!("Error: No such file - {}", missing.display())]
        );
    }

    #[test]
    fn excluded_directories_are_pruned() {
        // ref: spec/reek/source/source_locator_spec.rb:97
        let t = Tree::new(
            "excluded",
            &[
                "ignore_me/uncommunicative_method_name.rb",
                "nested/ignore_me_as_well/irresponsible_module.rb",
                "nested/uncommunicative_parameter_name.rb",
                "nested/uncommunicative_variable_name.rb",
            ],
        );
        let excluded_paths = [
            t.path("ignore_me"),
            t.path("nested/ignore_me_as_well"),
            t.path("nested/uncommunicative_parameter_name.rb"),
        ];
        let excluded = |p: &Path| excluded_paths.iter().any(|e| e == p);
        let (found, _) = locate(std::slice::from_ref(&t.root), &excluded, false);
        assert_eq!(t.rel(&found), ["nested/uncommunicative_variable_name.rb"]);
    }

    #[test]
    fn a_file_given_by_name_is_excluded_only_with_force_exclusion() {
        // ref: spec/reek/source/source_locator_spec.rb:42..93
        let t = Tree::new("force", &["ignore_me/uncommunicative_method_name.rb"]);
        let dir = t.path("ignore_me");
        let excluded = |p: &Path| p == dir;
        let file = t.path("ignore_me/uncommunicative_method_name.rb");
        let kept = locate(std::slice::from_ref(&file), &excluded, false).0;
        assert_eq!(kept, std::slice::from_ref(&file));
        assert_eq!(locate(&[file], &excluded, true).0, Vec::<PathBuf>::new());
    }

    #[test]
    fn dot_means_the_working_directorys_entries() {
        // ref: spec/reek/source/source_locator_spec.rb:144; `tests/cli.rs`
        // runs it from a directory.
        assert!(current_directory(Path::new(".")));
        assert!(current_directory(Path::new("./")));
        assert!(!current_directory(Path::new(".//")));
        assert!(!current_directory(Path::new("./lib")));
        let t = Tree::new("entries", &["a.rb", "lib/b.rb"]);
        let mut names = entries(&t.root);
        names.sort();
        assert_eq!(names, [PathBuf::from("a.rb"), PathBuf::from("lib")]);
    }

    #[test]
    fn hidden_and_ruby_names_follow_ruby() {
        assert!(hidden_directory(Path::new(".")));
        assert!(hidden_directory(Path::new("..")));
        assert!(hidden_directory(Path::new("a/.git/")));
        assert!(!hidden_directory(Path::new("./lib")));
        assert!(ruby_file(Path::new(".a.rb")));
        assert!(ruby_file(Path::new("a..rb")));
        assert!(!ruby_file(Path::new("..rb")));
        assert_eq!(basename(Path::new("smelly/")), b"smelly");
        assert_eq!(basename(Path::new("/")), b"/");
    }
}
