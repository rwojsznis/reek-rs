//! Ruby's `Dir[pattern]`, for `exclude_paths`.
//!
//! ref: Ruby's dir.c (`Dir.glob` with no flags)
//!
//! What it supports: `*`, `?`, `[set]` (with `!` or `^` to negate, and
//! ranges), `{a,b}` (nested), `**/` for any depth of directories, `\` to
//! escape, and a trailing `/` for directories only. As in Ruby, a wildcard
//! does not match a leading dot, `**/` does not enter hidden directories or
//! follow symlinks, and the matches keep the pattern's own spelling
//! (`./lib`, `lib//a.rb`, `dir/`).

use std::path::{Path, PathBuf};

/// The paths `pattern` matches, relative to `cwd` unless the pattern is
/// absolute. Each is spelled as the pattern spells it.
pub(crate) fn glob(pattern: &str, cwd: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for pattern in expand_braces(pattern) {
        glob_one(&pattern, cwd, &mut out);
    }
    out
}

fn glob_one(pattern: &str, cwd: &Path, out: &mut Vec<String>) {
    if pattern.is_empty() {
        return;
    }
    let (root, rest) = match pattern.strip_prefix('/') {
        Some(rest) => ("/", rest),
        None => ("", pattern),
    };
    if rest.is_empty() {
        out.push(root.to_string());
        return;
    }
    let (rest, dir_only) = match rest.strip_suffix('/') {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let segments: Vec<&str> = rest.split('/').collect();
    let walk = Walk { cwd, dir_only };
    walk.segments(root, &segments, out);
}

struct Walk<'a> {
    cwd: &'a Path,
    /// The pattern ended in `/`.
    dir_only: bool,
}

impl Walk<'_> {
    /// Matches `segments` below `prefix`, which is empty or ends in `/`.
    fn segments(&self, prefix: &str, segments: &[&str], out: &mut Vec<String>) {
        let Some((segment, rest)) = segments.split_first() else {
            return;
        };
        if *segment == "**" && (!rest.is_empty() || self.dir_only) {
            // `**/`: this directory, then every visible one below it.
            if !rest.is_empty() {
                self.segments(prefix, rest, out);
            } else if !prefix.is_empty() {
                out.push(prefix.to_string());
            }
            for name in self.entries(prefix, true) {
                self.segments(&format!("{prefix}{name}/"), segments, out);
            }
            return;
        }
        if !has_magic(segment) {
            self.found(format!("{prefix}{}", unescape(segment)), rest, out);
            return;
        }
        let mut names = self.entries(prefix, false);
        // Ruby lets a pattern that starts with a dot match `.` (not `..`).
        if segment.starts_with('.') {
            names.insert(0, ".".to_string());
        }
        for name in names {
            if fnmatch(segment, &name) {
                self.found(format!("{prefix}{name}"), rest, out);
            }
        }
    }

    /// `candidate` matched one segment: it is a match if it was the last one,
    /// else the walk goes on inside it.
    fn found(&self, candidate: String, rest: &[&str], out: &mut Vec<String>) {
        let path = self.fs_path(&candidate);
        if !rest.is_empty() {
            if path.is_dir() {
                self.segments(&format!("{candidate}/"), rest, out);
            }
        } else if self.dir_only {
            if path.is_dir() {
                out.push(format!("{candidate}/"));
            }
        } else if path.exists() {
            out.push(candidate);
        }
    }

    fn fs_path(&self, spelled: &str) -> PathBuf {
        if spelled.is_empty() {
            self.cwd.to_path_buf()
        } else if spelled.starts_with('/') {
            PathBuf::from(spelled)
        } else {
            self.cwd.join(spelled)
        }
    }

    /// The names in the directory `prefix`, sorted; only visible
    /// directories that are not symlinks when `dirs_for_double_star`.
    fn entries(&self, prefix: &str, dirs_for_double_star: bool) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.fs_path(prefix)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|entry| !dirs_for_double_star || entry.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !dirs_for_double_star || !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }
}

