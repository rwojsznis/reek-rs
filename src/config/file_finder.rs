//! Finding and reading the configuration file.
//!
//! ref: lib/reek/configuration/configuration_file_finder.rb
//!
//! The file is, in this order: the one given with `-c`, a `.reek.yml` in the
//! working directory or the nearest ancestor that has one, or a `.reek.yml`
//! in the home directory.

use super::value::{Map, Value};
use super::{converter, schema, yaml};
use crate::errors::{ReekError, io_message};
use std::path::{Path, PathBuf};

/// ref: configuration_file_finder.rb DEFAULT_FILE_NAME
pub const DEFAULT_FILE_NAME: &str = ".reek.yml";

/// The configuration file to use, if any. An explicit path is returned
/// whether or not it exists; reading it says.
///
/// ref: configuration_file_finder.rb#find
pub(crate) fn find(path: Option<&Path>, current: &Path, home: Option<&Path>) -> Option<PathBuf> {
    path.map(Path::to_path_buf)
        .or_else(|| find_by_dir(current))
        .or_else(|| home.and_then(find_in_dir))
}

/// The nearest `.reek.yml` from `start` up to the root.
///
/// ref: configuration_file_finder.rb#find_by_dir
fn find_by_dir(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(find_in_dir)
}

/// ref: configuration_file_finder.rb#find_in_dir
fn find_in_dir(dir: &Path) -> Option<PathBuf> {
    let file = dir.join(DEFAULT_FILE_NAME);
    file.is_file().then_some(file)
}

/// The configuration in `path`, validated and converted; empty without a
/// file. A relative path is read from `cwd`.
///
/// ref: configuration_file_finder.rb#load_from_file
///
/// # Errors
///
/// The file cannot be read, is not YAML, or does not match the schema: a
/// `ConfigFileError`, "Invalid configuration file PATH, error is ...".
pub(crate) fn load_from_file(path: Option<&Path>, cwd: &Path) -> Result<Map, ReekError> {
    let Some(path) = path else {
        return Ok(Map::new());
    };
    let bytes = std::fs::read(cwd.join(path))
        .map_err(|e| invalid_file(path, &format!("{} - {}", io_message(&e), path.display())))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        invalid_file(
            path,
            &format!("({}): invalid byte sequence in UTF-8", path.display()),
        )
    })?;
    load_from_str(&text, path)
}

/// [`load_from_file`] for text already read from `path`.
///
/// # Errors
///
/// As [`load_from_file`].
pub(crate) fn load_from_str(text: &str, path: &Path) -> Result<Map, ReekError> {
    let configuration = match yaml::load(text, yaml::FILE) {
        Ok(Value::Null | Value::Bool(false)) => return Ok(Map::new()),
        Ok(configuration) => configuration,
        Err(e) if e.kind == yaml::ErrorKind::Syntax => {
            return Err(invalid_file(
                path,
                &format!("({}): {}", path.display(), e.message),
            ));
        }
        Err(e) => return Err(invalid_file(path, &e.message)),
    };
    schema::validate(&configuration).map_err(|detail| invalid_file(path, &detail))?;
    let Value::Map(configuration) = configuration else {
        return Err(invalid_file(path, schema::UNRECOGNIZED));
    };
    converter::convert(&schema::coerce(&configuration))
        .map_err(|detail| invalid_file(path, &detail))
}

