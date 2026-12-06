//! The context tree: one node per module, class, method, attribute and call
//! site that detectors examine.
//!
//! ref: lib/reek/context/*.rb
//!
//! The gem's contexts are a class hierarchy with mutable parent links. Here
//! they are one `Context` struct in an arena (`ContextTree`), told apart by
//! `ContextKind`, and linked by index. What a subclass overrides in the gem is
//! a `match` on the kind here; each one cites the method it ports.

mod builder;

pub use builder::build;

use crate::ast::{Kind, Node};
use crate::code_comment::CodeComment;
use crate::config::value::Map;
use crate::errors::ReekError;
use std::cell::OnceCell;

/// An index into `ContextTree::contexts`.
pub type CtxId = usize;

/// The context classes the gem's `ContextBuilder` instantiates.
///
/// `ClassContext` is absent because the builder never creates one: it opens a
/// `ModuleContext` for `class` nodes too (context_builder.rb, `alias
/// process_class process_module`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextKind {
    /// ref: context/root_context.rb
    Root,
    /// A `module`, `class`, or `Foo = Class.new`-style casgn.
    /// ref: context/module_context.rb
    Module,
    /// `class << self`. Not part of the tree: its children are appended to
    /// its parent as well. ref: context/ghost_context.rb
    Ghost,
    /// `refine Foo do ... end`. ref: context/refinement_context.rb
    Refinement,
    /// ref: context/method_context.rb
    Method,
    /// ref: context/singleton_method_context.rb
    SingletonMethod,
    /// ref: context/attribute_context.rb
    Attribute,
    /// ref: context/singleton_attribute_context.rb
    SingletonAttribute,
    /// A call inside a method. ref: context/send_context.rb
    Send,
}

impl ContextKind {
    /// Whether the gem's class for this kind is (a subclass of) `ModuleContext`.
    pub fn is_module_like(self) -> bool {
        matches!(
            self,
            ContextKind::Module | ContextKind::Ghost | ContextKind::Refinement
        )
    }

    /// Whether the gem's class is (a subclass of) `MethodContext`.
    pub fn is_method_like(self) -> bool {
        matches!(self, ContextKind::Method | ContextKind::SingletonMethod)
    }

    /// Whether the gem's class is (a subclass of) `AttributeContext`.
    pub fn is_attribute_like(self) -> bool {
        matches!(
            self,
            ContextKind::Attribute | ContextKind::SingletonAttribute
        )
    }
}

/// A method's or attribute's visibility.
///
/// ref: context/visibility_tracker.rb#VISIBILITY_MODIFIERS
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
    Protected,
    ModuleFunction,
}

impl Visibility {
    /// The visibility a modifier call sets, for the four modifiers.
    pub fn from_modifier(name: &str) -> Option<Visibility> {
        match name {
            "public" => Some(Visibility::Public),
            "private" => Some(Visibility::Private),
            "protected" => Some(Visibility::Protected),
            "module_function" => Some(Visibility::ModuleFunction),
            _ => None,
        }
    }
}

/// The references a method makes to objects, by name and line.
///
/// ref: lib/reek/ast/object_refs.rb
#[derive(Debug, Clone, Default)]
pub struct ObjectRefs {
    /// Insertion-ordered, as the gem's Hash is: `most_popular` keeps it.
    refs: Vec<(String, Vec<Option<u32>>)>,
}

impl ObjectRefs {
    /// The name for references to `self`.
    pub const SELF: &'static str = "self";

    /// ref: object_refs.rb#record_reference
    pub fn record_reference(&mut self, name: &str, line: Option<u32>) {
        if let Some((_, lines)) = self.refs.iter_mut().find(|(n, _)| n == name) {
            lines.push(line);
        } else {
            self.refs.push((name.to_string(), vec![line]));
        }
    }

    /// The names referenced most often, with their lines.
    ///
    /// ref: object_refs.rb#most_popular
    pub fn most_popular(&self) -> Vec<(&str, &[Option<u32>])> {
        let max = self.refs.iter().map(|(_, l)| l.len()).max().unwrap_or(0);
        self.refs
            .iter()
            .filter(|(_, l)| l.len() == max)
            .map(|(n, l)| (n.as_str(), l.as_slice()))
            .collect()
    }

