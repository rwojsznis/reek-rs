//! The same group of parameters taken by several methods of a class or
//! module.
//!
//! ref: lib/reek/smell_detectors/data_clump.rb

use super::prelude::*;
use std::collections::{HashMap, HashSet};

/// More than this many methods must take a clump. ref: data_clump.rb#MAX_COPIES_KEY
const MAX_COPIES_KEY: &str = "max_copies";
const DEFAULT_MAX_COPIES: i64 = 2;

/// A clump has at least this many parameters. ref: data_clump.rb#MIN_CLUMP_SIZE_KEY
const MIN_CLUMP_SIZE_KEY: &str = "min_clump_size";
const DEFAULT_MIN_CLUMP_SIZE: i64 = 2;

pub(super) static DETECTOR: Detector = Detector {
    smell_type: "DataClump",
    contexts: &[Kind::Class, Kind::Module],
    extra_defaults,
    sniff,
};

/// ref: data_clump.rb.default_config
fn extra_defaults() -> Map {
    let mut m = Map::new();
    m.insert(MAX_COPIES_KEY, Value::Int(DEFAULT_MAX_COPIES));
    m.insert(MIN_CLUMP_SIZE_KEY, Value::Int(DEFAULT_MIN_CLUMP_SIZE));
    m
}

/// ref: data_clump.rb#sniff
fn sniff(s: &Sniff<'_, '_>) -> Vec<SmellWarning> {
    let candidate_methods = s.context().node_instance_methods();
    let arg_names: Vec<Vec<&str>> = candidate_methods.iter().map(|m| arg_names(m)).collect();
    let clumps = candidate_clumps(
        &arg_names,
        s.int_value(MAX_COPIES_KEY),
        s.int_value(MIN_CLUMP_SIZE_KEY),
    );
    clumps
        .iter()
        .map(|clump| {
            let methods = methods_containing_clump(&candidate_methods, &arg_names, clump);
            let methods_length = methods.len();
            s.smell_warning(
                methods.iter().map(|m| m.line()).collect(),
                format!(
                    "takes parameters {} to {methods_length} methods",
                    print_clump(clump)
                ),
                vec![
                    ("parameters", json!(clump)),
                    ("count", json!(methods_length)),
                ],
            )
        })
        .collect()
}

/// ref: data_clump.rb.print_clump
fn print_clump(clump: &[&str]) -> String {
    let quoted: Vec<String> = clump.iter().map(|p| format!("'{p}'")).collect();
    format!("[{}]", quoted.join(", "))
}

/// A method's parameter names without the `&block`. The gem's list holds
/// `nil` for an anonymous `*`, `**` or `...`; every use of it drops the
/// `nil`s (`compact`, or an intersection with a clump that has none), so
/// they are left out here.
///
/// ref: methods.rb#arg_names
fn arg_names(method: &Node) -> Vec<&str> {
    method
        .arguments()
        .into_iter()
        .filter_map(|a| a.child_str(0))
        .collect()
}

/// The sorted common parameters of every `max_copies + 1` methods, the
/// large enough ones, without repeats.
///
/// ref: data_clump.rb#candidate_clumps, #common_argument_names_for
///
/// `combination` yields in lexicographic index order and `uniq` keeps the
/// first copy; the walk below makes the same list with less work. It skips
/// a branch once the common parameters so far are fewer than
/// `min_clump_size` (an intersection only shrinks, so `select` would drop
/// everything below it), and a method whose parameter set an earlier
/// sibling had (every combination below it is also below that sibling, so
/// it adds no clump, and none sooner). Generated parsers have hundreds of
/// `_reduce_N(val, _values, result)` methods.
fn candidate_clumps<'a>(
    arg_names: &[Vec<&'a str>],
    max_copies: i64,
    min_clump_size: i64,
) -> Vec<Vec<&'a str>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    // `combination(0)` makes the gem fail on `[].inject(:&)`; a negative size
    // or one above the method count yields nothing.
    let Ok(size) = usize::try_from(max_copies.saturating_add(1)) else {
        return out;
    };
    if size == 0 || size > arg_names.len() {
        return out;
    }
    let mut keep = |mut clump: Vec<&'a str>| {
        clump.sort_unstable();
        if len_at_least(clump.len(), min_clump_size) && seen.insert(clump.clone()) {
            out.push(clump);
        }
    };
    if size == 1 {
        // `[names].inject(:&)` is `names` itself: no intersection, so no
        // de-duplication either.
        for names in arg_names {
            keep(names.clone());
        }
        return out;
    }
    let set_ids = set_ids(arg_names);
    let mut walk = Walk {
        methods: arg_names.iter().zip(set_ids).collect(),
        min_clump_size,
        keep: &mut keep,
    };
    walk.combinations(0, size, None);
    out
}

