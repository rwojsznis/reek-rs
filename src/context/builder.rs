//! Builds the context tree, counts statements and records references.
//!
//! ref: lib/reek/context_builder.rb

use super::{Context, ContextKind, ContextTree, CtxId, ObjectRefs, Visibility};
use crate::ast::{Child, Kind, Node};

/// Builds the context tree for an AST.
///
/// ref: context_builder.rb#initialize, #build
pub fn build(root: &Node) -> ContextTree<'_> {
    let mut b = Builder {
        tree: ContextTree {
            contexts: vec![Context::new(ContextKind::Root, root)],
        },
        current: ContextTree::ROOT,
    };
    b.build(root, None);
    b.tree
}

struct Builder<'a> {
    tree: ContextTree<'a>,
    current: CtxId,
}

impl<'a> Builder<'a> {
    /// ref: context_builder.rb#build — dispatches on the node type.
    fn build(&mut self, exp: &'a Node, parent: Option<&'a Node>) {
        match exp.kind {
            Kind::Module | Kind::Class => self.process_module(exp),
            Kind::Sclass => self.inside_new_context(ContextKind::Ghost, exp, |b| b.process(exp)),
            Kind::Casgn => {
                if exp.defines_module() {
                    self.process_module(exp);
                } else {
                    self.process(exp);
                }
            }
            Kind::Def => self.process_def(exp, parent),
            Kind::Defs => self.process_defs(exp, parent),
            Kind::Send => self.process_send(exp),
            Kind::OpAsgn => {
                self.record_call_to(exp);
                self.process(exp);
            }
            Kind::Ivar | Kind::Ivasgn | Kind::Super => {
                self.record_use_of_self();
                self.process(exp);
            }
            Kind::SelfRef | Kind::Zsuper => self.record_use_of_self(),
            Kind::Block => self.process_block(exp),
            Kind::Begin | Kind::Kwbegin => {
                self.increase_by_count(exp.children.len());
                self.decrease_statement_count();
                self.process(exp);
            }
            Kind::If => {
                self.increase_by(exp.child(1));
                self.increase_by(exp.child(2));
                self.decrease_statement_count();
                self.process(exp);
            }
            Kind::While | Kind::Until => {
                self.increase_by(exp.child(1));
                self.decrease_statement_count();
                self.process(exp);
            }
            Kind::For => {
                self.increase_by(exp.child(2));
                self.decrease_statement_count();
                self.process(exp);
            }
            Kind::Rescue => {
                self.increase_by(exp.child(0));
                self.decrease_statement_count();
                self.process(exp);
            }
            Kind::Resbody => {
                let count = exp.children.iter().skip(1).filter(|c| !c.is_nil()).count();
                self.increase_by_count(count);
                self.process(exp);
            }
            Kind::Case => {
                self.increase_by(exp.else_body());
                self.decrease_statement_count();
                self.process(exp);
            }
            Kind::When => {
                self.increase_by(exp.body());
                self.process(exp);
            }
            _ => self.process(exp),
        }
    }

    /// ref: context_builder.rb#process
    fn process(&mut self, exp: &'a Node) {
        for child in exp.node_children() {
            self.build(child, Some(exp));
        }
    }

    /// ref: context_builder.rb#process_module
    fn process_module(&mut self, exp: &'a Node) {
        self.inside_new_context(ContextKind::Module, exp, |b| b.process(exp));
    }

    /// ref: context_builder.rb#process_def
    fn process_def(&mut self, exp: &'a Node, parent: Option<&'a Node>) {
        let kind = self.method_context_kind();
        let id = self.new_context(kind, exp);
        self.tree.contexts[id].parent_exp = parent;
        self.enter(id, |b| {
            b.increase_by(exp.body());
            b.process(exp);
        });
    }

