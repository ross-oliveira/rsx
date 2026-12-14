use rsx::{Node, rsx};

#[derive(Debug, PartialEq)]
struct Label<'a> {
    title: &'a str,
    active: bool,
    children: (&'a str, usize),
}

#[test]
fn typed_properties_and_children() {
    let n = 3;
    let result = rsx! { <Label active title="name">"hello"{n+1}</Label> };
    assert_eq!(
        result,
        Label {
            title: "name",
            active: true,
            children: ("hello", 4)
        }
    );
}

#[test]
fn portable_tree_preserves_escaped_text() {
    let result = rsx! { @rsx::jsx <page id="uno"><text>"<🦀>"</text><line /></page> };
    let Node::Element {
        props, children, ..
    } = result
    else {
        panic!()
    };
    assert_eq!(props, [("id", "uno".into())]);
    assert_eq!(
        children,
        [
            rsx::jsx("text", vec![], vec![Node::Text("<🦀>".into())]),
            rsx::jsx("line", vec![], vec![])
        ]
    );
}

#[test]
fn custom_factory_does_not_need_node() {
    fn count(_: &str, attrs: Vec<(&str, usize)>, kids: Vec<usize>) -> usize {
        attrs.iter().map(|(_, v)| v).sum::<usize>() + kids.iter().sum::<usize>()
    }
    assert_eq!(rsx!(@count <root><box_item n={4usize} />{2usize}</root>), 6);
}

#[test]
fn method_order_and_expression_evaluation() {
    struct Boxed(usize);
    impl Boxed {
        fn plus(self, n: usize) -> Self {
            Self(self.0 + n)
        }
        fn times(self, n: usize) -> Self {
            Self(self.0 * n)
        }
    }
    fn boxed(n: usize) -> Boxed {
        Boxed(n)
    }
    let mut calls = 0;
    let result = rsx! {<boxed plus={1} times={3}>{calls+=1;calls}</boxed>};
    assert_eq!((result.0, calls), (6, 1));
}

#[test]
fn self_closing_builders_take_no_arguments() {
    fn spacer() -> u8 {
        1
    }
    fn row((a, b): (u8, u8)) -> u8 {
        a + b
    }
    assert_eq!(rsx! {<row><spacer /><spacer /></row>}, 2);
}