    /// ref: object_refs.rb#references_to
    pub fn references_to(&self, name: &str) -> &[Option<u32>] {
        self.refs
            .iter()
            .find(|(n, _)| n == name)
            .map_or(&[], |(_, l)| l.as_slice())
    }

    /// ref: object_refs.rb#self_is_max?
    pub fn self_is_max(&self) -> bool {
        self.refs.is_empty() || self.most_popular().iter().any(|(n, _)| *n == Self::SELF)
    }

    pub fn is_empty(&self) -> bool {
        self.refs.is_empty()
    }
}

/// One context.
#[derive(Debug)]
pub struct Context<'a> {
    pub kind: ContextKind,
    /// The code the context describes. For an attribute, the attribute's
    /// argument (`:foo` in `attr_writer :foo`).
    pub exp: &'a Node,
    pub parent: Option<CtxId>,
    pub children: Vec<CtxId>,
    /// ref: context/statement_counter.rb
    pub statement_count: i64,
    pub refs: ObjectRefs,
    /// Methods and attributes only.
    pub visibility: Visibility,
    /// Module-like contexts: the visibility a bare `private` set.
    /// ref: context/visibility_tracker.rb#tracked_visibility
    pub tracked_visibility: Visibility,
    /// Methods: the AST node the `def` hangs off, for `private def foo`.
    pub parent_exp: Option<&'a Node>,
    /// Attributes: the `attr_writer` call.
    pub send_expression: Option<&'a Node>,
    /// Send contexts: the method called.
    pub send_name: String,
    comment_config: OnceCell<Result<Map, ReekError>>,
}

impl<'a> Context<'a> {
    fn new(kind: ContextKind, exp: &'a Node) -> Context<'a> {
        Context {
            kind,
            exp,
            parent: None,
            children: Vec::new(),
            statement_count: 0,
            refs: ObjectRefs::default(),
            visibility: Visibility::Public,
            tracked_visibility: Visibility::Public,
            parent_exp: None,
            send_expression: None,
            send_name: String::new(),
            comment_config: OnceCell::new(),
        }
    }

    /// The node type detectors select contexts by; `None` for the root.
    ///
    /// ref: code_context.rb (`delegate [:name, :type] => :exp`), root_context.rb#type
    pub fn type_(&self) -> Option<Kind> {
        match self.kind {
            ContextKind::Root => None,
            _ => Some(self.exp.kind),
        }
    }

    /// ref: code_context.rb (`delegate :name => :exp`), send_context.rb#name
    pub fn name(&self) -> String {
        match self.kind {
            ContextKind::Send => self.send_name.clone(),
            _ => self.exp.name().into_owned(),
        }
    }

    /// The nodes of `types` in this context's code, not descending into
    /// nested classes, modules or `ignored` types.
    ///
    /// ref: code_context.rb#local_nodes
    pub fn local_nodes(&self, types: &[Kind], ignored: &[Kind]) -> Vec<&'a Node> {
        let mut ignoring: Vec<Kind> = ignored.to_vec();
        for k in [Kind::Class, Kind::Module] {
            if !ignoring.contains(&k) {
                ignoring.push(k);
            }
        }
        self.exp.each_node(types, &ignoring)
    }

    /// ref: singleton_method_context.rb, code_context.rb#singleton_method?
    pub fn singleton_method(&self) -> bool {
        self.kind == ContextKind::SingletonMethod
    }

    /// ref: method_context.rb, attribute_context.rb#instance_method?
    pub fn instance_method(&self) -> bool {
        matches!(self.kind, ContextKind::Method | ContextKind::Attribute)
    }

    /// ref: method_context.rb#module_function?
    pub fn module_function(&self) -> bool {
        self.kind == ContextKind::Method && self.visibility == Visibility::ModuleFunction
    }

