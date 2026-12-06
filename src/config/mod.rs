//! `.reek.yml`: detector options, per-directory directives and excluded paths.
//!
//! ref: lib/reek/configuration/*.rb
//!
//! Loading goes: find the file (`file_finder`), read the YAML as Psych would
//! (`yaml`), check it against the schema and coerce the values it accepts
//! (`schema`), turn `"/.../"` strings into regexps (`converter`), then sort
//! the sections into the default directive, the directory directives and
//! the excluded paths (`AppConfiguration`).

mod converter;
mod directory_directives;
mod excluded_paths;
mod file_finder;
mod glob;
mod schema;
#[cfg(test)]
mod test_support;
pub mod value;
pub(crate) mod yaml;

use crate::errors::ReekError;
use directory_directives::{DirectiveError, DirectoryDirectives};
pub use file_finder::DEFAULT_FILE_NAME;
use std::path::{Path, PathBuf};
use value::{Map, Value};

/// The top-level key for detector options. ref: lib/reek.rb DETECTORS_KEY
pub const DETECTORS_KEY: &str = "detectors";
/// The top-level key for per-directory options. ref: lib/reek.rb DIRECTORIES_KEY
pub const DIRECTORIES_KEY: &str = "directories";
/// The top-level key for paths not to examine. ref: lib/reek.rb EXCLUDE_PATHS_KEY
pub const EXCLUDE_PATHS_KEY: &str = "exclude_paths";

/// The loaded configuration. ref: configuration/app_configuration.rb
///
/// Relative paths in the file (`directories`, `exclude_paths`) are resolved
/// against the working directory given when loading, as the gem resolves
/// them against the process's.
#[derive(Debug, Clone, Default)]
pub struct AppConfiguration {
    /// `detectors`: detector name → options. ref: default_directive.rb
    default_directive: Map,
    directory_directives: DirectoryDirectives,
    /// `exclude_paths`, as the paths they matched, expanded.
    excluded_paths: Vec<PathBuf>,
    path: Option<PathBuf>,
    cwd: PathBuf,
}

impl AppConfiguration {
    /// Loads the configuration file: `explicit` when given (`-c FILE`, read
    /// relative to `cwd`), else the `.reek.yml` in `cwd` or its nearest
    /// ancestor that has one, else the one in `home`. No file at all is not
    /// an error: the result is the default.
    ///
    /// ref: app_configuration.rb.from_path, configuration_file_finder.rb
    ///
    /// # Errors
    ///
    /// A file that is missing (when explicit), unreadable, not YAML, or does
    /// not match the schema, with the gem's `ConfigFileError` wording
    /// ("Invalid configuration file PATH, error is ..."); a `directories` key
    /// that names a file ("`dir` is supposed to be a directory but is a
    /// file").
    pub fn load(
        explicit: Option<&Path>,
        cwd: &Path,
        home: Option<&Path>,
    ) -> Result<AppConfiguration, ReekError> {
        let path = file_finder::find(explicit, cwd, home);
        let values = file_finder::load_from_file(path.as_deref(), cwd)?;
        AppConfiguration::new(&values, path, cwd)
    }

    /// The configuration in `yaml`, as if read from the file `file` (which
    /// the error messages name and [`path`](Self::path) returns).
    ///
    /// # Errors
    ///
    /// As [`load`](Self::load), less the reading.
    pub fn from_yaml_str(
        yaml: &str,
        file: &Path,
        cwd: &Path,
    ) -> Result<AppConfiguration, ReekError> {
        let values = file_finder::load_from_str(yaml, file)?;
        AppConfiguration::new(&values, Some(file.to_path_buf()), cwd)
    }