/// ref: errors/config_file_error.rb, as `load_from_file` words it.
pub(crate) fn invalid_file(path: &Path, detail: &str) -> ReekError {
    ReekError::new(format!(
        "Invalid configuration file {}, error is {detail}",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_support::TempDir;

    /// A temp dir with `regular_configuration/.reek.yml` and an empty
    /// `regular_configuration/empty_sub_directory`, as in the gem's samples.
    fn samples() -> TempDir {
        let tmp = TempDir::new();
        tmp.file(
            "regular_configuration/.reek.yml",
            "---\ndetectors:\n  FeatureEnvy:\n    enabled: false\n",
        );
        tmp.dir("regular_configuration/empty_sub_directory");
        tmp.file("home/.reek.yml", "---\n");
        tmp.dir("no_config_file");
        tmp
    }

    /// The spec skips these when an ancestor of the temp dir has a config.
    fn config_above(dir: &Path) -> bool {
        find(None, dir, None).is_some()
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:14
    #[test]
    fn returns_any_explicitly_passed_path() {
        let path = Path::new("foo/bar");
        assert_eq!(
            find(Some(path), Path::new("/nonexistent"), None),
            Some(path.to_path_buf())
        );
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:20
    #[test]
    fn prefers_an_explicit_path_over_a_file_in_the_current_dir() {
        let tmp = samples();
        let path = Path::new("foo/bar");
        let current = tmp.path().join("regular_configuration");
        assert_eq!(find(Some(path), &current, None), Some(path.to_path_buf()));
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:26
    #[test]
    fn returns_the_file_in_the_current_dir() {
        let tmp = samples();
        let current = tmp.path().join("regular_configuration");
        assert_eq!(find(None, &current, None), Some(current.join(".reek.yml")));
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:31
    #[test]
    fn returns_the_file_in_a_parent_dir() {
        let tmp = samples();
        let current = tmp.path().join("regular_configuration/empty_sub_directory");
        assert_eq!(
            find(None, &current, None),
            Some(tmp.path().join("regular_configuration/.reek.yml"))
        );
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:37
    #[test]
    fn skips_files_ending_in_reek_yml() {
        let tmp = TempDir::new();
        if config_above(tmp.path()) {
            return;
        }
        tmp.file("ignoreme.reek.yml", "");
        assert_eq!(find(None, tmp.path(), None), None);
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:49
    #[test]
    fn returns_the_file_in_home_when_traversing_fails() {
        let tmp = samples();
        let current = TempDir::new();
        if config_above(current.path()) {
            return;
        }
        let home = tmp.path().join("regular_configuration");
        assert_eq!(
            find(None, current.path(), Some(&home)),
            Some(home.join(".reek.yml"))
        );
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:58
    #[test]
    fn prefers_the_file_in_current_over_the_one_in_home() {
        let tmp = samples();
        let current = tmp.path().join("regular_configuration");
        let home = tmp.path().join("home");
        assert_eq!(
            find(None, &current, Some(&home)),
            Some(current.join(".reek.yml"))
        );
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:64
    #[test]
    fn returns_nothing_when_there_is_nothing_to_find() {
        let tmp = TempDir::new();
        if config_above(tmp.path()) {
            return;
        }
        assert_eq!(find(None, tmp.path(), Some(tmp.path())), None);
        assert_eq!(find(None, tmp.path(), None), None);
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:77
    #[test]
    fn does_not_traverse_up_from_home() {
        let tmp = samples();
        let current = TempDir::new();
        if config_above(current.path()) {
            return;
        }
        let home = tmp.path().join("regular_configuration/empty_sub_directory");
        assert_eq!(find(None, current.path(), Some(&home)), None);
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:90
    #[test]
    fn works_with_paths_that_need_escaping() {
        let tmp = TempDir::named("ma\ngic d*r");
        let config = tmp.file(".reek.yml", "");
        let subdir = tmp.dir("ma\ngic subd*r");
        assert_eq!(find(None, &subdir, None), Some(config));
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:112
    #[test]
    fn loads_the_configuration_from_a_file() {
        let tmp = TempDir::new();
        tmp.file(
            "full_mask.reek",
            "---\ndetectors:\n  UncommunicativeMethodName:\n    enabled: false\n  UncommunicativeVariableName:\n    enabled: false\n",
        );
        let loaded = load_from_file(Some(Path::new("full_mask.reek")), tmp.path()).unwrap();
        let expected = yaml::load(
            "detectors:\n  UncommunicativeMethodName:\n    enabled: false\n  UncommunicativeVariableName:\n    enabled: false\n",
            yaml::FILE,
        )
        .unwrap();
        assert_eq!(Value::Map(loaded), expected);
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:117
    #[test]
    fn a_missing_file_is_an_error() {
        let tmp = TempDir::new();
        let path = tmp.path().join("does_not_exist.reek");
        let err = load_from_file(Some(&path), tmp.path()).unwrap_err();
        assert_eq!(
            err.message,
            format!(
                "Invalid configuration file {0}, error is No such file or directory - {0}",
                path.display()
            )
        );
        assert_eq!(err.long_message, err.message);
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:125
    #[test]
    fn unrecognized_data_is_an_error() {
        let tmp = TempDir::new();
        let path = tmp.file("corrupt.reek", "Not a valid configuration file\n");
        let err = load_from_file(Some(&path), tmp.path()).unwrap_err();
        assert_eq!(
            err.message,
            format!(
                "Invalid configuration file {}, error is unrecognized configuration data",
                path.display()
            )
        );
    }

    /// ref: spec/reek/configuration/configuration_file_finder_spec.rb:225
    #[test]
    fn no_file_is_an_empty_configuration() {
        assert_eq!(
            load_from_file(None, Path::new("/nonexistent")),
            Ok(Map::new())
        );
    }

    /// ref: features/configuration_files/schema_validation.feature:43
    #[test]
    fn a_schema_error_names_the_file_as_given() {
        let err = load_from_str(
            "---\ndetectors:\n  DoesNotExist:\n    enabled: true\n",
            Path::new("config.reek"),
        )
        .unwrap_err();
        assert_eq!(
            err.message,
            "Invalid configuration file config.reek, error is \n[/detectors/DoesNotExist/enabled] is not allowed."
        );
    }

    #[test]
    fn a_directory_is_an_error() {
        let tmp = TempDir::new();
        let err = load_from_file(Some(&tmp.dir("adir")), tmp.path()).unwrap_err();
        assert!(
            err.message.ends_with(&format!(
                "error is Is a directory - {}",
                tmp.path().join("adir").display()
            )),
            "{}",
            err.message
        );
    }

    #[test]
    fn yaml_errors_say_where() {
        let err = load_from_str(
            "detectors:\n  FeatureEnvy:\n  enabled: [\n",
            Path::new("bad.reek"),
        )
        .unwrap_err();
        assert!(
            err.message
                .starts_with("Invalid configuration file bad.reek, error is (bad.reek): "),
            "{}",
            err.message
        );
        assert!(
            err.message.ends_with(" at line 4 column 1"),
            "{}",
            err.message
        );
        let err = load_from_str("a: &x 1\nb: *x\n", Path::new("alias.reek")).unwrap_err();
        assert!(
            err.message.contains("aliases are not supported"),
            "{}",
            err.message
        );
        let err = load_from_str(
            "detectors:\n  TooManyStatements:\n    max_statements: 2001-01-01\n",
            Path::new("date.reek"),
        )
        .unwrap_err();
        assert_eq!(
            err.message,
            "Invalid configuration file date.reek, error is Tried to load unspecified class: Date"
        );
    }

    #[test]
    fn an_empty_document_is_an_empty_configuration() {
        for text in ["", "---\n", "~\n", "false\n", "# nothing\n"] {
            assert_eq!(
                load_from_str(text, Path::new("x.reek")),
                Ok(Map::new()),
                "{text:?}"
            );
        }
        assert!(load_from_str("--- 3\n", Path::new("x.reek")).is_err());
    }

    #[test]
    fn values_are_validated_coerced_and_converted() {
        let loaded = load_from_str(
            "detectors:\n  FeatureEnvy:\n    enabled: 'no'\n    exclude: ['/^Foo#/']\n",
            Path::new("x.reek"),
        )
        .unwrap();
        let options = loaded
            .get("detectors")
            .and_then(Value::as_map)
            .and_then(|d| d.get("FeatureEnvy"))
            .and_then(Value::as_map)
            .unwrap();
        assert_eq!(options.get("enabled"), Some(&Value::Bool(false)));
        assert!(matches!(
            options.get("exclude").and_then(Value::as_array),
            Some([Value::Regex(p)]) if p.source() == "^Foo#"
        ));
        let err = load_from_str(
            "detectors:\n  FeatureEnvy:\n    exclude: ['/a(/']\n",
            Path::new("x.reek"),
        )
        .unwrap_err();
        assert!(
            err.message.starts_with("Invalid configuration file x.reek, error is \n[/detectors/FeatureEnvy/exclude/0] is not a valid regular expression: "),
            "{}",
            err.message
        );
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        let tmp = TempDir::new();
        let path = tmp.file(
            "bom.reek",
            "\u{feff}detectors:\n  FeatureEnvy:\n    enabled: false\n",
        );
        assert!(
            load_from_file(Some(&path), tmp.path())
                .unwrap()
                .contains_key("detectors")
        );
    }
}