    /// ref: context_builder.rb#process_defs
    fn process_defs(&mut self, exp: &'a Node, parent: Option<&'a Node>) {
        let id = self.new_context(ContextKind::SingletonMethod, exp);
        self.tree.contexts[id].parent_exp = parent;
        self.enter(id, |b| {
            b.increase_by(exp.body());
            b.process(exp);
        });
    }

    /// ref: context_builder.rb#process_send
    fn process_send(&mut self, exp: &'a Node) {
        self.process(exp);
        let kind = self.tree.contexts[self.current].kind;
        if kind.is_module_like() {
            self.handle_send_for_modules(exp);
        } else if kind.is_method_like() {
            self.handle_send_for_methods(exp);
        }
    }

    /// ref: context_builder.rb#process_block
    fn process_block(&mut self, exp: &'a Node) {
        self.increase_by(exp.block_body());
        if exp.call().is_some_and(|c| c.name() == "refine") {
            self.inside_new_context(ContextKind::Refinement, exp, |b| b.process(exp));
        } else {
            self.process(exp);
        }
    }

    /// ref: context_builder.rb#handle_send_for_modules
    fn handle_send_for_modules(&mut self, exp: &'a Node) {
        // The gem passes `arg.children.first` of each argument: a Symbol, a
        // String, a node or `nil`. Only a Symbol can equal a method's name,
        // and only `nil` is falsy for `names.any?`.
        let names: Vec<Option<&Child>> = exp
            .args()
            .into_iter()
            .map(|arg| arg.children.first())
            .collect();
        self.track_visibility(self.current, &exp.name(), &names);
        self.register_attributes(exp);
    }

    /// ref: context_builder.rb#handle_send_for_methods
    fn handle_send_for_methods(&mut self, exp: &'a Node) {
        let id = self.new_context(ContextKind::Send, exp);
        self.tree.contexts[id].send_name = exp.name().into_owned();
        self.record_call_to(exp);
    }

    /// ref: context_builder.rb#register_attributes
    fn register_attributes(&mut self, exp: &'a Node) {
        if !exp.attribute_writer() {
            return;
        }
        let kind = match self.tree.contexts[self.current].kind {
            ContextKind::Ghost => ContextKind::SingletonAttribute,
            _ => ContextKind::Attribute,
        };
        for arg in exp.args() {
            let id = self.new_context(kind, arg);
            self.tree.contexts[id].send_expression = Some(exp);
        }
    }

    /// ref: module_context.rb#method_context_class and its overrides.
    fn method_context_kind(&self) -> ContextKind {
        match self.tree.contexts[self.current].kind {
            ContextKind::Ghost | ContextKind::SingletonMethod => ContextKind::SingletonMethod,
            _ => ContextKind::Method,
        }
    }

    // ----- context bookkeeping ---------------------------------------------

    /// Creates a context and registers it with the current one, without
    /// entering it. ref: context_builder.rb#append_new_context
    fn new_context(&mut self, kind: ContextKind, exp: &'a Node) -> CtxId {
        let id = self.tree.contexts.len();
        self.tree.contexts.push(Context::new(kind, exp));
        let current = self.current;
        let parent = if kind == ContextKind::Ghost {
            // ref: ghost_context.rb#register_with_parent — linked, not appended.
            current
        } else {
            self.append_child(current, id)
        };
        self.tree.contexts[id].parent = Some(parent);
        id
    }

    /// ref: context_builder.rb#inside_new_context
    fn inside_new_context(&mut self, kind: ContextKind, exp: &'a Node, f: impl FnOnce(&mut Self)) {
        let id = self.new_context(kind, exp);
        self.enter(id, f);
    }

    fn enter(&mut self, id: CtxId, f: impl FnOnce(&mut Self)) {
        let orig = std::mem::replace(&mut self.current, id);
        f(self);
        self.current = orig;
    }

