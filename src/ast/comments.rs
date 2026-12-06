//! Which node each comment belongs to.
//!
//! ref: parser 3.3, lib/parser/source/comment/associator.rb
//!
//! A port of `Parser::Source::Comment::Associator#associate`, keyed by node
//! identity: each comment goes into the `comments` of the one node the
//! associator picks. The gem keys its map by structural equality, so two
//! equal nodes share their comments (docs/accepted-diffs.md, entry 1).

use super::kind::Kind;
use super::node::{Child, Comment, Node};
use regex::Regex;
use std::sync::LazyLock;

/// ref: associator.rb::MAGIC_COMMENT_RE, with the `\1` back-reference
/// written out as its two cases.
static MAGIC_COMMENT_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^#[[:space:]]*(?:-\*-[[:space:]]*(?:frozen_string_literal|warn_indent|warn_past_scope):.*-\*-|(?:frozen_string_literal|warn_indent|warn_past_scope):.*)$",
    )
    .ok()
});

/// ref: lib/parser/source/buffer.rb::ENCODING_RE. Every alternative of its
/// encoding name starts with one of `[A-Za-z0-9_-]`, so that is enough.
static ENCODING_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"[[:space:]#](?:en)?coding[[:space:]]*[:=][[:space:]]*[A-Za-z0-9_-]").ok()
});

/// ref: associator.rb::POSTFIX_TYPES
const POSTFIX_TYPES: &[Kind] = &[
    Kind::If,
    Kind::While,
    Kind::WhilePost,
    Kind::Until,
    Kind::UntilPost,
    Kind::Masgn,
];

/// Attaches each comment to a node, as the gem's
/// `Parser::Source::Comment.associate` does.
///
/// ref: associator.rb#associate, #do_associate
pub fn associate(root: &mut Node, comments: &[Comment]) {
    let mut associator = Associator {
        comments,
        current: 0,
    };
    associator.advance_through_directives();
    associator.visit(root);
}

struct Associator<'c> {
    comments: &'c [Comment],
    current: usize,
}

fn matches(re: &LazyLock<Option<Regex>>, text: &str) -> bool {
    re.as_ref().is_some_and(|re| re.is_match(text))
}

/// A heredoc's expression is its opening token (`<<~EOS`, `<<-'EOS'`); the
/// associator descends into it even when the comment is past that line.
///
/// ref: associator.rb#visit, `node_loc.is_a?(Map::Heredoc)`. A `str` of a
/// `%w[<<a]` word also starts with `<<`; taking it for a heredoc changes
/// nothing, as such a node has no child on a later line.
fn is_heredoc(node: &Node) -> bool {
    if !matches!(node.kind, Kind::Str | Kind::Dstr | Kind::Xstr) {
        return false;
    }
    let Some(rest) = node.text().as_bytes().strip_prefix(b"<<") else {
        return false;
    };
    let rest = rest
        .strip_prefix(b"~")
        .or_else(|| rest.strip_prefix(b"-"))
        .unwrap_or(rest);
    rest.first().is_some_and(|&b| {
        matches!(b, b'"' | b'\'' | b'`' | b'_') || b.is_ascii_alphanumeric() || b >= 0x80
    })
}

