use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn rustfmt(src: &str) -> std::result::Result<String, String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rustfmt: {e}"))?;
    let mut input = child.stdin.take().unwrap();
    let out = std::thread::scope(|scope| {
        let write = scope.spawn(move || input.write_all(src.as_bytes()));
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        write.join().unwrap().map_err(|e| e.to_string())?;
        String::from_utf8(out.stdout).map_err(|e| e.to_string())
    })?;
    Ok(out)
}

fn path(p: &Path) -> String {
    quote!(#p).to_string().replace(' ', "")
}

struct Printer<'a> {
    src: &'a str,
    expressions: std::collections::HashMap<usize, String>,
}
impl Printer<'_> {
    fn value(&self, v: &Value, indent: &str) -> String {
        match v {
            Value::Flag => String::new(),
            Value::Literal(l) => self.src[l.span().byte_range()].to_owned(),
            Value::Expr(b) => {
                let span = b.span().byte_range();
                match self.expressions.get(&span.start) {
                    Some(formatted) => formatted.replace('\n', &format!("\n{indent}")),
                    None => self.src[span].to_owned(),
                }
            }
        }
    }
    fn tag(&self, t: &Tag, indent: &str) -> String {
        let name = path(&t.name);
        let mut line = format!("{indent}<{name}");
        let deeper = format!("{indent}    ");
        let attrs: Vec<_> = t
            .attrs
            .iter()
            .map(|(k, v)| {
                if matches!(v, Value::Flag) {
                    k.to_string()
                } else {
                    format!("{k}={}", self.value(v, &deeper))
                }
            })
            .collect();
        let multiline = attrs.iter().any(|a| a.contains('\n'))
            || attrs.len() > 3
            || line.len() + attrs.join(" ").len() > 94;
        for a in attrs {
            if multiline {
                line.push('\n');
                line.push_str(&deeper)
            } else {
                line.push(' ')
            }
            line.push_str(&a)
        }
        if multiline {
            line.push('\n');
            line.push_str(indent)
        }
        if t.close.is_none() {
            line.push_str(if multiline { "/>" } else { " />" });
            return line;
        }
        line.push('>');
        let mut kids = Vec::new();
        for c in &t.children {
            match c {
                Child::Value(v) => kids.push(format!("{deeper}{}", self.value(v, &deeper))),
                Child::Tag(t) => kids.push(self.tag(t, &deeper)),
            }
        }
        if matches!(t.children.as_slice(), [Child::Value(_)])
            && !multiline
            && !kids[0].contains('\n')
            && line.len() + kids[0].trim_start().len() + name.len() + 3 <= 100
        {
            line.push_str(kids[0].trim_start());
        } else if !kids.is_empty() {
            line.push('\n');
            line.push_str(&kids.join("\n"));
            line.push('\n');
            line.push_str(indent)
        }
        format!("{line}</{name}>")
    }
}

// A literal can contain significant whitespace or apparent comment delimiters.
// Avoid rewriting a macro if its trivia cannot be reproduced faithfully.
fn preserve(src: &str, tokens: TokenStream, start: usize, end: usize) -> bool {
    use proc_macro2::TokenTree;
    let mut cursor = start;
    for tok in tokens {
        let range = tok.span().byte_range();
        if range.start < cursor || !src[cursor..range.start].trim().is_empty() {
            return true;
        }
        match tok {
            TokenTree::Literal(_) if src[range.clone()].contains('\n') => return true,
            TokenTree::Group(g)
                if preserve(
                    src,
                    g.stream(),
                    g.span_open().byte_range().end,
                    g.span_close().byte_range().start,
                ) =>
            {
                return true;
            }
            _ => {}
        }
        cursor = range.end;
    }
    !src[cursor..end].trim().is_empty()
}