    /// ref: method_context.rb#non_public_visibility?
    pub fn non_public_visibility(&self) -> bool {
        self.visibility != Visibility::Public
    }

    /// ref: method_context.rb#references_self?
    pub fn references_self(&self) -> bool {
        self.exp.depends_on_instance()
    }

    /// ref: method_context.rb#uses_param?
    pub fn uses_param(&self, param: &Node) -> bool {
        let name = param.name();
        self.local_nodes(&[Kind::Lvar, Kind::Lvasgn], &[])
            .iter()
            .any(|n| n.name() == name)
    }

    /// ref: method_context.rb#unused_params
    pub fn unused_params(&self) -> Vec<&'a Node> {
        self.exp
            .arguments()
            .into_iter()
            .filter(|p| !(p.anonymous_splat() || p.marked_unused() || self.uses_param(p)))
            .collect()
    }

    /// ref: method_context.rb#uses_super_with_implicit_arguments?
    pub fn uses_super_with_implicit_arguments(&self) -> bool {
        self.exp
            .body()
            .is_some_and(|b| b.contains_nested_node(Kind::Zsuper))
    }

    /// The optional parameters, as `[name, default value]` pairs.
    ///
    /// ref: method_context.rb#default_assignments
    pub fn default_assignments(&self) -> Vec<(&'a str, Option<&'a Node>)> {
        self.exp
            .parameters()
            .into_iter()
            .filter(|p| p.optional_argument())
            .map(|p| (p.child_str(0).unwrap_or(""), p.child(1)))
            .collect()
    }

    /// ref: code_context.rb#number_of_statements
    pub fn number_of_statements(&self) -> i64 {
        self.statement_count
    }

    /// The `def` nodes in the module body. ref: module_context.rb#node_instance_methods
    pub fn node_instance_methods(&self) -> Vec<&'a Node> {
        self.local_nodes(&[Kind::Def], &[])
    }

    /// ref: module_context.rb#descriptively_commented?
    pub fn descriptively_commented(&self) -> bool {
        CodeComment::descriptive(&self.exp.leading_comment())
    }

    /// A module holding only constants, classes and modules.
    ///
    /// ref: module_context.rb#namespace_module?
    pub fn namespace_module(&self) -> bool {
        if self.exp.is(Kind::Casgn) {
            return false;
        }
        let children = self.exp.direct_children();
        !children.is_empty()
            && children
                .iter()
                .all(|c| matches!(c.kind, Kind::Casgn | Kind::Class | Kind::Module))
    }

    /// This context's own comment, as `CodeContext#full_comment` and the
    /// subclasses' overrides give it.
    fn own_full_comment(&self) -> String {
        match self.kind {
            ContextKind::Method | ContextKind::SingletonMethod => {
                let own = self.exp.full_comment();
                if !own.is_empty() {
                    return own;
                }
                self.parent_exp.map_or_default(Node::full_comment)
            }
            ContextKind::Attribute | ContextKind::SingletonAttribute => {
                self.send_expression.map_or_default(Node::full_comment)
            }
            _ => self.exp.full_comment(),
        }
    }
}

/// The contexts of one source, root first.
#[derive(Debug)]
pub struct ContextTree<'a> {
    pub contexts: Vec<Context<'a>>,
}

impl<'a> ContextTree<'a> {
    pub const ROOT: CtxId = 0;