/// One id per method, the same for methods whose parameter names are the
/// same set.
fn set_ids(arg_names: &[Vec<&str>]) -> Vec<usize> {
    let mut ids: HashMap<Vec<&str>, usize> = HashMap::new();
    arg_names
        .iter()
        .map(|names| {
            let mut set = names.clone();
            set.sort_unstable();
            set.dedup();
            let next = ids.len();
            *ids.entry(set).or_insert(next)
        })
        .collect()
}

/// The depth-first walk over the combinations for `candidate_clumps`.
struct Walk<'w, 'a, F: FnMut(Vec<&'a str>)> {
    /// Each method's parameter names and parameter set id.
    methods: Vec<(&'w Vec<&'a str>, usize)>,
    min_clump_size: i64,
    keep: &'w mut F,
}

impl<'a, F: FnMut(Vec<&'a str>)> Walk<'_, 'a, F> {
    /// Extends a combination with `remaining` more methods, from `start` on.
    /// `common` is the de-duplicated intersection so far, `None` at the root.
    fn combinations(&mut self, start: usize, remaining: usize, common: Option<&[&'a str]>) {
        let n = self.methods.len();
        let Some(last_start) = (n + 1).checked_sub(remaining) else {
            return;
        };
        let mut explored = HashSet::new();
        for i in start..last_start {
            let Some(&(names, set_id)) = self.methods.get(i) else {
                return;
            };
            if !explored.insert(set_id) {
                continue;
            }
            let next: Vec<&'a str> = match common {
                None => ruby_and(names, names),
                Some(common) => ruby_and(common, names),
            };
            if !len_at_least(next.len(), self.min_clump_size) {
                continue;
            }
            if remaining == 1 {
                (self.keep)(next);
            } else {
                self.combinations(i + 1, remaining - 1, Some(&next));
            }
        }
    }
}

/// Ruby's `Array#&`: the elements of `a` that are in `b`, in `a`'s order,
/// without repeats.
fn ruby_and<'a>(a: &[&'a str], b: &[&str]) -> Vec<&'a str> {
    let mut out: Vec<&'a str> = Vec::new();
    for x in a {
        if b.contains(x) && !out.contains(x) {
            out.push(x);
        }
    }
    out
}

fn len_at_least(len: usize, min: i64) -> bool {
    i64::try_from(len).map_or(true, |len| len >= min)
}

