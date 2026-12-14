//! Typed Rust markup, with an optional portable string-valued tree.
pub use rsx_macros::{module, rsx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Element {
        tag: &'static str,
        props: Vec<(&'static str, String)>,
        children: Vec<Node>,
    },
}

impl From<String> for Node {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}
impl From<&str> for Node {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}

pub fn jsx(tag: &'static str, props: Vec<(&'static str, String)>, children: Vec<Node>) -> Node {
    Node::Element {
        tag,
        props,
        children,
    }
}
