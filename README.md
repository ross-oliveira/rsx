# RSX

In `.rsx` modules, JSX-style markup is an ordinary expression. The same parser
powers a procedural macro, a source compiler, a language server and a
formatter. This directory is a standalone Cargo workspace. Copy it as a
unit or depend on it by path. No UI runtime is required.

## Start here

Run `cargo run --locked -p gallery` in this directory for a working
[example](examples/gallery/src/card.rsx). In another Rust project, run
`cargo add --path /path/to/rsx` and declare a regular module in `src/lib.rs`
or `src/main.rs` with one line.

```rust
rsx::module!(view);
```

Create `src/view.rsx`. Use tags directly as a function result, after
`return`, in a binding or inside an expression.

```rust
pub struct View<'a> {
    pub title: &'a str,
    pub children: &'a str,
}

pub fn welcome(name: &str) -> View<'_> {
    if name.is_empty() {
        return <View title="Guest">"Sign in"</View>;
    }
    <View title={name}>"Welcome back"</View>
}
```

Build, check and test with Cargo as usual. Use `rsx::module!(pub view);`
to export the module. The compiler hook reads `src/view.rsx` before Rust
parses its contents and tracks changes through `include_str!`. Declare it
at the crate root and keep the dependency named `rsx`. An ordinary
`#[path]` declaration alone sends the tags directly to the Rust parser,
which cannot parse them. No build script or generated source file is
needed. Use Rust 2024 with a current stable compiler.

In ordinary `.rs` files, the optional `rsx::rsx! { <View ... /> }` macro
still provides the same markup syntax.

## Choose the output

**Typed Rust** is the default. Rust checks names, prop types, lifetimes,
closures and child types. The last segment of a tag determines the convention.

| Markup | Equivalent Rust |
| --- | --- |
| `<ui::Icon active />` | `ui::Icon { active: true }` |
| `<Panel title={s}>{body}</Panel>` | `Panel { title: s, children: body }` |
| `<text size={14.0}>"Hi"</text>` | `text("Hi").size(14.0)` |
| `<row fill offset={(x, y)}>{child}</row>` | `row(child).fill().offset(x, y)` |
| `<spacer />` | `spacer()` |
| `<row></row>` | `row(())` |
| `<row><A /><B /></row>` | `row((A {}, B {}))` |

Use one root tag. Literal text must be quoted. Write arbitrary Rust inside
braces, including blocks, conditionals, iterators and event closures.
Use Rust identifiers for attribute names and Rust paths for tags.
A lowercase tag calls a function, then applies its attributes as methods
in source order. A bare flag calls a zero-argument method. An explicit
value passes one argument, including `enabled={true}`. A tuple literal
with two or more elements supplies separate arguments. To pass a tuple
as one argument, bind it to a variable and use `position={point}`.
Uppercase struct tags and factory calls keep boolean flags and tuples intact.
An uppercase tag constructs a struct. Multiple children form a tuple. Each independent expression can choose its own output mode.

**Object tree** uses a factory prefix on the root expression.

```rust
pub fn welcome_tree(name: &str) -> rsx::Node {
    @rsx::jsx <section id="intro">
        <heading>{format!("Hello, {name}")}</heading>
    </section>
}
```

It creates `Node::Element`
and `Node::Text` with ordered, string-valued props. Tag and prop names
in factory mode are data, so they have no Rust type definition to hover.

**Custom factory** uses `@path::to::function`. The compiler calls that
function for every tag with a static tag name, a vector of (name, value)
pairs and a vector of children. Prop values and expression children use
`Into`. Choose concrete parameter types so Rust can infer the conversions.
For example, this factory returns a number without allocating any nodes.

```rust
fn count(_: &str, _: Vec<(&str, String)>, children: Vec<usize>) -> usize {
    1 + children.into_iter().sum::<usize>()
}
fn total() -> usize {
    @count <page><button /><label /></page>
}
```

## Tools

From this directory, run the following once.

```sh
rustup component add rust-analyzer rustfmt
cargo install --locked --path tools
```

- `rsxc src/view.rsx` prints expanded Rust for inspection or another compiler
  pipeline. The module declaration handles normal builds. The printed source
  omits ordinary comments and leaves unrelated Rust macros intact.
- `rsxfmt src/view.rsx` formats in place. Pass several paths, use stdin
  with no paths, or use `rsxfmt --check src/view.rsx` in CI. It runs
  rustfmt for the module and embedded Rust, then prints markup. Markup
  containing comments or multiline literals are preserved as written.
- `rsx-lsp` speaks LSP over stdio. It gives rust-analyzer an in-memory Rust view of the original file,
  maps UTF-16 positions back to the editor, and adds markup
  diagnostics, closing-tag navigation, local completion suggestions and
  formatting. Set `RSX_RUST_ANALYZER` to override the executable. Open the
  Cargo project and include each file in the module tree. Type information
  requires successful project loading and proc-macro expansion. Incomplete
  tags may only get local suggestions. Use one server for the RSX filetype.

### VS Code

In `editors/vscode`, run `npm ci && npm run package`. Install the resulting
VSIX with **Extensions → Install from VSIX**. The extension provides
TextMate highlighting and connects to rsx-lsp. Set `rsx.serverPath` if the
executable is outside the standard Cargo bin directory and PATH.

### Neovim and Tree-sitter

Install the Tree-sitter CLI, a C compiler and Node.js. From this directory
run the following to generate the Rust-based parser and native library.

```sh
(cd tree-sitter-rsx && npm ci --ignore-scripts && npm run build)
```

Add `dofile("/absolute/path/to/rsx/editors/neovim.lua")` to Neovim 0.11+
to register the filetype, parser, highlight queries and language server.
Use `vim.lsp.buf.format()` for formatting. The LSP also works without the
parser. Other editors can map `*.rsx` to `rsx-lsp` and use the grammar and
queries in `tree-sitter-rsx`. The grammar extends tree-sitter-rust and
reuses its external scanner and queries under [MIT](tree-sitter-rsx/LICENSE-RUST).

## Verification

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
(cd tree-sitter-rsx && npm test)
cargo build -p rsx-tools
PATH="$PWD/target/debug:$PATH" nvim --headless -u NONE -i NONE -l editors/test.lua
```

The Neovim test needs the local parser built above. It exercises real
cross-file type information, tag and expression completions, definitions,
unsaved syntax errors and formatting.