    pub fn get(&self, id: CtxId) -> &Context<'a> {
        &self.contexts[id]
    }

    /// Every context reachable from the root through `children`, depth first,
    /// parent before child. `Ghost` contexts are never reached.
    ///
    /// ref: code_context.rb#each
    pub fn each(&self) -> Vec<CtxId> {
        let mut out = Vec::new();
        self.each_from(Self::ROOT, &mut out);
        out
    }

    fn each_from(&self, id: CtxId, out: &mut Vec<CtxId>) {
        out.push(id);
        for &child in &self.contexts[id].children {
            self.each_from(child, out);
        }
    }

    /// ref: code_context.rb#full_name, root_context.rb, refinement_context.rb
    pub fn full_name(&self, id: CtxId) -> String {
        let ctx = &self.contexts[id];
        match ctx.kind {
            ContextKind::Root => String::new(),
            ContextKind::Refinement => ctx
                .exp
                .call()
                .and_then(|c| c.args().first().map(|a| a.name().into_owned()))
                .unwrap_or_default(),
            _ => {
                let outer = ctx.parent.map_or_default(|p| self.full_name(p));
                ctx.exp.full_name(&outer)
            }
        }
    }

    /// Whether any candidate String or Regexp matches the context's full name.
    ///
    /// ref: code_context.rb#matches?
    pub fn matches(&self, id: CtxId, candidates: &[crate::config::value::Value]) -> bool {
        let name = self.full_name(id);
        candidates.iter().any(|c| c.matches(&name))
    }

    /// The options a detector gets from source comments here and above.
    ///
    /// ref: code_context.rb#config_for
    ///
    /// # Errors
    ///
    /// A malformed `:reek:` comment on this context or any ancestor.
    pub fn config_for(&self, id: CtxId, smell_type: &str) -> Result<Map, ReekError> {
        let ctx = &self.contexts[id];
        let parent = match ctx.parent {
            Some(p) => self.config_for(p, smell_type)?,
            None => Map::new(),
        };
        let own = self.comment_config(id)?;
        Ok(match own.get(smell_type).and_then(|v| v.as_map()) {
            Some(options) => parent.merged(options),
            None => parent,
        })
    }

    /// The detector options in this context's own comment, parsed once.
    ///
    /// ref: code_context.rb#configuration_via_code_commment
    fn comment_config(&self, id: CtxId) -> Result<&Map, ReekError> {
        let ctx = &self.contexts[id];
        ctx.comment_config
            .get_or_init(|| {
                let comment = ctx.own_full_comment();
                CodeComment::parse(&comment, ctx.exp.line(), ctx.exp.source()).map(|c| c.config)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// The instance methods and attributes defined directly in a module.
    ///
    /// ref: module_context.rb#defined_instance_methods
    pub fn defined_instance_methods(
        &self,
        id: CtxId,
        visibility: Option<Visibility>,
    ) -> Vec<CtxId> {
        self.contexts[id]
            .children
            .iter()
            .copied()
            .filter(|&c| self.contexts[c].instance_method())
            .filter(|&c| visibility.is_none_or(|v| self.contexts[c].visibility == v))
            .collect()
    }

    /// The calls made in the module's instance methods.
    ///
    /// ref: module_context.rb#instance_method_calls
    pub fn instance_method_calls(&self, id: CtxId) -> Vec<CtxId> {
        self.defined_instance_methods(id, None)
            .into_iter()
            .flat_map(|m| self.contexts[m].children.iter().copied())
            .filter(|&c| self.contexts[c].kind == ContextKind::Send)
            .collect()
    }

    /// The Symbols passed to `method(...)` in the module's instance methods.
    ///
    /// ref: module_context.rb#instance_method_names_via_to_call,
    /// send_context.rb#method_name_called_to_call
    pub fn instance_method_names_via_to_call(&self, id: CtxId) -> Vec<String> {
        self.instance_method_calls(id)
            .into_iter()
            .filter(|&c| self.contexts[c].send_name == "method")
            .flat_map(|c| {
                self.contexts[c]
                    .local_nodes(&[Kind::Sym], &[])
                    .into_iter()
                    .map(|n| n.name().into_owned())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_refs_track_the_most_popular_names() {
        let mut refs = ObjectRefs::default();
        assert!(refs.self_is_max());
        refs.record_reference("a", Some(1));
        refs.record_reference(ObjectRefs::SELF, None);
        refs.record_reference("a", Some(3));
        assert!(!refs.self_is_max());
        assert_eq!(refs.most_popular(), vec![("a", &[Some(1), Some(3)][..])]);
        refs.record_reference(ObjectRefs::SELF, None);
        assert!(refs.self_is_max());
        assert_eq!(refs.references_to("b"), &[] as &[Option<u32>]);
    }
}
