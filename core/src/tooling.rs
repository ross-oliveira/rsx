use super::*;

use syn::visit::Visit;
use syn::visit_mut::{self, VisitMut};

fn is_rsx(m: &syn::Macro) -> bool {
    m.path.segments.last().is_some_and(|s| s.ident == "rsx")
}

/// Expand a complete module for inspection or another Rust build pipeline.
pub fn compile(source: &str) -> Result<String> {
    #[derive(Default)]
    struct Lower {
        error: Option<syn::Error>,
    }
    impl Lower {
        fn lower(&mut self, m: &syn::Macro) -> Option<syn::Expr> {
            let result = syn::parse2::<Markup>(m.tokens.clone())
                .and_then(|markup| syn::parse2(markup.root.emit(markup.factory.as_ref())));
            match result {
                Ok(expr) => Some(expr),
                Err(e) => {
                    self.error.get_or_insert(e);
                    None
                }
            }
        }
    }
    impl VisitMut for Lower {
        fn visit_expr_mut(&mut self, expr: &mut syn::Expr) {
            if let syn::Expr::Macro(m) = expr
                && is_rsx(&m.mac)
                && let Some(value) = self.lower(&m.mac)
            {
                *expr = value;
            }
            visit_mut::visit_expr_mut(self, expr)
        }
        fn visit_stmt_mut(&mut self, stmt: &mut syn::Stmt) {
            if let syn::Stmt::Macro(m) = stmt
                && is_rsx(&m.mac)
                && let Some(value) = self.lower(&m.mac)
            {
                *stmt = syn::Stmt::Expr(value, m.semi_token);
            }
            visit_mut::visit_stmt_mut(self, stmt)
        }
    }
    let (rust, _) = project(source, "::rsx::rsx!{");
    let mut file = syn::parse_file(&rust)?;
    let mut lower = Lower::default();
    lower.visit_file_mut(&mut file);
    if let Some(e) = lower.error {
        return Err(e);
    }
    Ok(prettyplease::unparse(&file))
}

pub(super) fn macros(file: &syn::File) -> Vec<&syn::Macro> {
    #[derive(Default)]
    struct Find<'a>(Vec<&'a syn::Macro>);
    impl<'a> Visit<'a> for Find<'a> {
        fn visit_macro(&mut self, m: &'a syn::Macro) {
            if is_rsx(m) {
                self.0.push(m)
            }
        }
    }
    let mut find = Find::default();
    find.visit_file(file);
    find.0
}

pub fn diagnostics(source: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let Ok(file) = syn::parse_file(source) else {
        return vec![];
    };
    macros(&file)
        .into_iter()
        .filter_map(|m| {
            syn::parse2::<Markup>(m.tokens.clone()).err().map(|e| {
                let range = e.span().byte_range();
                (
                    if range.is_empty() {
                        m.path.span().byte_range()
                    } else {
                        range
                    },
                    e.to_string(),
                )
            })
        })
        .collect()
}

/// Closing tags have no corresponding Rust token after expansion.
pub fn opening_tag(source: &str, offset: usize) -> Option<usize> {
    fn lookup(t: &Tag, pos: usize) -> Option<usize> {
        if let Some(close) = &t.close {
            for (c, o) in close.segments.iter().zip(&t.name.segments) {
                let span = c.ident.span().byte_range();
                if (span.start..=span.end).contains(&pos) {
                    return Some(o.ident.span().byte_range().start);
                }
            }
        }
        t.children.iter().find_map(|c| match c {
            Child::Tag(t) => lookup(t, pos),
            _ => None,
        })
    }
    let file = syn::parse_file(source).ok()?;
    macros(&file)
        .into_iter()
        .find_map(|m| lookup(&syn::parse2::<Markup>(m.tokens.clone()).ok()?.root, offset))
}