    /// ref: app_configuration.rb#initialize, #load_values
    fn new(values: &Map, path: Option<PathBuf>, cwd: &Path) -> Result<AppConfiguration, ReekError> {
        let mut config = AppConfiguration {
            cwd: cwd.to_path_buf(),
            ..AppConfiguration::default()
        };
        for (key, value) in values.iter() {
            match (key.as_str(), value) {
                (EXCLUDE_PATHS_KEY, Value::Array(paths)) => config.add_excluded_paths(paths),
                (DIRECTORIES_KEY, Value::Map(directories)) => {
                    for (directory, directive) in directories.iter() {
                        let directive = directive.as_map().cloned().unwrap_or_default();
                        config
                            .directory_directives
                            .add(directory, directive, cwd)
                            .map_err(|error| match error {
                                DirectiveError::NotADirectory(message) => ReekError::new(message),
                                DirectiveError::Pattern(detail) => file_finder::invalid_file(
                                    path.as_deref().unwrap_or(Path::new("")),
                                    &format!(
                                        "\n[/{DIRECTORIES_KEY}/{directory}] is not a valid directory pattern: {detail}"
                                    ),
                                ),
                            })?;
                    }
                }
                (DETECTORS_KEY, Value::Map(detectors)) => config.add_default_directive(detectors),
                _ => {}
            }
        }
        config.path = path;
        Ok(config)
    }

    /// ref: excluded_paths.rb#add
    fn add_excluded_paths(&mut self, paths: &[Value]) {
        let patterns: Vec<String> = paths
            .iter()
            .filter_map(|p| p.as_str().map(str::to_string))
            .collect();
        let found = excluded_paths::add(&patterns, &self.cwd);
        self.excluded_paths.extend(
            found
                .iter()
                .map(|p| excluded_paths::expand_path(Path::new(p), &self.cwd)),
        );
    }

    /// ref: default_directive.rb#add
    fn add_default_directive(&mut self, detectors: &Map) {
        for (name, configuration) in detectors.iter() {
            let Some(configuration) = configuration.as_map() else {
                continue;
            };
            let merged = match self.default_directive.get(name).and_then(Value::as_map) {
                Some(existing) => existing.merged(configuration),
                None => configuration.clone(),
            };
            self.default_directive
                .insert(name.clone(), Value::Map(merged));
        }
    }

    /// The file the configuration came from, for `--show-configuration-path`:
    /// the `-c` path as given, else the `.reek.yml` found.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The detector options that apply to a source: detector name → options,
    /// the `detectors` section merged with the best-matching `directories`
    /// entry. `source` is the origin a warning reports (a path, `STDIN` or
    /// `string`).
    ///
    /// The merge is per detector, not per option: a directory's options for
    /// a detector replace all of that detector's `detectors` options.
    ///
    /// ref: app_configuration.rb#directive_for
    pub fn directive_for(&self, source: &str) -> Map {
        match self.directory_directives.directive_for(source) {
            Some(hit) => self.default_directive.merged(hit),
            None => self.default_directive.clone(),
        }
    }

