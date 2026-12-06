//! The smell detectors and what they share.
//!
//! ref: lib/reek/smell_detectors/base_detector.rb, lib/reek/smell_configuration.rb,
//! lib/reek/detector_repository.rb
//!
//! A detector is a `Detector` value: its smell type, the context types it
//! examines, its defaults and a `sniff` function. `sniff` gets a `Sniff`,
//! which is the gem's `BaseDetector` instance: the context, the merged
//! configuration and `smell_warning`.

mod attribute;
mod boolean_parameter;
mod class_variable;
mod control_parameter;
mod data_clump;
mod duplicate_method_call;
mod feature_envy;
mod instance_variable_assumption;
mod irresponsible_module;
mod long_parameter_list;
mod long_yield_list;
mod manual_dispatch;
mod missing_safe_method;
mod module_initialize;
mod nested_iterators;
mod nil_check;
mod repeated_conditional;
mod subclassed_from_core_class;
mod too_many_constants;
mod too_many_instance_variables;
mod too_many_methods;
mod too_many_statements;
mod uncommunicative_method_name;
mod uncommunicative_module_name;
mod uncommunicative_parameter_name;
mod uncommunicative_variable_name;
mod unused_parameters;
mod unused_private_method;
mod utility_function;

#[cfg(test)]
pub(crate) mod test_support;

use crate::ast::{Kind, Node};
use crate::config::value::{Map, Value};
use crate::context::{Context, ContextTree, CtxId};
use crate::errors::ReekError;
use crate::smell_warning::SmellWarning;

/// What every detector module imports.
#[allow(unused_imports)]
pub(crate) mod prelude {
    pub(crate) use super::{Detector, Sniff, defaults};
    pub(crate) use crate::ast::{Child, Kind, Node};
    pub(crate) use crate::config::value::{Map, Value};
    pub(crate) use crate::context::{ContextKind, CtxId, Visibility};
    pub(crate) use crate::smell_warning::SmellWarning;
    pub(crate) use serde_json::json;
}

/// The option every detector has. ref: smell_configuration.rb#ENABLED_KEY
pub const ENABLED_KEY: &str = "enabled";
/// ref: base_detector.rb#EXCLUDE_KEY
pub const EXCLUDE_KEY: &str = "exclude";
/// ref: smell_configuration.rb#OVERRIDES_KEY
pub const OVERRIDES_KEY: &str = "overrides";

/// The default context types: instance and singleton methods.
///
/// ref: base_detector.rb.contexts
pub const DEF_CONTEXTS: &[Kind] = &[Kind::Def, Kind::Defs];

/// A smell detector.
#[derive(Debug)]
pub struct Detector {
    /// The detector's name, as the configuration and the reports spell it.
    pub smell_type: &'static str,
    /// The `exp` types of the contexts it examines. ref: `self.contexts`
    pub contexts: &'static [Kind],
    /// The options it adds to `enabled` and `exclude`, or overrides.
    /// ref: `self.default_config`
    pub extra_defaults: fn() -> Map,
    /// ref: `#sniff`
    pub sniff: fn(&Sniff<'_, '_>) -> Vec<SmellWarning>,
}

impl Detector {
    /// `enabled: true, exclude: []` with the detector's own options merged in.
    ///
    /// ref: base_detector.rb.default_config
    pub fn default_config(&self) -> Map {
        let mut base = Map::new();
        base.insert(ENABLED_KEY, Value::Bool(true));
        base.insert(EXCLUDE_KEY, Value::Array(Vec::new()));
        base.merged(&(self.extra_defaults)())
    }

    /// The option names a source comment may set for this detector.
    ///
    /// ref: base_detector.rb.configuration_keys
    pub fn configuration_keys(&self) -> Vec<String> {
        self.default_config().keys().map(str::to_string).collect()
    }

    /// The `.reek.yml` fragment that excludes every context a smell was found
    /// in, for `--todo`.
    ///
    /// ref: base_detector.rb.todo_configuration_for
    pub fn todo_configuration_for(&self, smells: &[&SmellWarning]) -> Map {
        let mut exclusions: Vec<Value> = self
            .default_config()
            .get(EXCLUDE_KEY)
            .and_then(Value::as_array)
            .map_or_default(<[Value]>::to_vec);
        for smell in smells {
            let v = Value::Str(smell.context.clone());
            if !exclusions.contains(&v) {
                exclusions.push(v);
            }
        }
        let mut inner = Map::new();
        inner.insert(EXCLUDE_KEY, Value::Array(exclusions));
        let mut out = Map::new();
        out.insert(self.smell_type, Value::Map(inner));
        out
    }
}

/// No options beyond `enabled` and `exclude`.
pub fn defaults() -> Map {
    Map::new()
}

/// Every detector, sorted by smell type as the gem's
/// `DetectorRepository.smell_types` sorts its classes.
pub static ALL: &[&Detector] = &[
    &attribute::DETECTOR,
    &boolean_parameter::DETECTOR,
    &class_variable::DETECTOR,
    &control_parameter::DETECTOR,
    &data_clump::DETECTOR,
    &duplicate_method_call::DETECTOR,
    &feature_envy::DETECTOR,
    &instance_variable_assumption::DETECTOR,
    &irresponsible_module::DETECTOR,
    &long_parameter_list::DETECTOR,
    &long_yield_list::DETECTOR,
    &manual_dispatch::DETECTOR,
    &missing_safe_method::DETECTOR,
    &module_initialize::DETECTOR,
    &nested_iterators::DETECTOR,
    &nil_check::DETECTOR,
    &repeated_conditional::DETECTOR,
    &subclassed_from_core_class::DETECTOR,
    &too_many_constants::DETECTOR,
    &too_many_instance_variables::DETECTOR,
    &too_many_methods::DETECTOR,
    &too_many_statements::DETECTOR,
    &uncommunicative_method_name::DETECTOR,
    &uncommunicative_module_name::DETECTOR,
    &uncommunicative_parameter_name::DETECTOR,
    &uncommunicative_variable_name::DETECTOR,
    &unused_parameters::DETECTOR,
    &unused_private_method::DETECTOR,
    &utility_function::DETECTOR,
];

