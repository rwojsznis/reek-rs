//! `directories`: detector options for the sources under some directories.
//!
//! ref: lib/reek/configuration/directory_directives.rb

use super::excluded_paths::expand_path;
use super::value::Map;
use regex::{Regex, RegexBuilder};
use std::path::Path;

/// The `directories` entries, in the order the file gives them.
#[derive(Debug, Clone, Default)]
pub(crate) struct DirectoryDirectives {
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    /// The key as written, less one trailing slash.
    directory: String,
    /// `glob_to_regexp` of the directory as written.
    pattern: Regex,
    /// `glob_to_regexp` of the directory expanded against the working
    /// directory, if that compiles.
    expanded: Option<Regex>,
    /// Detector name → options.
    directive: Map,
}

/// Why a `directories` entry cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DirectiveError {
    /// The gem's message, used as it is. ref: configuration_validator.rb#with_valid_directory
    NotADirectory(String),
    /// The key does not compile as a pattern (accepted diff 2).
    Pattern(String),
}

impl DirectoryDirectives {
    /// Adds one entry; a later entry for the same directory replaces the
    /// earlier one in its place, as a Hash does.
    ///
    /// ref: directory_directives.rb#add, configuration_validator.rb#with_valid_directory
    ///
    /// # Errors
    ///
    /// The key names a file, or does not compile as a pattern.
    pub(crate) fn add(
        &mut self,
        path: &str,
        directive: Map,
        cwd: &Path,
    ) -> Result<(), DirectiveError> {
        // `Pathname.new(path.to_s.chomp('/'))`
        let directory = path.strip_suffix('/').unwrap_or(path);
        if cwd.join(directory).is_file() {
            return Err(DirectiveError::NotADirectory(format!(
                "`{directory}` is supposed to be a directory but is a file"
            )));
        }
        let pattern = compile(directory).map_err(DirectiveError::Pattern)?;
        let expanded = expand_path(Path::new(directory), cwd);
        // The working directory is not the user's pattern; one that does not
        // compile only loses the match on absolute paths.
        let expanded = compile(&expanded.to_string_lossy()).ok();
        let entry = Entry {
            directory: directory.to_string(),
            pattern,
            expanded,
            directive,
        };
        match self.entries.iter_mut().find(|e| e.directory == directory) {
            Some(existing) => *existing = entry,
            None => self.entries.push(entry),
        }
        Ok(())
    }

    /// The options of the entry that best matches the directory `source` is
    /// in, if any.
    ///
    /// ref: directory_directives.rb#directive_for
    pub(crate) fn directive_for(&self, source: &str) -> Option<&Map> {
        self.best_match_for(&dirname(source)).map(|e| &e.directive)
    }

    /// The entry with the longest directory whose pattern matches
    /// `source_base_dir`, the first of them on a tie.
    ///
    /// ref: directory_directives.rb#best_match_for
    fn best_match_for(&self, source_base_dir: &str) -> Option<&Entry> {
        let mut best: Option<&Entry> = None;
        for entry in &self.entries {
            let hit = entry.pattern.is_match(source_base_dir)
                || entry
                    .expanded
                    .as_ref()
                    .is_some_and(|re| re.is_match(source_base_dir));
            let longer =
                best.is_none_or(|b| entry.directory.chars().count() > b.directory.chars().count());
            if hit && longer {
                best = Some(entry);
            }
        }
        best
    }
}

/// `Regexp.new(glob_to_regexp(glob), Regexp::IGNORECASE)`. Ruby's `^` and
/// `$` match at line ends, hence `multi_line`.
fn compile(glob: &str) -> Result<Regex, String> {
    RegexBuilder::new(&glob_to_regexp(glob))
        .case_insensitive(true)
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())
}

/// The regexp source for a directory key: `/**` at the end and `**` match
/// anything, `*` anything but a slash; a key without `*` matches as a
/// prefix. Only the glob form escapes dots, as in the gem.
///
/// ref: directory_directives.rb#glob_to_regexp
fn glob_to_regexp(glob: &str) -> String {
    let regexp = if glob.contains('*') {
        let marked = match glob.strip_suffix("/**") {
            Some(head) => format!("{head}<<to_eol_wildcards>>"),
            None => glob.to_string(),
        };
        marked
            .replace("**", "<<to_wildcards>>")
            .replace('*', "[^/]*")
            .replace('.', "\\.")
            .replace("<<to_eol_wildcards>>", ".*")
            .replace("<<to_wildcards>>", ".*")
    } else {
        format!("{glob}.*")
    };
    format!("^{regexp}$")
}

