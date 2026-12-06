//! The gem's sexp extensions: per-type helpers on a node.
//!
//! ref: lib/reek/ast/sexp_extensions/*.rb
//!
//! The gem mixes one module into each node class by type. Here every helper
//! is a method on `Node` that reads the children the way that module does;
//! calling one on a node of another type answers as the gem's would for a
//! node that lacks the module, or with `None`/empty.

use super::kind::Kind;
use super::node::{Child, Node};

const ARG_KINDS: &[Kind] = &[
    Kind::Arg,
    Kind::Optarg,
    Kind::Restarg,
    Kind::Kwarg,
    Kind::Kwoptarg,
    Kind::Kwrestarg,
    Kind::Blockarg,
    Kind::Shadowarg,
    Kind::ForwardArg,
    Kind::ForwardArgs,
    Kind::Kwnilarg,
];

impl Node {
    // ----- send.rb: SendNode, Op_AsgnNode, CSendNode -------------------------

    /// `children.first` for `send`, `csend`, `op_asgn` and `defs`.
    pub fn receiver(&self) -> Option<&Node> {
        match self.kind {
            Kind::Send | Kind::Csend | Kind::OpAsgn | Kind::Defs => self.child(0),
            _ => None,
        }
    }

    /// The arguments of a call (`children[2..]`) or of a `yield` (`children`).
    /// A `nil` child is skipped; the gem's calls never hold one past index 1.
    pub fn args(&self) -> Vec<&Node> {
        match self.kind {
            Kind::Send | Kind::Csend | Kind::OpAsgn => self
                .children
                .iter()
                .skip(2)
                .filter_map(Child::as_node)
                .collect(),
            Kind::Yield => self.node_children().collect(),
            _ => Vec::new(),
        }
    }

    /// ref: send.rb#participants
    pub fn participants(&self) -> Vec<&Node> {
        let mut out: Vec<&Node> = self.receiver().into_iter().collect();
        out.extend(self.args());
        out
    }

    /// ref: send.rb#object_creation_call?
    pub fn object_creation_call(&self) -> bool {
        self.name() == "new"
    }

    /// ref: send.rb#module_creation_call?
    pub fn module_creation_call(&self) -> bool {
        let simple = self
            .receiver()
            .filter(|r| r.is(Kind::Const))
            .and_then(Node::simple_name);
        (self.object_creation_call() && matches!(simple, Some("Class" | "Struct")))
            || (self.name() == "define" && simple == Some("Data"))
    }

    /// ref: send.rb#attribute_writer?
    pub fn attribute_writer(&self) -> bool {
        matches!(&*self.name(), "attr_writer" | "attr_accessor") || self.attr_with_writable_flag()
    }

    /// `attr :foo, true`. ref: send.rb#attr_with_writable_flag?
    pub fn attr_with_writable_flag(&self) -> bool {
        self.name() == "attr" && self.args().last().is_some_and(|a| a.is(Kind::True))
    }

    // ----- constant.rb, module.rb, symbols.rb ------------------------------

    /// The last child of a `const`, as a Symbol; the name of a casgn.
    ///
    /// A module's or class's `simple_name` is `name.split('::').last` over its
    /// one-line source, which can differ from its constant's last child when
    /// the name spans lines; `UncommunicativeModuleName`, its only user,
    /// computes it from `name()` itself.
    pub fn simple_name(&self) -> Option<&str> {
        match self.kind {
            Kind::Const => self.children.last().and_then(Child::as_str),
            Kind::Casgn => self.child_str(1),
            Kind::Block => Some("block"),
            _ => None,
        }
    }

    /// ref: constant.rb#namespace
    pub fn namespace(&self) -> Option<&Node> {
        if self.is(Kind::Const) {
            self.child(0)
        } else {
            None
        }
    }

    /// `A::B` for a const with a namespace, else its simple name.
    ///
    /// ref: constant.rb#name
    pub(super) fn const_name(&self) -> String {
        let simple = self.simple_name().unwrap_or("");
        match self.namespace() {
            Some(ns) => format!("{}::{simple}", ns.format_to_ruby()),
            None => simple.to_string(),
        }
    }

    /// The name a context reports, given its parent's.
    ///
    /// ref: methods.rb#full_name, module.rb#full_name, symbols.rb#full_name
    pub fn full_name(&self, outer: &str) -> String {
        match self.kind {
            Kind::Def => join_nonempty(&[outer, &self.name()], "#"),
            Kind::Defs => {
                let prefix = if outer.is_empty() {
                    String::new()
                } else {
                    format!("{outer}#")
                };
                let receiver = self.receiver().map_or_default(|r| r.name().into_owned());
                format!("{prefix}{receiver}.{}", self.name())
            }
            Kind::Module | Kind::Class | Kind::Casgn => join_nonempty(&[outer, &self.name()], "::"),
            Kind::Sym => format!("{outer}#{}", self.name()),
            _ => outer.to_string(),
        }
    }