/// The detector with this smell type.
pub fn lookup(smell_type: &str) -> Option<&'static Detector> {
    ALL.iter().copied().find(|d| d.smell_type == smell_type)
}

/// The detectors a `--smell` filter leaves; all of them for an empty filter.
///
/// ref: detector_repository.rb.eligible_smell_types
pub fn eligible(filter: &[String]) -> Vec<&'static Detector> {
    ALL.iter()
        .copied()
        .filter(|d| filter.is_empty() || filter.iter().any(|f| f == d.smell_type))
        .collect()
}

/// A detector's options: its defaults with the `.reek.yml` directive merged
/// in.
///
/// ref: lib/reek/smell_configuration.rb
#[derive(Debug, Clone)]
pub struct SmellConfiguration {
    options: Map,
}

impl SmellConfiguration {
    pub fn new(options: Map) -> SmellConfiguration {
        SmellConfiguration { options }
    }

    /// ref: smell_configuration.rb#enabled?
    pub fn enabled(&self) -> bool {
        self.options
            .get(ENABLED_KEY)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// The option for a context: the first matching `overrides` entry that
    /// sets it, else the option itself.
    ///
    /// ref: smell_configuration.rb#value, Overrides#for_context
    pub fn value(&self, key: &str, tree: &ContextTree<'_>, ctx: CtxId) -> Value {
        if let Some(overrides) = self.options.get(OVERRIDES_KEY).and_then(Value::as_map) {
            for (pattern, conf) in overrides.iter() {
                if !tree.matches(ctx, &[Value::Str(pattern.clone())]) {
                    continue;
                }
                if let Some(v) = conf.as_map().and_then(|c| c.get(key)) {
                    return v.clone();
                }
            }
        }
        self.options.get(key).cloned().unwrap_or(Value::Null)
    }
}

/// One detector examining one context: the gem's `BaseDetector` instance.
#[derive(Debug)]
pub struct Sniff<'t, 'a> {
    pub tree: &'t ContextTree<'a>,
    pub ctx: CtxId,
    smell_type: &'static str,
    config: SmellConfiguration,
    /// `config_for(context)`: the options source comments set.
    comment_config: Map,
}

impl<'t, 'a> Sniff<'t, 'a> {
    /// The context being examined. ref: base_detector.rb#context
    pub fn context(&self) -> &'t Context<'a> {
        self.tree.get(self.ctx)
    }

    /// The context's code. ref: base_detector.rb#expression
    pub fn exp(&self) -> &'a Node {
        self.tree.get(self.ctx).exp
    }

    /// ref: base_detector.rb#source_line
    pub fn source_line(&self) -> u32 {
        self.exp().line()
    }

    /// The context's full name, as warnings report it.
    pub fn full_name(&self) -> String {
        self.tree.full_name(self.ctx)
    }

    /// An option for this context: a source comment's value when it is
    /// truthy, else the configured one.
    ///
    /// ref: base_detector.rb#value (`config_for(ctx)[key] || config.value(key, ctx)`)
    pub fn value(&self, key: &str) -> Value {
        match self.comment_config.get(key) {
            Some(v) if !matches!(v, Value::Null | Value::Bool(false)) => v.clone(),
            _ => self.config.value(key, self.tree, self.ctx),
        }
    }

    /// An integer option. Non-integers read as 0.
    pub fn int_value(&self, key: &str) -> i64 {
        self.value(key).as_int().unwrap_or(0)
    }

    /// A list option, as `Array(value(key, context))`: a single value
    /// becomes a one-element list.
    pub fn array_value(&self, key: &str) -> Vec<Value> {
        match self.value(key) {
            Value::Array(items) => items,
            Value::Null => Vec::new(),
            other => vec![other],
        }
    }

    /// ref: base_detector.rb#smell_warning
    pub fn smell_warning(
        &self,
        lines: Vec<u32>,
        message: impl Into<String>,
        parameters: Vec<(&str, serde_json::Value)>,
    ) -> SmellWarning {
        SmellWarning {
            smell_type: self.smell_type.to_string(),
            source: self.exp().source().to_string(),
            context: self.full_name(),
            lines,
            message: message.into(),
            parameters: parameters
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        }
    }
}

/// Runs one detector on one context.
///
/// ref: base_detector.rb#run, #enabled?, #exception?
///
/// # Errors
///
/// A malformed `:reek:` comment on the context or an ancestor.
pub fn run(
    detector: &Detector,
    directive: Option<&Map>,
    tree: &ContextTree<'_>,
    ctx: CtxId,
) -> Result<Vec<SmellWarning>, ReekError> {
    let options = match directive {
        Some(d) => detector.default_config().merged(d),
        None => detector.default_config(),
    };
    let config = SmellConfiguration::new(options);
    let comment_config = tree.config_for(ctx, detector.smell_type)?;
    let sniff = Sniff {
        tree,
        ctx,
        smell_type: detector.smell_type,
        config,
        comment_config,
    };
    let enabled = sniff.config.enabled()
        && sniff.comment_config.get(ENABLED_KEY) != Some(&Value::Bool(false));
    if !enabled {
        return Ok(Vec::new());
    }
    let exclude = sniff.array_value(EXCLUDE_KEY);
    if tree.matches(ctx, &exclude) {
        return Ok(Vec::new());
    }
    Ok((detector.sniff)(&sniff))
}
