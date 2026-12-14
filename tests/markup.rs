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

#[test]
fn builder_flags_and_argument_lists() {
    #[derive(Default)]
    struct Row {
        full: bool,
        position: (i32, i32),
        color: [u8; 3],
    }
    impl Row {
        fn fill(mut self) -> Self {
            self.full = true;
            self
        }
        fn offset(mut self, x: i32, y: i32) -> Self {
            assert!(self.full);
            self.position = (x, y);
            self
        }
        fn tint(mut self, r: u8, g: u8, b: u8) -> Self {
            self.color = [r, g, b];
            self
        }
        fn point(mut self, p: (i32, i32)) -> Self {
            self.position = p;
            self
        }
        fn enabled(mut self, value: bool) -> Self {
            self.full = value;
            self
        }
    }
    fn row(_: ()) -> Row {
        Row::default()
    }
    let mut next = 0;
    let result = rsx! {
        <row fill offset={({next+=1;next},{next+=1;next})} tint={(1,2,3,)}></row>
    };
    assert_eq!(result.position, (1, 2));
    assert_eq!(result.color, [1, 2, 3]);
    assert_eq!(next, 2);
    let point = (4, 5);
    let single = rsx! {<row point={point} enabled={true}></row>};
    assert_eq!(single.position, point);
    assert!(single.full);
}

#[test]
fn flags_and_tuples_remain_values_outside_builder_methods() {
    struct Button {
        disabled: bool,
        origin: (i32, i32),
    }
    let b = rsx! {<Button disabled origin={(1,2)} />};
    assert!(b.disabled);
    assert_eq!(b.origin, (1, 2));
    fn factory(_: &str, props: Vec<(&str, (i32, i32))>, _: Vec<()>) -> (i32, i32) {
        props[0].1
    }
    assert_eq!(rsx! {@factory <button origin={(4,5)}/>}, (4, 5));
    fn pair(p: (i32, i32)) -> (i32, i32) {
        p
    }
    assert_eq!(rsx! {<pair>{(6,7)}</pair>}, (6, 7));
}