    /// The statements in the module's body. ref: module.rb#direct_children
    pub fn direct_children(&self) -> Vec<&Node> {
        match self.last_child() {
            Some(body) if matches!(self.kind, Kind::Module | Kind::Class) => body.statements(),
            _ => Vec::new(),
        }
    }

    /// The superclass of a `class`, or of `Foo = Class.new(Bar)`.
    ///
    /// ref: module.rb#superclass
    pub fn superclass(&self) -> Option<&Node> {
        match self.kind {
            Kind::Class => self.child(1),
            Kind::Casgn => {
                let call = self.constant_definition()?;
                if !call.module_creation_call() {
                    return None;
                }
                if call.receiver().is_some_and(|r| r.name() == "Class") {
                    call.args().first().copied()
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// `Foo = Class.new`, `Foo = Struct.new(...) do ... end`, `Foo = Data.define`.
    ///
    /// ref: module.rb#defines_module?
    pub fn defines_module(&self) -> bool {
        self.constant_definition()
            .is_some_and(Node::module_creation_call)
    }

    /// The value a `casgn` assigns. ref: module.rb#value
    pub fn casgn_value(&self) -> Option<&Node> {
        if self.is(Kind::Casgn) {
            self.child(2)
        } else {
            None
        }
    }

    fn constant_definition(&self) -> Option<&Node> {
        let value = self.casgn_value()?;
        match value.kind {
            Kind::Block => value.child(0).filter(|c| c.is(Kind::Send)),
            Kind::Send => Some(value),
            _ => None,
        }
    }

    // ----- methods.rb: DefNode, DefsNode -----------------------------------

    /// The `args` node of a `def` or `defs`.
    pub fn argslist(&self) -> Option<&Node> {
        match self.kind {
            Kind::Def => self.child(1),
            Kind::Defs => self.child(2),
            _ => None,
        }
    }

    /// The body of a `def`, `defs` (`nil` when empty) or `when`.
    pub fn body(&self) -> Option<&Node> {
        match self.kind {
            Kind::Def => self.child(2),
            Kind::Defs => self.child(3),
            Kind::When => self.last_child(),
            _ => None,
        }
    }

    /// The flattened parameters of a method or block.
    ///
    /// ref: methods.rb#parameters (argslist.components)
    pub fn parameters(&self) -> Vec<&Node> {
        match self.kind {
            Kind::Def | Kind::Defs => self.argslist().map_or_default(Node::components),
            Kind::Block => self
                .child(1)
                .map_or_default(|a| a.node_children().collect()),
            _ => Vec::new(),
        }
    }

    /// The parameters without the `&block`. ref: methods.rb#arguments
    pub fn arguments(&self) -> Vec<&Node> {
        self.parameters()
            .into_iter()
            .filter(|p| !p.is_block_arg())
            .collect()
    }

    /// ref: methods.rb#arg_names
    pub fn arg_names(&self) -> Vec<String> {
        self.arguments()
            .iter()
            .map(|a| a.name().into_owned())
            .collect()
    }

    /// ref: methods.rb#parameter_names, block.rb#parameter_names
    pub fn parameter_names(&self) -> Vec<String> {
        self.parameters()
            .iter()
            .map(|a| a.name().into_owned())
            .collect()
    }

    /// ref: methods.rb#name_without_bang (`name.to_s.chop`)
    pub fn name_without_bang(&self) -> String {
        let mut name = self.name().into_owned();
        name.pop();
        name
    }

    /// ref: methods.rb#ends_with_bang?
    pub fn ends_with_bang(&self) -> bool {
        self.name().ends_with('!')
    }

    /// Whether the method refers to `self`, explicitly or not.
    ///
    /// ref: methods.rb#depends_on_instance?, reference_collector.rb
    pub fn depends_on_instance(&self) -> bool {
        match self.kind {
            Kind::Def => num_refs_to_self(self) > 0,
            _ => false,
        }
    }

    // ----- block.rb ----------------------------------------------------------

    /// The call a `block` hangs off. ref: block.rb#call
    pub fn call(&self) -> Option<&Node> {
        match self.kind {
            Kind::Block | Kind::Numblock | Kind::Itblock => self.child(0),
            _ => None,
        }
    }

    /// The `args` of a `block`. ref: block.rb#args
    pub fn block_args(&self) -> Option<&Node> {
        if self.is(Kind::Block) {
            self.child(1)
        } else {
            None
        }
    }

    /// The body of a `block`. ref: block.rb#block
    pub fn block_body(&self) -> Option<&Node> {
        match self.kind {
            Kind::Block | Kind::Numblock | Kind::Itblock => self.child(2),
            _ => None,
        }
    }

    /// ref: block.rb#without_block_arguments?
    pub fn without_block_arguments(&self) -> bool {
        self.block_args().is_none_or(|a| a.components().is_empty())
    }

    // ----- arguments.rb, nested_assignables.rb -----------------------------

    /// Whether the node is a parameter of any kind.
    pub fn is_arg(&self) -> bool {
        ARG_KINDS.contains(&self.kind)
    }

    /// The parameter nodes, with `mlhs` destructuring flattened.
    ///
    /// ref: nested_assignables.rb#components, arguments.rb#components
    pub fn components(&self) -> Vec<&Node> {
        match self.kind {
            Kind::Args | Kind::Mlhs => self.node_children().flat_map(Node::components).collect(),
            _ => vec![self],
        }
    }

    /// ref: arguments.rb#marked_unused?
    pub fn marked_unused(&self) -> bool {
        self.name().starts_with('_')
    }

    /// ref: arguments.rb#block?
    ///
    /// `&nil` (Ruby 3.4+, which the gem cannot parse) holds the block slot
    /// too, so `arguments` leaves it out as it does `&block`.
    pub fn is_block_arg(&self) -> bool {
        matches!(self.kind, Kind::Blockarg | Kind::Blocknilarg)
    }

    /// ref: arguments.rb#optional_argument?
    pub fn optional_argument(&self) -> bool {
        matches!(self.kind, Kind::Optarg | Kind::Kwoptarg)
    }

    /// A `*`, `**`, `...` or `**nil` that names nothing.
    ///
    /// ref: arguments.rb#anonymous_splat?
    pub fn anonymous_splat(&self) -> bool {
        match self.kind {
            Kind::Restarg | Kind::Kwrestarg => self.child_str(0).is_none(),
            Kind::ForwardArgs | Kind::ForwardArg | Kind::Kwnilarg => true,
            _ => false,
        }
    }

    // ----- begin.rb, if.rb, case.rb, logical_operators.rb, when.rb ---------

    /// ref: begin.rb#statements, node.rb#statements
    pub fn statements(&self) -> Vec<&Node> {
        match self.kind {
            Kind::Begin => self.node_children().collect(),
            _ => vec![self],
        }
    }

    /// ref: if.rb, case.rb, logical_operators.rb#condition
    pub fn condition(&self) -> Option<&Node> {
        match self.kind {
            Kind::If | Kind::Case | Kind::And | Kind::Or => self.child(0),
            _ => None,
        }
    }

    /// ref: case.rb#else_body
    pub fn else_body(&self) -> Option<&Node> {
        if self.is(Kind::Case) {
            self.last_child()
        } else {
            None
        }
    }

    /// ref: when.rb#condition_list
    pub fn condition_list(&self) -> Vec<&Node> {
        if !self.is(Kind::When) {
            return Vec::new();
        }
        let n = self.children.len().saturating_sub(1);
        self.children[..n]
            .iter()
            .filter_map(Child::as_node)
            .collect()
    }

    /// The nodes of `types` in the branches, not the condition.
    ///
    /// ref: if.rb, case.rb, logical_operators.rb, methods.rb#body_nodes
    pub fn body_nodes(&self, types: &[Kind], ignoring: &[Kind]) -> Vec<&Node> {
        let ignoring_plus: Vec<Kind> = ignoring.iter().chain(types).copied().collect();
        match self.kind {
            Kind::If => self
                .children
                .iter()
                .skip(1)
                .filter_map(Child::as_node)
                .filter(|c| !ignoring.contains(&c.kind))
                .flat_map(|c| c.each_node(types, &ignoring_plus))
                .collect(),
            Kind::Case => self
                .children
                .iter()
                .skip(1)
                .filter_map(Child::as_node)
                .flat_map(|c| c.each_node(types, &ignoring_plus))
                .collect(),
            Kind::And | Kind::Or => self
                .child(1)
                .map_or_default(|c| c.each_node(types, &ignoring_plus)),
            Kind::Def | Kind::Defs => match self.body() {
                Some(body) if !ignoring.contains(&body.kind) => {
                    body.each_node(types, &ignoring_plus)
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}

/// ref: reference_collector.rb#num_refs_to_self
pub fn num_refs_to_self(ast: &Node) -> usize {
    let explicit = ast
        .each_node(
            &[
                Kind::SelfRef,
                Kind::Super,
                Kind::Zsuper,
                Kind::Ivar,
                Kind::Ivasgn,
            ],
            &[],
        )
        .len();
    let implicit = ast
        .each_node(&[Kind::Send], &[])
        .iter()
        .filter(|n| n.receiver().is_none())
        .count();
    explicit + implicit
}

fn join_nonempty(parts: &[&str], sep: &str) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(sep)
}
