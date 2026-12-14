#[derive(Debug)]
pub struct Card<'a> {
    pub title: &'a str,
    pub children: &'a str,
}

pub fn render(person: &crate::Person) -> Card<'_> {
    <Card title={person.name.as_str()}>"Hello"</Card>
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_factory_and_control_flow() {
        fn render(name: &str) -> Card<'_> {
            if name.is_empty() {
                return <Card title="Unknown">"Anonymous"</Card>;
            }
            let card = <Card title={name}>"Welcome"</Card>;
            card
        }
        assert_eq!(render("").title, "Unknown");
        assert_eq!(render("Ada").title, "Ada");
        let node = @rsx::jsx <label>"Hello"</label>;
        assert!(matches!(node, rsx::Node::Element { tag: "label", .. }));
    }
}
