rsx::module!(card);

pub struct Person {
    pub name: String,
}

fn main() {
    let person = Person { name: "Ada".into() };
    let card = card::render(&person);
    println!("{}: {:?}", card.title, card.children);
}