    /// Appends `child` to `parent` and returns the context that becomes the
    /// child's parent.
    ///
    /// ref: code_context.rb, module_context.rb, ghost_context.rb#append_child_context
    fn append_child(&mut self, parent: CtxId, child: CtxId) -> CtxId {
        match self.tree.contexts[parent].kind {
            ContextKind::Ghost => {
                let grandparent = self.tree.contexts[parent]
                    .parent
                    .unwrap_or(ContextTree::ROOT);
                let real_parent = self.append_child(grandparent, child);
                self.apply_visibility(parent, child);
                self.tree.contexts[parent].children.push(child);
                real_parent
            }
            ContextKind::Module | ContextKind::Refinement => {
                self.apply_visibility(parent, child);
                self.tree.contexts[parent].children.push(child);
                parent
            }
            _ => {
                self.tree.contexts[parent].children.push(child);
                parent
            }
        }
    }

    /// ref: visibility_tracker.rb#apply_visibility and each context's
    /// `apply_current_visibility`.
    fn apply_visibility(&mut self, module: CtxId, child: CtxId) {
        let visibility = self.tree.contexts[module].tracked_visibility;
        let ctx = &mut self.tree.contexts[child];
        let applies = match ctx.kind {
            ContextKind::Method | ContextKind::Attribute | ContextKind::SingletonAttribute => true,
            // ref: singleton_method_context.rb#apply_current_visibility
            ContextKind::SingletonMethod => ctx.exp.is(Kind::Def),
            _ => false,
        };
        if applies {
            ctx.visibility = visibility;
        }
    }

    /// ref: module_context.rb#track_visibility, ghost_context.rb#track_visibility
    fn track_visibility(&mut self, module: CtxId, modifier: &str, names: &[Option<&Child>]) {
        let children = self.tree.contexts[module].children.clone();
        if self.tree.contexts[module].kind == ContextKind::Ghost {
            self.track(module, &children, modifier, names);
            return;
        }
        let instance: Vec<CtxId> = children
            .iter()
            .copied()
            .filter(|&c| self.tree.contexts[c].instance_method())
            .collect();
        self.track(module, &instance, modifier, names);
        // ref: visibility_tracker.rb#track_singleton_visibility
        if names.is_empty() {
            return;
        }
        let mapped = match modifier {
            "public_class_method" => "public",
            "private_class_method" => "private",
            _ => return,
        };
        let singleton: Vec<CtxId> = children
            .iter()
            .copied()
            .filter(|&c| self.tree.contexts[c].singleton_method())
            .collect();
        self.track(module, &singleton, mapped, names);
    }

    /// ref: visibility_tracker.rb#track_visibility
    fn track(
        &mut self,
        module: CtxId,
        children: &[CtxId],
        modifier: &str,
        names: &[Option<&Child>],
    ) {
        let Some(visibility) = Visibility::from_modifier(modifier) else {
            return;
        };
        // `names.any?`: no argument, or only `nil`s, as in
        // `private attr_reader :foo`, is a bare `private`.
        if !names.iter().any(|n| n.is_some_and(|c| !c.is_nil())) {
            self.tree.contexts[module].tracked_visibility = visibility;
            return;
        }
        for &c in children {
            let ctx = &mut self.tree.contexts[c];
            if !(ctx.kind.is_method_like() || ctx.kind.is_attribute_like()) {
                continue;
            }
            let name = ctx.name();
            if names
                .iter()
                .any(|n| matches!(n, Some(Child::Sym(s)) if *s == name))
            {
                ctx.visibility = visibility;
            }
        }
    }

    // ----- statements and references ---------------------------------------

    /// The context whose counter and `self` references a ghost forwards to.
    fn forwarded(&self, mut id: CtxId) -> CtxId {
        while self.tree.contexts[id].kind == ContextKind::Ghost {
            id = self.tree.contexts[id].parent.unwrap_or(ContextTree::ROOT);
        }
        id
    }

    /// ref: statement_counter.rb#increase_by, for a single node.
    fn increase_by(&mut self, node: Option<&Node>) {
        if node.is_some() {
            self.increase_by_count(1);
        }
    }