    /// Whether `exclude_paths` lists this path (compared fully expanded).
    ///
    /// ref: app_configuration.rb#path_excluded?
    pub fn path_excluded(&self, path: &Path) -> bool {
        let path = excluded_paths::expand_path(path, &self.cwd);
        self.excluded_paths.contains(&path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_support::TempDir;

    fn yaml_map(src: &str) -> Map {
        match yaml::load(src, yaml::FILE).unwrap() {
            Value::Map(m) => m,
            other => panic!("{other:?}"),
        }
    }

    fn from_yaml(src: &str, cwd: &Path) -> AppConfiguration {
        AppConfiguration::from_yaml_str(src, Path::new("config.reek"), cwd).unwrap()
    }

    const FACTORY_CONFIGURATION: &str = r#"---
detectors:
  IrresponsibleModule:
    enabled: false
directories:
  "directory_with_some_ruby_files":
    UtilityFunction:
      enabled: false
exclude_paths:
  - "exclude_me.rb"
  - "exclude_me_too.rb"
  - "directory_with_trailing_slash/"
  - "directory_without_trailing_slash"
"#;

    fn factory_dir() -> TempDir {
        let tmp = TempDir::new();
        tmp.file("exclude_me.rb", "");
        tmp.file("exclude_me_too.rb", "");
        tmp.dir("directory_with_trailing_slash");
        tmp.dir("directory_without_trailing_slash");
        tmp.dir("directory_with_some_ruby_files");
        tmp
    }

    fn check_factory_result(config: &AppConfiguration, cwd: &Path) {
        for excluded in [
            "exclude_me.rb",
            "exclude_me_too.rb",
            "directory_with_trailing_slash",
            "directory_without_trailing_slash",
        ] {
            assert!(config.path_excluded(Path::new(excluded)), "{excluded}");
            assert!(config.path_excluded(&cwd.join(excluded)), "{excluded}");
        }
        assert!(!config.path_excluded(Path::new("directory_with_some_ruby_files")));
        assert_eq!(
            config.directive_for("elsewhere/a.rb"),
            yaml_map("IrresponsibleModule:\n  enabled: false\n")
        );
        assert_eq!(
            config.directive_for("directory_with_some_ruby_files/a.rb"),
            yaml_map(
                "IrresponsibleModule:\n  enabled: false\nUtilityFunction:\n  enabled: false\n"
            )
        );
    }

    /// ref: spec/reek/configuration/app_configuration_spec.rb:68
    #[test]
    fn from_path_loads_and_processes_the_configuration() {
        let tmp = factory_dir();
        tmp.file("config.reek", FACTORY_CONFIGURATION);
        let config =
            AppConfiguration::load(Some(Path::new("config.reek")), tmp.path(), None).unwrap();
        assert_eq!(config.path(), Some(Path::new("config.reek")));
        check_factory_result(&config, tmp.path());
    }

    /// ref: spec/reek/configuration/app_configuration_spec.rb:107
    #[test]
    fn from_a_string_gives_the_same_structure() {
        let tmp = factory_dir();
        let config = from_yaml(FACTORY_CONFIGURATION, tmp.path());
        assert_eq!(config.path(), Some(Path::new("config.reek")));
        check_factory_result(&config, tmp.path());
    }

    /// ref: spec/reek/configuration/app_configuration_spec.rb:118
    #[test]
    fn the_default_is_blank() {
        let config = AppConfiguration::default();
        assert_eq!(config.path(), None);
        assert_eq!(config.directive_for("lib/a.rb"), Map::new());
        assert!(!config.path_excluded(Path::new("lib/a.rb")));
    }

    /// ref: spec/reek/configuration/app_configuration_spec.rb:128
    #[test]
    fn directive_for_with_directory_directives_only() {
        let config = from_yaml(
            "directories:\n  samples/some_files:\n    Attribute:\n      enabled: true\n  samples/other_files:\n    IrresponsibleModule:\n      enabled: false\n",
            Path::new("/work"),
        );
        assert_eq!(
            config.directive_for("samples/some_files/dummy1.rb"),
            yaml_map("Attribute:\n  enabled: true\n")
        );
    }

    /// ref: spec/reek/configuration/app_configuration_spec.rb:149
    #[test]
    fn directive_for_with_a_directory_and_a_default_directive() {
        let config = from_yaml(
            "directories:\n  spec/samples/two_smelly_files/:\n    TooManyStatements:\n      max_statements: 8\ndetectors:\n  IrresponsibleModule:\n    enabled: false\n  TooManyStatements:\n    max_statements: 15\n",
            Path::new("/work"),
        );
        let actual = config.directive_for("spec/samples/two_smelly_files//dummy.rb");
        assert!(actual.contains_key("IrresponsibleModule"));
        assert_eq!(
            actual.get("TooManyStatements"),
            Some(&Value::Map(yaml_map("max_statements: 8")))
        );
    }

    /// ref: spec/reek/configuration/app_configuration_spec.rb:175
    #[test]
    fn directive_for_a_path_no_directory_covers() {
        let config = from_yaml(
            "detectors:\n  IrresponsibleModule:\n    enabled: false\ndirectories:\n  samples/other_files:\n    Attribute:\n      enabled: false\n",
            Path::new("/work"),
        );
        assert_eq!(
            config.directive_for("samples/some_files/dummy.rb"),
            yaml_map("IrresponsibleModule:\n  enabled: false\n")
        );
        assert_eq!(
            config.directive_for("STDIN"),
            yaml_map("IrresponsibleModule:\n  enabled: false\n")
        );
    }

    /// ref: spec/reek/configuration/default_directive_spec.rb:10
    #[test]
    fn adds_a_smell_configuration() {
        let config = from_yaml(
            "detectors:\n  UncommunicativeVariableName:\n    enabled: false\n",
            Path::new("/work"),
        );
        assert_eq!(
            config.default_directive,
            yaml_map("UncommunicativeVariableName:\n  enabled: false\n")
        );
    }

    /// ref: features/configuration_files/directory_specific_directives.feature:152
    #[test]
    fn a_directory_directive_replaces_the_whole_detector_entry() {
        let config = from_yaml(
            "directories:\n  web_app/app/controllers:\n    IrresponsibleModule:\n      enabled: true\n    NestedIterators:\n      enabled: false\ndetectors:\n  IrresponsibleModule:\n    enabled: false\n  NestedIterators:\n    enabled: true\n    max_allowed_nesting: 2\n",
            Path::new("/work"),
        );
        assert_eq!(
            config.directive_for("other/projects_controller.rb"),
            yaml_map(
                "IrresponsibleModule:\n  enabled: false\nNestedIterators:\n  enabled: true\n  max_allowed_nesting: 2\n"
            )
        );
        assert_eq!(
            config.directive_for("web_app/app/controllers/users_controller.rb"),
            yaml_map("IrresponsibleModule:\n  enabled: true\nNestedIterators:\n  enabled: false\n")
        );
    }

    /// ref: features/configuration_files/directory_specific_directives.feature:209
    #[test]
    fn a_file_as_directory_directive_is_an_error() {
        let tmp = TempDir::new();
        tmp.file("dummy_directory/dummy.rb", "class Dummy\nend\n");
        tmp.file(
            "config.reek",
            "---\ndirectories:\n  \"dummy_directory/dummy.rb\":\n    NestedIterators:\n      enabled: false\n",
        );
        let err =
            AppConfiguration::load(Some(Path::new("config.reek")), tmp.path(), None).unwrap_err();
        assert_eq!(
            err.message,
            "`dummy_directory/dummy.rb` is supposed to be a directory but is a file"
        );
    }

    /// Accepted diff 2.
    #[test]
    fn a_directory_that_does_not_compile_as_a_pattern_is_an_error() {
        let err = AppConfiguration::from_yaml_str(
            "directories:\n  lib/(old:\n    NestedIterators:\n      enabled: false\n",
            Path::new("config.reek"),
            Path::new("/work"),
        )
        .unwrap_err();
        assert!(
            err.message.starts_with("Invalid configuration file config.reek, error is \n[/directories/lib/(old] is not a valid directory pattern: "),
            "{}",
            err.message
        );
    }

    /// ref: features/configuration_files/exclude_paths_directives.feature:6
    #[test]
    fn excludes_paths() {
        let tmp = TempDir::new();
        for dir in ["smelly_sources", "smelly_as_well", "smelly_as_well_2"] {
            tmp.file(&format!("{dir}/smelly.rb"), "");
        }
        let config = from_yaml(
            "---\nexclude_paths:\n  - smelly_sources/smelly.rb\n  - smelly_as_well/\n  - smelly_as_well_2\n",
            tmp.path(),
        );
        assert!(config.path_excluded(Path::new("smelly_sources/smelly.rb")));
        assert!(config.path_excluded(Path::new("./smelly_sources/smelly.rb")));
        assert!(config.path_excluded(Path::new("smelly_as_well")));
        assert!(config.path_excluded(Path::new("smelly_as_well/")));
        assert!(config.path_excluded(&tmp.path().join("smelly_as_well_2")));
        // Only the paths themselves; the source locator checks ancestors.
        assert!(!config.path_excluded(Path::new("smelly_as_well/smelly.rb")));
        assert!(!config.path_excluded(Path::new("smelly_sources")));
    }

    #[test]
    fn an_excluded_path_must_exist_when_the_configuration_is_loaded() {
        let tmp = TempDir::new();
        let config = from_yaml(
            "exclude_paths:\n  - lib/legacy\n  - '**/*_spec.rb'\n",
            tmp.path(),
        );
        tmp.file("lib/legacy/a.rb", "");
        tmp.file("spec/a_spec.rb", "");
        assert!(!config.path_excluded(Path::new("lib/legacy")));
        assert!(!config.path_excluded(Path::new("spec/a_spec.rb")));

        let config = from_yaml(
            "exclude_paths:\n  - lib/legacy\n  - '**/*_spec.rb'\n",
            tmp.path(),
        );
        assert!(config.path_excluded(Path::new("lib/legacy")));
        assert!(config.path_excluded(Path::new("spec/a_spec.rb")));
    }

    /// ref: features/configuration_loading.feature:33
    #[test]
    fn finds_the_file_in_the_working_directory() {
        let tmp = TempDir::new();
        let file = tmp.file(
            ".reek.yml",
            "---\ndetectors:\n  UncommunicativeMethodName:\n    enabled: false\n",
        );
        let config = AppConfiguration::load(None, tmp.path(), None).unwrap();
        assert_eq!(config.path(), Some(file.as_path()));
        assert!(
            config
                .directive_for("smelly.rb")
                .contains_key("UncommunicativeMethodName")
        );
    }

    /// ref: features/configuration_loading.feature:49, :71
    #[test]
    fn an_explicit_file_wins_and_others_need_the_flag() {
        let tmp = TempDir::new();
        tmp.file(
            "config.reek",
            "---\ndetectors:\n  UncommunicativeMethodName:\n    enabled: false\n",
        );
        tmp.file(
            ".reek.yml",
            "---\ndetectors:\n  UncommunicativeVariableName:\n    enabled: false\n",
        );
        let explicit =
            AppConfiguration::load(Some(Path::new("config.reek")), tmp.path(), None).unwrap();
        assert_eq!(
            explicit
                .directive_for("smelly.rb")
                .keys()
                .collect::<Vec<_>>(),
            ["UncommunicativeMethodName"]
        );
        let found = AppConfiguration::load(None, tmp.path(), None).unwrap();
        assert_eq!(
            found.directive_for("smelly.rb").keys().collect::<Vec<_>>(),
            ["UncommunicativeVariableName"]
        );
    }

    /// ref: features/configuration_files/show_configuration_file.feature:36
    #[test]
    fn reports_the_file_found_further_up() {
        let tmp = TempDir::new();
        let file = tmp.file(".reek.yml", "");
        let cwd = tmp.dir("a/b");
        let config = AppConfiguration::load(None, &cwd, None).unwrap();
        assert_eq!(config.path(), Some(file.as_path()));
        assert_eq!(config.directive_for("x.rb"), Map::new());
    }

    #[test]
    fn falls_back_to_home_then_to_the_default() {
        let home = TempDir::new();
        let cwd = TempDir::new();
        if file_finder::find(None, cwd.path(), None).is_some() {
            return;
        }
        assert_eq!(
            AppConfiguration::load(None, cwd.path(), Some(home.path()))
                .unwrap()
                .path(),
            None
        );
        let file = home.file(
            ".reek.yml",
            "detectors:\n  FeatureEnvy:\n    enabled: false\n",
        );
        let config = AppConfiguration::load(None, cwd.path(), Some(home.path())).unwrap();
        assert_eq!(config.path(), Some(file.as_path()));
        assert!(config.directive_for("a.rb").contains_key("FeatureEnvy"));
    }

    #[test]
    fn a_missing_explicit_file_is_an_error() {
        let tmp = TempDir::new();
        let err =
            AppConfiguration::load(Some(Path::new("nope.reek")), tmp.path(), None).unwrap_err();
        assert_eq!(
            err.message,
            "Invalid configuration file nope.reek, error is No such file or directory - nope.reek"
        );
    }

    /// The gem's `docs/defaults.reek.yml`, every option at its default.
    ///
    /// ref: features/configuration_files/schema_validation.feature:6
    #[test]
    fn accepts_the_generated_default_configuration() {
        let config = from_yaml(
            include_str!("testdata/defaults.reek.yml"),
            Path::new("/work"),
        );
        let directive = config.directive_for("lib/a.rb");
        assert_eq!(directive.len(), crate::detectors::ALL.len());
        let reject = directive
            .get("UncommunicativeMethodName")
            .and_then(Value::as_map)
            .and_then(|o| o.get("reject"))
            .and_then(Value::as_array)
            .unwrap();
        assert!(reject.iter().all(|r| matches!(r, Value::Regex(_))));
        assert!(reject[0].matches("x"));
        assert!(!reject[0].matches("xy"));
    }

    #[test]
    fn later_sections_do_not_depend_on_order() {
        let a = from_yaml(
            "exclude_paths: []\ndetectors:\n  Attribute:\n    enabled: true\ndirectories:\n  lib:\n    Attribute:\n      enabled: false\n",
            Path::new("/work"),
        );
        assert_eq!(
            a.directive_for("lib/x.rb"),
            yaml_map("Attribute:\n  enabled: false\n")
        );
        assert_eq!(
            a.directive_for("x.rb"),
            yaml_map("Attribute:\n  enabled: true\n")
        );
    }
}