/// Ruby's `File.dirname`.
fn dirname(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return if path.starts_with('/') { "/" } else { "." }.to_string();
    }
    match trimmed.rfind('/') {
        None => ".".to_string(),
        Some(slash) => {
            let dir = trimmed[..slash].trim_end_matches('/');
            if dir.is_empty() { "/" } else { dir }.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_support::TempDir;
    use crate::config::value::Value;

    fn config(detector: &str, enabled: bool) -> Map {
        let mut options = Map::new();
        options.insert("enabled", Value::Bool(enabled));
        let mut map = Map::new();
        map.insert(detector, Value::Map(options));
        map
    }

    impl DirectoryDirectives {
        /// The directory `best_match_for` picks.
        fn best_dir(&self, source_base_dir: &str) -> Option<&str> {
            self.best_match_for(source_base_dir)
                .map(|e| e.directory.as_str())
        }
    }

    fn directives(keys: &[&str], cwd: &Path) -> DirectoryDirectives {
        let mut d = DirectoryDirectives::default();
        for key in keys {
            d.add(key, Map::new(), cwd).unwrap();
        }
        d
    }

    /// ref: spec/reek/configuration/directory_directives_spec.rb:8
    #[test]
    fn finds_the_directive_for_a_source() {
        let cwd = Path::new("/work");
        let baz = config("IrresponsibleModule", false);
        let bang = config("Attribute", true);
        let mut d = DirectoryDirectives::default();
        d.add("foo/bar/baz", baz, cwd).unwrap();
        d.add("foo/bar/bang", bang.clone(), cwd).unwrap();
        assert_eq!(d.directive_for("foo/bar/bang/dummy.rb"), Some(&bang));
        assert_eq!(d.directive_for("does/not/exist"), None);
    }

    /// ref: spec/reek/configuration/directory_directives_spec.rb:37
    #[test]
    fn a_file_is_not_a_directory() {
        let tmp = TempDir::new();
        tmp.file("samples/smelly_source/inline.rb", "");
        let mut d = DirectoryDirectives::default();
        assert_eq!(
            d.add("samples/smelly_source/inline.rb", Map::new(), tmp.path()),
            Err(DirectiveError::NotADirectory(
                "`samples/smelly_source/inline.rb` is supposed to be a directory but is a file"
                    .into()
            ))
        );
        // One trailing slash is dropped first.
        assert_eq!(
            d.add("samples/smelly_source/inline.rb/", Map::new(), tmp.path()),
            Err(DirectiveError::NotADirectory(
                "`samples/smelly_source/inline.rb` is supposed to be a directory but is a file"
                    .into()
            ))
        );
    }

    /// ref: spec/reek/configuration/directory_directives_spec.rb:46
    #[test]
    fn best_match_for() {
        let cwd = Path::new("/work");
        let d = directives(
            &[
                "foo/bar/baz",
                "foo/bar",
                "bar/boo",
                "bar/**/test/**",
                "bar/**/spec/*",
                "bar/**/.spec/*",
            ],
            cwd,
        );
        // when source_base_dir is a leaf
        assert_eq!(d.best_dir("foo/bar/baz/bang"), Some("foo/bar/baz"));
        // when source_base_dir is in the middle of the tree
        assert_eq!(d.best_dir("foo/bar"), Some("foo/bar"));
        // when source_base_dir matches the Dir.glob like pattern
        assert_eq!(d.best_dir("bar/something/test"), Some("bar/**/test/**"));
        // when source_base_dir is a leaf of the Dir.glob like pattern
        assert_eq!(
            d.best_dir("bar/something/test/with/some/subdirectory"),
            Some("bar/**/test/**")
        );
        // when source_base_dir is a direct leaf of the Dir.glob like pattern
        assert_eq!(
            d.best_dir("bar/something/spec/direct"),
            Some("bar/**/spec/*")
        );
        // when source_base_dir contains a . character
        assert_eq!(
            d.best_dir("bar/something/.spec/direct"),
            Some("bar/**/.spec/*")
        );
        // when source_base_dir is an absolute_path
        assert_eq!(d.best_dir("/work/foo/bar"), Some("foo/bar"));
        // does not match an arbitrary directory when source_base_dir contains
        // a character that could match the .
        assert_eq!(d.best_dir("bar/something/aspec/direct"), None);
        // when source_base_dir is not a direct leaf of the one-folder pattern
        assert_eq!(
            d.best_dir("bar/something/spec/with/some/subdirectory"),
            None
        );
        // when we are on top of the tree and all other directories are below
        assert_eq!(d.best_dir("foo"), None);
        // when source_base_dir is not part of any directory directive at all
        assert_eq!(d.best_dir("non/existent"), None);
    }

    /// ref: features/configuration_files/directory_specific_directives.feature:53
    #[test]
    fn ignores_trailing_slashes() {
        let d = directives(&["controllers/"], Path::new("/work"));
        assert_eq!(d.best_dir("controllers"), Some("controllers"));
    }

    /// ref: features/configuration_files/directory_specific_directives.feature:229
    #[test]
    fn picks_the_most_specific_of_overlapping_directories() {
        let cwd = Path::new("/work");
        let mut d = DirectoryDirectives::default();
        let baz = config("IrresponsibleModule", false);
        let bar = config("IrresponsibleModule", true);
        d.add("foo/bar/baz", baz.clone(), cwd).unwrap();
        d.add("foo/bar", bar.clone(), cwd).unwrap();
        assert_eq!(d.directive_for("foo/bar/baz/klass.rb"), Some(&baz));
        assert_eq!(d.directive_for("foo/bar/klazz.rb"), Some(&bar));
    }

    #[test]
    fn keeps_the_gem_quirks() {
        let d = directives(&["web_app/app/controllers", "Lib", "."], Path::new("/work"));
        // A key without `*` is a prefix, so a sibling with a longer name
        // matches too.
        assert_eq!(
            d.best_dir("web_app/app/controllers_old"),
            Some("web_app/app/controllers")
        );
        // Case is ignored.
        assert_eq!(d.best_dir("lib/reek"), Some("Lib"));
        // `.` is any character outside the glob form, so it matches the
        // directory of `STDIN` and `string`.
        assert_eq!(d.best_dir("."), Some("."));
    }

    #[test]
    fn the_first_of_equally_long_matches_wins() {
        let d = directives(&["a/*", "a/b"], Path::new("/work"));
        assert_eq!(d.best_dir("a/b"), Some("a/*"));
    }

    #[test]
    fn a_later_entry_for_the_same_directory_replaces_the_earlier() {
        let cwd = Path::new("/work");
        let mut d = DirectoryDirectives::default();
        d.add("lib", config("Attribute", true), cwd).unwrap();
        d.add("other", Map::new(), cwd).unwrap();
        d.add("lib/", config("Attribute", false), cwd).unwrap();
        assert_eq!(d.entries.len(), 2);
        assert_eq!(d.entries[0].directory, "lib");
        assert_eq!(
            d.directive_for("lib/x.rb"),
            Some(&config("Attribute", false))
        );
    }

    /// Accepted diff 2.
    #[test]
    fn a_key_that_does_not_compile_is_an_error() {
        let mut d = DirectoryDirectives::default();
        let err = d
            .add("lib/(old", Map::new(), Path::new("/work"))
            .unwrap_err();
        assert!(matches!(err, DirectiveError::Pattern(_)), "{err:?}");
        // A working directory that does not compile only loses the
        // absolute-path match.
        d.add("lib", Map::new(), Path::new("/work/(odd")).unwrap();
        assert_eq!(d.best_dir("lib"), Some("lib"));
    }

    #[test]
    fn transforms_globs_to_regexps() {
        assert_eq!(glob_to_regexp("foo/bar"), "^foo/bar.*$");
        assert_eq!(glob_to_regexp("bar/**/test/**"), "^bar/.*/test.*$");
        assert_eq!(glob_to_regexp("bar/**/spec/*"), "^bar/.*/spec/[^/]*$");
        assert_eq!(glob_to_regexp("bar/**/.spec/*"), "^bar/.*/\\.spec/[^/]*$");
        assert_eq!(glob_to_regexp("a.b"), "^a.b.*$");
    }

    #[test]
    fn dirname_is_rubys() {
        for (path, dir) in [
            ("lib/foo.rb", "lib"),
            ("foo.rb", "."),
            ("STDIN", "."),
            ("string", "."),
            ("/foo.rb", "/"),
            ("lib/", "."),
            ("a/b/", "a"),
            ("//a", "/"),
            ("a//b", "a"),
            ("./x.rb", "."),
            ("../x.rb", ".."),
            ("", "."),
            ("/", "/"),
            (
                "spec/samples/two_smelly_files//dummy.rb",
                "spec/samples/two_smelly_files",
            ),
        ] {
            assert_eq!(dirname(path), dir, "{path}");
        }
    }
}