    /// ref: statement_counter.rb#increase_by, for an Array of nodes.
    fn increase_by_count(&mut self, count: usize) {
        let id = self.forwarded(self.current);
        self.tree.contexts[id].statement_count += i64::try_from(count).unwrap_or(i64::MAX);
    }

    /// ref: statement_counter.rb#decrease_by
    fn decrease_statement_count(&mut self) {
        let id = self.forwarded(self.current);
        self.tree.contexts[id].statement_count -= 1;
    }

    /// ref: code_context.rb#record_call_to
    fn record_call_to(&mut self, exp: &Node) {
        let line = Some(exp.line());
        let refs = &mut self.tree.contexts[self.current].refs;
        match exp.receiver() {
            None => refs.record_reference(ObjectRefs::SELF, line),
            Some(r) if r.is(Kind::SelfRef) => refs.record_reference(ObjectRefs::SELF, line),
            Some(r) if matches!(r.kind, Kind::Lvar | Kind::Lvasgn) => {
                if !exp.object_creation_call() {
                    refs.record_reference(&r.name(), line);
                }
            }
            Some(_) => {}
        }
    }

    /// ref: code_context.rb#record_use_of_self, ghost_context.rb#record_use_of_self
    fn record_use_of_self(&mut self) {
        let id = self.forwarded(self.current);
        self.tree.contexts[id]
            .refs
            .record_reference(ObjectRefs::SELF, None);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ContextKind as CK, Visibility as V};
    use super::*;
    use crate::ast::Ast;

    fn parse(code: &str) -> Ast {
        crate::source::parse(code, "string").unwrap()
    }

    /// The ids of a context's children.
    fn kids(tree: &ContextTree<'_>, id: CtxId) -> Vec<CtxId> {
        tree.get(id).children.clone()
    }

    fn statements(code: &str) -> i64 {
        let ast = parse(code);
        let tree = build(&ast.root);
        tree.get(kids(&tree, ContextTree::ROOT)[0])
            .number_of_statements()
    }

    /// ref: spec/reek/context_builder_spec.rb:8
    #[test]
    fn simple_example_code() {
        let ast = parse("class Car; def drive; end; end");
        let tree = build(&ast.root);
        assert_eq!(tree.get(ContextTree::ROOT).kind, CK::Root);
        assert_eq!(tree.get(ContextTree::ROOT).type_(), None);
        let roots = kids(&tree, ContextTree::ROOT);
        assert_eq!(roots.len(), 1);
        let module = roots[0];
        assert_eq!(tree.get(module).kind, CK::Module);
        let methods = kids(&tree, module);
        assert_eq!(methods.len(), 1);
        assert_eq!(tree.get(methods[0]).kind, CK::Method);
        assert_eq!(tree.get(methods[0]).parent, Some(module));
        assert_eq!(tree.full_name(methods[0]), "Car#drive");
    }

    /// ref: spec/reek/context_builder_spec.rb:46
    #[test]
    fn singleton_methods_of_both_kinds() {
        let ast = parse(
            "class Car\n  def self.start; end\n\n  class << self\n    def drive; end\n  end\nend\n",
        );
        let tree = build(&ast.root);
        let class = kids(&tree, ContextTree::ROOT)[0];
        let methods = kids(&tree, class);
        assert_eq!(tree.get(methods[0]).kind, CK::SingletonMethod);
        assert_eq!(tree.get(*methods.last().unwrap()).kind, CK::SingletonMethod);
        assert_eq!(tree.full_name(methods[0]), "Car#self.start");
    }

    /// ref: spec/reek/context_builder_spec.rb:68
    #[test]
    fn nested_metaclasses() {
        let ast = parse(
            "class Foo\n  class << self\n    class << self\n      def bar; end\n    end\n  end\nend\n",
        );
        let tree = build(&ast.root);
        let class = kids(&tree, ContextTree::ROOT)[0];
        let method = kids(&tree, class)[0];
        assert_eq!(tree.get(method).kind, CK::SingletonMethod);
        assert_eq!(tree.get(method).parent, Some(class));
    }