// Format the Rust around opaque macro token trees, then batch each level
// of embedded expressions into a single rustfmt invocation.
pub fn format(source: &str) -> std::result::Result<String, String> {
    let mut marker = "__rsx_bare".to_owned();
    while source.contains(&marker) {
        marker.push('_')
    }
    let (projected, _) = project(source, &format!("{marker}::rsx!{{"));
    let formatted = format_rust(&projected, &marker)?;
    // Remove only synthetic wrappers, including those inside preserved comments' siblings.
    let mut edits = vec![];
    remove_wrappers(
        formatted
            .parse::<TokenStream>()
            .map_err(|e| e.to_string())?,
        &marker,
        &mut edits,
    );
    let mut out = formatted;
    edits.sort_by_key(|r| r.start);
    for r in edits.into_iter().rev() {
        out.replace_range(r, "")
    }
    if out.contains(&marker) {
        return Err("unresolved markup after formatting".into());
    }
    Ok(out)
}

fn remove_wrappers(ts: TokenStream, marker: &str, edits: &mut Vec<std::ops::Range<usize>>) {
    use proc_macro2::TokenTree;
    let mut start = None;
    for t in ts {
        match t {
            TokenTree::Ident(i) if i == marker => start = Some(i.span().byte_range().start),
            TokenTree::Group(g) => {
                if let Some(at) = start.take() {
                    edits.push(at..g.span_open().byte_range().end);
                    edits.push(g.span_close().byte_range());
                }
                remove_wrappers(g.stream(), marker, edits)
            }
            _ => {}
        }
    }
}
fn format_rust(source: &str, marker: &str) -> std::result::Result<String, String> {
    let mut out = rustfmt(source)?;
    let file = syn::parse_file(&out).map_err(|e| e.to_string())?;
    let mut expressions = std::collections::HashMap::new();
    let mut blocks = vec![];
    let mut wrappers = String::new();
    let mut changes = vec![];
    for m in tooling::macros(&file) {
        let markup = syn::parse2::<Markup>(m.tokens.clone()).map_err(|e| e.to_string())?;
        let span = m.delimiter.span();
        let start = span.open().byte_range().end;
        let end = span.close().byte_range().start;
        if preserve(&out, m.tokens.clone(), start, end) {
            continue;
        }
        for token in m.tokens.clone() {
            if let proc_macro2::TokenTree::Group(g) = token
                && g.delimiter() == proc_macro2::Delimiter::Brace
            {
                let span = g.span().byte_range();
                wrappers.push_str(&format!(
                    "fn expr{}() {}\n",
                    blocks.len(),
                    &out[span.clone()]
                ));
                blocks.push(span.start);
            }
        }
        changes.push((start..end, markup, m.path.segments[0].ident == marker));
    }
    if !blocks.is_empty() {
        let formatted = format_rust(&wrappers, marker)?;
        let file = syn::parse_file(&formatted).map_err(|e| e.to_string())?;
        for (item, index) in file.items.iter().zip(blocks) {
            let syn::Item::Fn(f) = item else { continue };
            let body = &formatted[f.block.span().byte_range()];
            let inner = body[1..body.len() - 1].trim();
            expressions.insert(
                index,
                if inner.contains('\n') {
                    body.to_owned()
                } else {
                    format!("{{{inner}}}")
                },
            );
        }
    }
    let printer = Printer {
        src: &out,
        expressions,
    };
    let mut edits = vec![];
    for (range, markup, bare) in changes {
        let indent = out[..range.start]
            .rsplit('\n')
            .next()
            .unwrap()
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect::<String>();
        if bare {
            let prefix = markup
                .factory
                .map(|f| format!("@{} ", path(&f)))
                .unwrap_or_default();
            let tag = printer.tag(&markup.root, &indent);
            edits.push((range, format!("{prefix}{}", tag.trim_start())));
            continue;
        }
        let deeper = format!("{indent}    ");
        let factory = markup
            .factory
            .map(|f| format!("{deeper}@{}\n", path(&f)))
            .unwrap_or_default();
        let element = printer.tag(&markup.root, &deeper);
        edits.push((range, format!("\n{factory}{element}\n{indent}")));
    }
    for (range, text) in edits.into_iter().rev() {
        out.replace_range(range, &text)
    }
    Ok(out)
}