impl Associator<'_> {
    fn comment(&self) -> Option<&Comment> {
        self.comments.get(self.current)
    }

    /// ref: associator.rb#advance_through_directives
    fn advance_through_directives(&mut self) {
        if self.comment().is_some_and(|c| c.text.starts_with("#!")) {
            self.current += 1;
        }
        if self
            .comment()
            .is_some_and(|c| matches(&MAGIC_COMMENT_RE, &c.text))
        {
            self.current += 1;
        }
        if self
            .comment()
            .is_some_and(|c| matches(&ENCODING_RE, &c.text))
        {
            self.current += 1;
        }
    }

    /// ref: associator.rb#visit
    fn visit(&mut self, node: &mut Node) {
        self.process_leading_comments(node);
        let Some(comment) = self.comment() else {
            return;
        };
        if comment.loc.line <= node.loc.last_line || is_heredoc(node) {
            for i in children_in_source_order(node) {
                if let Some(Child::Node(child)) = node.children.get_mut(i) {
                    self.visit(child);
                }
            }
            self.process_trailing_comments(node);
        }
    }

    /// ref: associator.rb#process_leading_comments
    fn process_leading_comments(&mut self, node: &mut Node) {
        if node.is(Kind::Begin) {
            return;
        }
        while self.comment().is_some_and(|c| c.loc.end <= node.loc.start) {
            self.associate_and_advance_comment(node);
        }
    }

    /// ref: associator.rb#process_trailing_comments
    fn process_trailing_comments(&mut self, node: &mut Node) {
        while self.comment().is_some_and(|c| c.loc.end <= node.loc.end) {
            self.associate_and_advance_comment(node);
        }
        while self
            .comment()
            .is_some_and(|c| c.loc.line == node.loc.last_line)
        {
            self.associate_and_advance_comment(node);
        }
    }

    fn associate_and_advance_comment(&mut self, node: &mut Node) {
        if let Some(comment) = self.comment() {
            node.comments.push(comment.clone());
        }
        self.current += 1;
    }
}

/// The indices of the children to visit, in the order the gem visits them.
/// A node without a location (`line == 0`) has no `loc.expression` in the
/// gem and is skipped.
///
/// ref: associator.rb#children_in_source_order
fn children_in_source_order(node: &Node) -> Vec<usize> {
    let mut indices: Vec<usize> = node
        .children
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.as_node().filter(|n| n.loc.line != 0).map(|_| i))
        .collect();
    if POSTFIX_TYPES.contains(&node.kind) {
        indices.sort_by_key(|&i| node.child(i).map_or(0, |n| n.loc.start));
    }
    indices
}

#[cfg(test)]
mod tests {
    use crate::source::parse;

    fn comments_of(src: &str) -> Vec<(String, Vec<String>)> {
        let ast = parse(src, "string").unwrap();
        let mut out = vec![];
        collect(&ast.root, &mut out);
        out
    }

    fn collect(node: &crate::ast::Node, out: &mut Vec<(String, Vec<String>)>) {
        if !node.comments.is_empty() {
            out.push((
                format!("{}@{}", node.kind, node.line()),
                node.comments.iter().map(|c| c.text.clone()).collect(),
            ));
        }
        for child in node.node_children() {
            collect(child, out);
        }
    }

    #[test]
    fn leading_comments_go_to_the_next_node() {
        let src = "# about C\nclass C\n  # about m\n  def m; end\nend\n";
        assert_eq!(
            comments_of(src),
            vec![
                ("class@2".to_string(), vec!["# about C".to_string()]),
                ("def@4".to_string(), vec!["# about m".to_string()]),
            ]
        );
    }

    #[test]
    fn skips_the_leading_directives() {
        let src =
            "#!/usr/bin/env ruby\n# frozen_string_literal: true\n# encoding: utf-8\n# doc\nx = 1\n";
        assert_eq!(
            comments_of(src),
            vec![("lvasgn@5".to_string(), vec!["# doc".to_string()])]
        );
    }

    #[test]
    fn a_decorating_comment_goes_to_the_deepest_last_node_on_its_line() {
        // ref: the gem gives `# c3` to the body, not to the `def`.
        let src = "x = 1 # c1\ndef foo # c3\n  a\nend\n";
        assert_eq!(
            comments_of(src),
            vec![
                ("int@1".to_string(), vec!["# c1".to_string()]),
                ("send@3".to_string(), vec!["# c3".to_string()]),
            ]
        );
    }

    #[test]
    fn the_associator_descends_into_a_heredoc_body() {
        // The heredoc's expression is `<<~"EOS"` on line 2, but the comment
        // on line 3 goes inside it, to `a`, as in the gem.
        let src = "foo(\n  <<~\"EOS\",\n    #{a # inside\n    }\n  EOS\n  1\n)\n";
        assert_eq!(
            comments_of(src),
            vec![("send@3".to_string(), vec!["# inside".to_string()])]
        );
    }

    #[test]
    fn keeps_trailing_blanks_in_the_text() {
        let src = "# doc  \nx = 1\n";
        assert_eq!(
            comments_of(src),
            vec![("lvasgn@2".to_string(), vec!["# doc  ".to_string()])]
        );
    }
}