    /// ref: spec/reek/context_builder_spec.rb:87, :107
    #[test]
    fn nested_method_definitions() {
        let ast = parse("class Foo\n  def foo\n    def bar\n    end\n  end\nend\n");
        let tree = build(&ast.root);
        let foo = kids(&tree, kids(&tree, ContextTree::ROOT)[0])[0];
        let bar = kids(&tree, foo)[0];
        assert_eq!(tree.get(bar).kind, CK::Method);
        assert_eq!(tree.get(bar).parent, Some(foo));

        let ast = parse("class Foo\n  def self.foo\n    def bar\n    end\n  end\nend\n");
        let tree = build(&ast.root);
        let foo = kids(&tree, kids(&tree, ContextTree::ROOT)[0])[0];
        let bar = kids(&tree, foo)[0];
        assert_eq!(tree.get(bar).kind, CK::SingletonMethod);
        assert_eq!(tree.get(bar).parent, Some(foo));
    }

    /// ref: spec/reek/context_builder_spec.rb:128-336
    #[test]
    fn statement_counting() {
        let cases: &[(&str, i64)] = &[
            ("def one() val = 4; end", 1),
            ("def one() val = 4; val = 4; val = 4; end", 3),
            ("def one() val[0] = 4; end", 1),
            ("def one() val += 4; end", 1),
            ("def one() val[0] += 4; end", 1),
            ("def one() val = fred = 4; end", 1),
            ("def one() val = 4; true; end", 2),
            ("def one() val = 4; nil; end", 2),
            (
                "def one() if val == 4; callee(); callee(); callee(); end; end",
                3,
            ),
            (
                "def one()\n  if val == 4\n    callee(); callee(); callee()\n  else\n    callee(); callee(); callee()\n  end\nend\n",
                6,
            ),
            ("class Hi; CONST ||= 1; end", 0),
            ("class Hi; CONST, OTHER_CONST = 1, 2; end", 0),
            ("def one() if val == 4; ; end; end", 0),
            ("def one() if val == 4; ; else; ; end; end", 0),
            (
                "def one() if begin val = callee(); val < 4 end; end; end",
                1,
            ),
            (
                "def one() while val < 4; callee(); callee(); callee(); end; end",
                3,
            ),
            (
                "def one() while begin val = callee(); val < 4 end; end; end",
                1,
            ),
            (
                "def one() until val < 4; callee(); callee(); callee(); end; end",
                3,
            ),
            (
                "def one() for i in 0..4; callee(); callee(); callee(); end; end",
                3,
            ),
            (
                "def one()\n  begin\n    callee(); callee(); callee()\n  rescue\n    callee(); callee(); callee()\n  end\nend\n",
                6,
            ),
            (
                "def one()\n  case fred\n  when \"hi\" then callee(); callee()\n  when \"lo\" then callee()\n  end\nend\n",
                3,
            ),
            (
                "def one()\n  case fred\n  when \"hi\" then callee(); callee(); callee()\n  else           callee(); callee(); callee()\n  end\nend\n",
                6,
            ),
            (
                "def one() case fred; when \"hi\"; ; when \"lo\"; ; end; end",
                0,
            ),
            ("def one() case fred; when \"hi\"; ; else; ; end; end", 0),
            (
                "def one() fred.each do; callee(); callee(); callee(); end; end",
                4,
            ),
            ("def self.foo; callee(); end", 1),
        ];
        for (code, expected) in cases {
            assert_eq!(statements(code), *expected, "{code}");
        }
    }

    fn visibilities(code: &str) -> Vec<V> {
        let ast = parse(code);
        let tree = build(&ast.root);
        let module = kids(&tree, ContextTree::ROOT)[0];
        kids(&tree, module)
            .iter()
            .map(|&c| tree.get(c).visibility)
            .collect()
    }