/// Whether a segment has a wildcard that is not escaped.
fn has_magic(segment: &str) -> bool {
    let mut escaped = false;
    for c in segment.chars() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if matches!(c, '*' | '?' | '[') {
            return true;
        }
    }
    false
}

fn unescape(segment: &str) -> String {
    let mut out = String::new();
    let mut chars = segment.chars();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(next) = chars.next()
        {
            out.push(next);
            continue;
        }
        out.push(c);
    }
    out
}

/// `{a,b}` alternatives, nested ones included, as Ruby expands them before
/// it globs.
fn expand_braces(pattern: &str) -> Vec<String> {
    let chars: Vec<char> = pattern.chars().collect();
    let Some((open, close)) = outer_braces(&chars) else {
        return vec![pattern.to_string()];
    };
    let prefix: String = chars[..open].iter().collect();
    let suffix: String = chars[close + 1..].iter().collect();
    let mut alternatives = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    let mut escaped = false;
    for &c in &chars[open + 1..close] {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
        } else if c == ',' && depth == 0 {
            alternatives.push(std::mem::take(&mut current));
            continue;
        }
        current.push(c);
    }
    alternatives.push(current);
    alternatives
        .iter()
        .flat_map(|alt| expand_braces(&format!("{prefix}{alt}{suffix}")))
        .collect()
}

/// The first unescaped `{` and its matching `}`.
fn outer_braces(chars: &[char]) -> Option<(usize, usize)> {
    let mut escaped = false;
    let mut open = None;
    let mut depth = 0;
    for (i, &c) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '{' {
            if open.is_none() {
                open = Some(i);
            }
            depth += 1;
        } else if c == '}' && open.is_some() {
            depth -= 1;
            if depth == 0 {
                return open.map(|o| (o, i));
            }
        }
    }
    None
}

/// Whether one path segment matches a name. A wildcard does not match a
/// leading dot.
fn fnmatch(pattern: &str, name: &str) -> bool {
    if name.starts_with('.') && !pattern.starts_with('.') && !pattern.starts_with("\\.") {
        return false;
    }
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    matches_from(&pattern, &name)
}