/// Local markup completions remain available while the macro is incomplete.
pub fn completions(source: &str, pos: usize) -> Vec<(String, String)> {
    let Some(before) = source.get(..pos) else {
        return vec![];
    };
    let Some((prefix, partial)) = before.rsplit_once('<') else {
        return vec![];
    };
    if partial.contains(['>', '{']) || partial.starts_with('/') {
        return vec![];
    }
    let Ok(file) = syn::parse_file(source) else {
        return vec![];
    };
    if !macros(&file).iter().any(|m| {
        let span = m.delimiter.span();
        span.open().byte_range().end <= prefix.len() && pos <= span.close().byte_range().start
    }) {
        return vec![];
    }
    let mut result = vec![];
    let attr = partial.contains(char::is_whitespace);
    let tag = partial.split_whitespace().next().unwrap_or("");
    for item in file.items {
        match item {
            syn::Item::Struct(s) if attr && s.ident == tag => {
                for field in s.fields {
                    if let Some(key) = field.ident {
                        let ty = field.ty;
                        result.push((key.to_string(), quote!(#ty).to_string()));
                    }
                }
            }
            syn::Item::Struct(s) if !attr => result.push((s.ident.to_string(), "struct".into())),
            syn::Item::Fn(f) if !attr => result.push((f.sig.ident.to_string(), "function".into())),
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_input_and_unicode_diagnostics() {
        let src = "fn f(){let π = 0; rsx!{<A></B>}}";
        let errors = diagnostics(src);
        assert_eq!(&src[errors[0].0.clone()], "B");
        for s in ["<A a a />", "<A>", "<A a=bad />", "<A/> <B/>"] {
            assert!(compile(&format!("fn render() {{ rsx!{{ {s} }} }}")).is_err());
        }
    }
    #[test]
    fn output_is_ordinary_rust() {
        let out = compile("fn f(){rsx!{<outer><Child key={5}/></outer>}}").unwrap();
        assert!(!out.contains("rsx!"));
        assert!(out.contains("outer(Child { key: 5 })"));
    }
    #[test]
    fn format_is_idempotent() {
        let src = "fn render(){ let x=1;rsx!{<row gap={x+1}><text>\"🦀\"</text></row>} }";
        let out = crate::format(src).unwrap();
        assert!(out.contains("gap={x + 1}"));
        assert!(out.contains("let x = 1;"));
        assert_eq!(out, crate::format(&out).unwrap());
        assert_eq!(compile(src).unwrap(), compile(&out).unwrap());
    }
    #[test]
    fn formatting_does_not_discard_comments() {
        let src = "fn render(){rsx!{<row> /* a */ {42} </row>} }";
        assert!(crate::format(src).unwrap().contains("/* a */"));
    }
}

#[cfg(test)]
mod bare_tests {
    use super::*;

    #[test]
    fn parse_and_format_bare_expressions() {
        let src = r#"fn f<T: Trait>(a: i32,b:i32) {
            let n = <T as Trait>::VALUE;
            let c=<Icon n={a+1}/>;
            if a < b {return <View>{c}</View>;}
            <View>{if a > b {<Icon n={n}/>}else{<Icon n={b}/>}}</View>
        }"#;
        let out = crate::format(src).unwrap();
        assert!(!out.contains("rsx!"));
        assert!(out.contains("let c = <Icon n={a + 1} />;"));
        assert!(out.contains("return <View>{c}</View>;"));
        assert_eq!(crate::format(&out).unwrap(), out);
        let rust = compile(&out).unwrap();
        assert!(rust.contains("<T as Trait>::VALUE"));
        assert!(!rust.contains("rsx!"));
        assert!(rust.contains("View {"));
    }

    #[test]
    fn literals_comments_and_factories() {
        let src = r#"fn f(){let s="<A/>"; @rsx::jsx <div> /* keep */ <span>{s}</span></div>}"#;
        let out = crate::format(src).unwrap();
        assert!(out.contains("/* keep */"));
        assert!(!out.contains("rsx!"));
        assert!(compile(&out).unwrap().contains("rsx::jsx("));
    }
}
