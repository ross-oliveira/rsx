// Inherit Rust's external scanner and queries from the pinned upstream grammar.
const fs = require("node:fs");
const read = file => fs.readFileSync("node_modules/tree-sitter-rust/" + file, "utf8");
fs.mkdirSync("src", {recursive:true});
fs.writeFileSync("src/scanner.c", read("src/scanner.c").replaceAll("tree_sitter_rust_", "tree_sitter_rsx_"));
fs.writeFileSync("queries/highlights.scm", read("queries/highlights.scm") + "\n" + fs.readFileSync("queries/markup.scm","utf8"));