fn matches_from(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    // Where to resume after the last `*`: its position and the name
    // position it has swallowed up to.
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        let step = match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
                continue;
            }
            Some('?') => Some(p + 1),
            Some('[') => match bracket(pattern, p, name[n]) {
                Some((true, next)) => Some(next),
                Some((false, _)) => None,
                None => (name[n] == '[').then_some(p + 1),
            },
            Some('\\') if p + 1 < pattern.len() => (pattern[p + 1] == name[n]).then_some(p + 2),
            Some(&c) => (c == name[n]).then_some(p + 1),
            None => None,
        };
        if let Some(next) = step {
            p = next;
            n += 1;
        } else if let Some((star_p, star_n)) = star {
            p = star_p + 1;
            n = star_n + 1;
            star = Some((star_p, star_n + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// Matches `c` against the set starting at `pattern[open]` (a `[`): whether
/// it matched and the position after the `]`, or `None` for an unclosed set.
fn bracket(pattern: &[char], open: usize, c: char) -> Option<(bool, usize)> {
    let mut i = open + 1;
    let negated = matches!(pattern.get(i), Some('!' | '^'));
    if negated {
        i += 1;
    }
    let mut matched = false;
    let mut first = true;
    loop {
        let mut low = *pattern.get(i)?;
        if low == ']' && !first {
            return Some((matched != negated, i + 1));
        }
        first = false;
        if low == '\\' {
            i += 1;
            low = *pattern.get(i)?;
        }
        let mut high = low;
        if pattern.get(i + 1) == Some(&'-') && pattern.get(i + 2).is_some_and(|h| *h != ']') {
            i += 2;
            high = *pattern.get(i)?;
            if high == '\\' {
                i += 1;
                high = *pattern.get(i)?;
            }
        }
        if low <= c && c <= high {
            matched = true;
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_support::TempDir;

    fn sample() -> TempDir {
        let tmp = TempDir::new();
        tmp.file("clean.rb", "");
        tmp.file("a.rb", "");
        tmp.file("adir/f", "");
        tmp.file("sub/deep/g.rb", "");
        tmp.file(".hidden/h.rb", "");
        tmp.file(".dotfile", "");
        tmp
    }

    fn sorted(mut v: Vec<String>) -> Vec<String> {
        v.sort();
        v
    }

    #[test]
    fn a_literal_path_matches_when_it_exists() {
        let tmp = sample();
        assert_eq!(glob("clean.rb", tmp.path()), ["clean.rb"]);
        assert_eq!(glob("./adir", tmp.path()), ["./adir"]);
        assert_eq!(glob("adir//f", tmp.path()), ["adir//f"]);
        assert_eq!(glob("adir/../clean.rb", tmp.path()), ["adir/../clean.rb"]);
        assert_eq!(glob("missing.rb", tmp.path()), Vec::<String>::new());
        assert_eq!(glob("", tmp.path()), Vec::<String>::new());
    }

    #[test]
    fn a_trailing_slash_matches_directories_only() {
        let tmp = sample();
        assert_eq!(glob("adir/", tmp.path()), ["adir/"]);
        assert_eq!(glob("clean.rb/", tmp.path()), Vec::<String>::new());
        assert_eq!(glob("adir/**/", tmp.path()), ["adir/"]);
        assert_eq!(
            sorted(glob("**/", tmp.path())),
            ["adir/", "sub/", "sub/deep/"]
        );
    }

    #[test]
    fn wildcards_skip_hidden_entries() {
        let tmp = sample();
        assert_eq!(
            sorted(glob("*", tmp.path())),
            ["a.rb", "adir", "clean.rb", "sub"]
        );
        assert_eq!(sorted(glob(".*", tmp.path())), [".", ".dotfile", ".hidden"]);
        assert_eq!(glob("a?ir", tmp.path()), ["adir"]);
        assert_eq!(glob("[a]dir", tmp.path()), ["adir"]);
        assert_eq!(glob("[!c]dir", tmp.path()), ["adir"]);
        assert_eq!(sorted(glob("[a-c]*.rb", tmp.path())), ["a.rb", "clean.rb"]);
        assert_eq!(glob("adir/**", tmp.path()), ["adir/f"]);
    }

    #[test]
    fn double_star_slash_matches_any_depth_of_visible_directories() {
        let tmp = sample();
        assert_eq!(glob("**/f", tmp.path()), ["adir/f"]);
        assert_eq!(
            sorted(glob("**/*.rb", tmp.path())),
            ["a.rb", "clean.rb", "sub/deep/g.rb"]
        );
        assert_eq!(glob("sub/**/g.rb", tmp.path()), ["sub/deep/g.rb"]);
    }

    #[test]
    fn braces_give_alternatives() {
        let tmp = sample();
        assert_eq!(sorted(glob("{adir,sub}", tmp.path())), ["adir", "sub"]);
        assert_eq!(
            sorted(glob("{a{dir,.rb},nope}", tmp.path())),
            ["a.rb", "adir"]
        );
    }

    #[test]
    fn escapes_make_a_wildcard_literal() {
        let tmp = sample();
        tmp.file("star*.rb", "");
        assert_eq!(glob("star\\*.rb", tmp.path()), ["star*.rb"]);
        assert_eq!(glob("st\\ar*", tmp.path()), ["star*.rb"]);
    }

    #[test]
    fn an_absolute_pattern_gives_absolute_paths() {
        let tmp = sample();
        let pattern = format!("{}/a*", tmp.path().display());
        assert_eq!(
            sorted(glob(&pattern, Path::new("/nonexistent"))),
            [
                format!("{}/a.rb", tmp.path().display()),
                format!("{}/adir", tmp.path().display())
            ]
        );
    }
}
