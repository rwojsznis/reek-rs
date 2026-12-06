//! The AST every detector reads: the parser gem's shape, built from Prism.
//!
//! See `node` for why the shape is the gem's (design decision 1).

pub mod comments;
pub mod ext;
pub mod kind;
pub mod lower;
pub mod node;

pub use kind::Kind;
pub use node::{Ast, Child, Comment, Loc, Node, SourceFile};
