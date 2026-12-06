//! `exclude_paths`: the paths reek does not examine.
//!
//! ref: lib/reek/configuration/excluded_paths.rb, app_configuration.rb#path_excluded?

use super::glob::glob;
use std::path::{Component, Path, PathBuf};

/// The paths the patterns match now: `paths.flat_map { |path| Dir[path] }`.
/// A pattern that matches nothing excludes nothing, also when the path is
/// created later.
///
/// ref: excluded_paths.rb#add
pub(crate) fn add(patterns: &[String], cwd: &Path) -> Vec<String> {
    patterns
        .iter()
        .flat_map(|pattern| glob(pattern, cwd))
        .collect()
}

/// Ruby's `Pathname#expand_path`: absolute against `cwd`, with `.`, `..`,
/// doubled and trailing slashes resolved by the text alone, symlinks kept.
pub(crate) fn expand_path(path: &Path, cwd: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in cwd.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_support::TempDir;

    /// ref: spec/reek/configuration/excluded_paths_spec.rb:22
    #[test]
    fn adds_the_paths_the_patterns_match() {
        let tmp = TempDir::new();
        tmp.file("samples/source_with_non_ruby_files/ruby.rb", "");
        tmp.file("samples/source_with_exclude_paths/ignore_me/a.rb", "");
        tmp.file(
            "samples/source_with_exclude_paths/nested/ignore_me_as_well/b.rb",
            "",
        );
        tmp.file("samples/source_with_exclude_paths/nested/c.rb", "");
        let patterns = [
            "samples/directory_does_not_exist/",
            "samples/source_with_non_ruby_files/",
            "samples/**/ignore_me*",
        ]
        .map(String::from);
        let mut found = add(&patterns, tmp.path());
        found.sort();
        assert_eq!(
            found,
            [
                "samples/source_with_exclude_paths/ignore_me",
                "samples/source_with_exclude_paths/nested/ignore_me_as_well",
                "samples/source_with_non_ruby_files/",
            ]
        );
    }

    #[test]
    fn expands_paths_as_ruby_does() {
        let cwd = Path::new("/work/project");
        assert_eq!(
            expand_path(Path::new("adir/"), cwd),
            Path::new("/work/project/adir")
        );
        assert_eq!(
            expand_path(Path::new("./a/../x.rb"), cwd),
            Path::new("/work/project/x.rb")
        );
        assert_eq!(
            expand_path(Path::new("a//b/./c"), cwd),
            Path::new("/work/project/a/b/c")
        );
        assert_eq!(expand_path(Path::new("../up"), cwd), Path::new("/work/up"));
        assert_eq!(expand_path(Path::new("/abs/./x"), cwd), Path::new("/abs/x"));
        assert_eq!(expand_path(Path::new("/.."), cwd), Path::new("/"));
        assert_eq!(expand_path(Path::new("."), cwd), Path::new("/work/project"));
    }
}