    /// ref: spec/reek/context_builder_spec.rb:343-458
    #[test]
    fn visibility_tracking() {
        assert_eq!(
            visibilities("class Foo\n  private def bar\n  end\n\n  def baz\n  end\nend\n"),
            [V::Private, V::Public]
        );
        assert_eq!(
            visibilities("class Foo\n  private\n  def bar\n  end\n\n  def self.baz\n  end\nend\n"),
            [V::Private, V::Public]
        );
        assert_eq!(
            visibilities(
                "class Foo\n  def bar\n  end\n\n  def baz\n  end\n\n  def self.bar\n  end\n\n  class << self\n    def bar\n    end\n  end\n\n  private :bar, :baz\nend\n"
            ),
            [V::Private, V::Private, V::Public, V::Public]
        );
        assert_eq!(
            visibilities(
                "class Foo\n  attr_writer :bar\n\n  class << self\n    attr_writer :bar\n  end\n\n  private :bar\nend\n"
            ),
            [V::Private, V::Public]
        );
        assert_eq!(
            visibilities("class Foo\n  def self.baz\n  end\n\n  private_class_method :baz\nend\n"),
            [V::Private]
        );
        assert_eq!(
            visibilities(
                "class Foo\n  class << self\n    private\n\n    def baz\n    end\n  end\n\n  public_class_method :baz\nend\n"
            ),
            [V::Public]
        );
    }

    /// A modifier whose arguments' first children are all `nil` acts as a
    /// bare modifier: the gem checks `names.any?`, and `[nil].any?` is false.
    ///
    /// ref: visibility_tracker.rb#track_visibility, #track_singleton_visibility
    #[test]
    fn modifier_with_only_nil_names_is_bare() {
        assert_eq!(
            visibilities(
                "class Foo\n  def a; end\n  private attr_reader :x\n  def b; end\n  protected FOO\n  def c; end\nend\n"
            ),
            [V::Public, V::Private, V::Protected]
        );
        // `private_class_method` too, once `names.empty?` lets it through.
        assert_eq!(
            visibilities("class Foo\n  private_class_method bar\n  def a; end\nend\n"),
            [V::Private]
        );
        // A String or a node is truthy: not a bare modifier, and matches nothing.
        assert_eq!(
            visibilities("class Foo\n  def a; end\n  private \"a\", foo.bar\n  def b; end\nend\n"),
            [V::Public, V::Public]
        );
    }

    /// ref: spec/reek/context_builder_spec.rb:438
    #[test]
    fn visibility_skips_nested_modules() {
        let ast = parse(
            "class Foo\n  class Bar\n    def baz\n    end\n  end\n\n  def baz\n  end\n\n  def self.bar\n  end\n\n  private :baz\n  private_class_method :bar\nend\n",
        );
        let tree = build(&ast.root);
        let foo = kids(&tree, ContextTree::ROOT)[0];
        let bar = kids(&tree, foo)[0];
        let nested_baz = kids(&tree, bar)[0];
        assert_eq!(tree.get(nested_baz).visibility, V::Public);
    }

    /// ref: lib/reek/context_builder.rb#process_send, code_context.rb#record_call_to
    #[test]
    fn references_are_recorded_by_receiver() {
        let ast = parse("def m(a)\n  a.foo\n  a.bar\n  baz\n  @x\n  Foo.new\nend\n");
        let tree = build(&ast.root);
        let m = kids(&tree, ContextTree::ROOT)[0];
        let refs = &tree.get(m).refs;
        assert_eq!(refs.references_to("a"), &[Some(2), Some(3)]);
        assert_eq!(refs.references_to(ObjectRefs::SELF), &[Some(4), None]);
        let sends: Vec<String> = kids(&tree, m)
            .iter()
            .map(|&c| tree.get(c).send_name.clone())
            .collect();
        assert_eq!(sends, ["foo", "bar", "baz", "new"]);
    }
}