/// ref: data_clump.rb#methods_containing_clump (`clump & method.arg_names == clump`)
fn methods_containing_clump<'a>(
    candidate_methods: &[&'a Node],
    arg_names: &[Vec<&str>],
    clump: &[&str],
) -> Vec<&'a Node> {
    candidate_methods
        .iter()
        .zip(arg_names)
        .filter(|(_, names)| ruby_and(clump, names) == clump)
        .map(|(m, _)| *m)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{opts, smells, smells_with};
    use super::*;

    fn clumps(src: &str) -> Vec<(Vec<String>, Vec<u32>)> {
        smells(&DETECTOR, src)
            .into_iter()
            .map(|w| {
                let params = w.parameter("parameters").unwrap().as_array().unwrap();
                let params = params
                    .iter()
                    .map(|p| p.as_str().unwrap().to_string())
                    .collect();
                (params, w.lines)
            })
            .collect()
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn has_the_gem_defaults() {
        assert_eq!(
            DETECTOR.configuration_keys(),
            ["enabled", "exclude", "max_copies", "min_clump_size"]
        );
        let config = DETECTOR.default_config();
        assert_eq!(config.get(MAX_COPIES_KEY), Some(&Value::Int(2)));
        assert_eq!(config.get(MIN_CLUMP_SIZE_KEY), Some(&Value::Int(2)));
    }

    /// ref: spec/reek/smell_detectors/data_clump_spec.rb:7
    #[test]
    fn reports_the_right_values() {
        let src = "
      class Alfa
        def bravo  (echo, foxtrot); end
        def charlie(echo, foxtrot); end
        def delta  (echo, foxtrot); end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        let w = &found[0];
        assert_eq!(w.smell_type, "DataClump");
        assert_eq!(w.lines, vec![3, 4, 5]);
        assert_eq!(w.context, "Alfa");
        assert_eq!(
            w.message,
            "takes parameters ['echo', 'foxtrot'] to 3 methods"
        );
        assert_eq!(w.source, "string");
        assert_eq!(
            w.parameters,
            vec![
                ("parameters".to_string(), json!(["echo", "foxtrot"])),
                ("count".to_string(), json!(3)),
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/data_clump_spec.rb:25
    #[test]
    fn does_count_all_occurrences() {
        let src = "
      class Alfa
        def bravo  (echo, foxtrot); end
        def charlie(echo, foxtrot); end
        def delta  (echo, foxtrot); end

        def golf (juliett, kilo); end
        def hotel(juliett, kilo); end
        def india(juliett, kilo); end
      end
";
        assert_eq!(
            clumps(src),
            [
                (strings(&["echo", "foxtrot"]), vec![3, 4, 5]),
                (strings(&["juliett", "kilo"]), vec![7, 8, 9]),
            ]
        );
    }

    /// ref: spec/reek/smell_detectors/data_clump_spec.rb:43
    #[test]
    fn detects_clumps_mixed_among_other_methods() {
        let src = "
      class Alfa
        def bravo  (echo, foxtrot); end
        def charlie(echo, foxtrot); end
        def dummy(param); end
        def delta  (echo, foxtrot); end
      end
";
        let found = smells(&DETECTOR, src);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![3, 4, 6]);
        assert_eq!(found[0].context, "Alfa");
        assert_eq!(
            found[0].message,
            "takes parameters ['echo', 'foxtrot'] to 3 methods"
        );
        assert_eq!(found[0].parameter("count"), Some(&json!(3)));
    }

    /// ref: spec/reek/smell_detectors/data_clump_spec.rb:62-153
    #[test]
    fn per_scope_examples() {
        for scope in ["class", "module"] {
            // :63 parameter sets < 2
            let src = format!(
                "{scope} Alfa\n  def bravo  (echo); end\n  def charlie(echo); end\n  def delta  (echo); end\nend\n"
            );
            assert_eq!(clumps(&src), vec![], "{src}");
            // :75 less than 3 methods
            let src = format!(
                "{scope} Alfa\n  def bravo  (echo, foxtrot); end\n  def charlie(echo, foxtrot); end\nend\n"
            );
            assert_eq!(clumps(&src), vec![], "{src}");
            // :86 the order of arguments does not matter
            let src = format!(
                "{scope} Alfa\n  def bravo  (echo, foxtrot); end\n  def charlie(foxtrot, echo); end # <- This is the swapped one!\n  def delta  (echo, foxtrot); end\nend\n"
            );
            assert_eq!(
                clumps(&src),
                [(strings(&["echo", "foxtrot"]), vec![2, 3, 4])],
                "{src}"
            );
            // :100 alphabetical order even if never used that way
            let src = format!(
                "{scope} Alfa\n  def bravo  (foxtrot, echo); end\n  def charlie(foxtrot, echo); end\n  def delta  (foxtrot, echo); end\nend\n"
            );
            assert_eq!(
                clumps(&src),
                [(strings(&["echo", "foxtrot"]), vec![2, 3, 4])],
                "{src}"
            );
            // :114 parameter sets > 2
            let src = format!(
                "{scope} Alfa\n  def bravo  (echo, foxtrot, golf); end\n  def charlie(echo, foxtrot, golf); end\n  def delta  (echo, foxtrot, golf); end\nend\n"
            );
            assert_eq!(
                clumps(&src),
                [(strings(&["echo", "foxtrot", "golf"]), vec![2, 3, 4])],
                "{src}"
            );
            // :128 clumps smaller than the total number of parameters
            let src = format!(
                "# Total number of parameters is 3 but the clump size is 2.\n{scope} Alfa\n  def bravo  (echo,  foxtrot, golf);    end\n  def charlie(echo,  golf,    foxtrot); end\n  def delta  (hotel, echo,    foxtrot); end\nend\n"
            );
            assert_eq!(
                clumps(&src),
                [(strings(&["echo", "foxtrot"]), vec![3, 4, 5])],
                "{src}"
            );
            // :142 anonymous parameters are ignored
            let src = format!(
                "{scope} Alfa\n  def bravo  (echo, foxtrot, *); end\n  def charlie(echo, foxtrot, *); end\n  def delta  (echo, foxtrot, *); end\nend\n"
            );
            assert_eq!(
                clumps(&src),
                [(strings(&["echo", "foxtrot"]), vec![2, 3, 4])],
                "{src}"
            );
        }
    }

    /// Overlapping clumps come out once each, and a method counts for every
    /// clump it takes.
    #[test]
    fn overlapping_clumps() {
        let src = "
class Alfa
  def a(x, y, z); end
  def b(x, y, z); end
  def c(x, y); end
  def d(x, y, z); end
end
";
        // Sorted by message, as the examiner sorts.
        assert_eq!(
            clumps(src),
            [
                (strings(&["x", "y", "z"]), vec![3, 4, 6]),
                (strings(&["x", "y"]), vec![3, 4, 5, 6]),
            ]
        );
    }

    /// The clumps come in the order the gem's `combination` and `uniq` give,
    /// with methods of equal parameter sets skipped as siblings.
    #[test]
    fn candidate_clumps_keep_the_gem_order() {
        let names = |v: &[&'static str]| v.to_vec();
        let arg_names = vec![
            names(&["a", "b", "c"]),
            names(&["c", "b", "a"]),
            names(&["a", "b"]),
            names(&["b", "c", "d"]),
            names(&["a", "b", "c", "d"]),
            names(&["c", "d"]),
        ];
        // [0,1,2]=ab [0,1,3]=bc [0,1,4]=abc [0,1,5]=c [0,2,3]=b ... [3,4,5]=cd
        assert_eq!(
            candidate_clumps(&arg_names, 2, 2),
            [
                names(&["a", "b"]),
                names(&["b", "c"]),
                names(&["a", "b", "c"]),
                names(&["c", "d"]),
            ]
        );
        for k in 1..=6 {
            for min in 0..=3 {
                assert_eq!(
                    candidate_clumps(&arg_names, k - 1, min),
                    brute_force(&arg_names, usize::try_from(k).unwrap(), min),
                    "k={k} min={min}"
                );
            }
        }
    }

    /// The gem's algorithm, verbatim: every combination, in order, then
    /// `select` and `uniq`.
    fn brute_force<'a>(arg_names: &[Vec<&'a str>], k: usize, min: i64) -> Vec<Vec<&'a str>> {
        fn combos(
            n: usize,
            k: usize,
            start: usize,
            cur: &mut Vec<usize>,
            out: &mut Vec<Vec<usize>>,
        ) {
            if cur.len() == k {
                out.push(cur.clone());
                return;
            }
            for i in start..n {
                cur.push(i);
                combos(n, k, i + 1, cur, out);
                cur.pop();
            }
        }
        let mut all = Vec::new();
        combos(arg_names.len(), k, 0, &mut Vec::new(), &mut all);
        let mut out: Vec<Vec<&str>> = Vec::new();
        for combo in all {
            let mut common = arg_names[combo[0]].clone();
            for &i in &combo[1..] {
                common = ruby_and(&common, &arg_names[i]);
            }
            common.sort_unstable();
            if i64::try_from(common.len()).unwrap() >= min && !out.contains(&common) {
                out.push(common);
            }
        }
        out
    }

    /// `max_copies` and `min_clump_size` come from the configuration.
    #[test]
    fn honours_the_options() {
        let src = "
class Alfa
  def a(x, y); end
  def b(x, y); end
  def c(x); end
end
";
        let found = smells_with(&DETECTOR, src, &opts(&[(MAX_COPIES_KEY, Value::Int(1))]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lines, vec![3, 4]);
        let found = smells_with(
            &DETECTOR,
            src,
            &opts(&[
                (MAX_COPIES_KEY, Value::Int(1)),
                (MIN_CLUMP_SIZE_KEY, Value::Int(1)),
            ]),
        );
        assert_eq!(
            found.iter().map(|w| w.message.as_str()).collect::<Vec<_>>(),
            [
                "takes parameters ['x', 'y'] to 2 methods",
                "takes parameters ['x'] to 3 methods",
            ]
        );
    }

    /// With `max_copies: 0` each method alone is a combination, and nothing
    /// removes a repeated `_`; `clump & names` does, so no method takes it.
    #[test]
    fn single_method_combinations_keep_repeats() {
        let src = "class Alfa\n  def a(_, _); end\nend\n";
        let found = smells_with(&DETECTOR, src, &opts(&[(MAX_COPIES_KEY, Value::Int(0))]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, "takes parameters ['_', '_'] to 0 methods");
        assert_eq!(found[0].lines, Vec::<u32>::new());
    }

    #[test]
    fn negative_max_copies_finds_nothing() {
        let src = "class Alfa\n  def a(x, y); end\nend\n";
        let found = smells_with(&DETECTOR, src, &opts(&[(MAX_COPIES_KEY, Value::Int(-1))]));
        assert_eq!(found, vec![]);
    }
}
