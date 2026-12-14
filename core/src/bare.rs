//! Discover markup roots on token boundaries. Groups isolate embedded Rust,
//! so comparisons, strings and generic arguments don't count as nested tags.
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree as T};
use quote::quote;

fn punct(t: Option<&T>, ch: char) -> bool {
    matches!(t,Some(T::Punct(p)) if p.as_char()==ch)
}
fn expression_start(ts: &[T]) -> bool {
    match ts.last() {
        None => true,
        Some(T::Ident(i)) => i == "return" || i == "break" || i == "else" || i == "yield",
        Some(T::Group(g)) => g.delimiter() == Delimiter::Brace,
        Some(T::Punct(p)) => match p.as_char() {
            '=' | ';' | ',' | '|' => true,
            ':' => !punct(ts.iter().rev().nth(1), ':'),
            '>' => punct(ts.iter().rev().nth(1), '='),
            _ => false,
        },
        _ => false,
    }
}

// Return the end of the outer element. Let the shared parser diagnose
// mismatched names and malformed attributes, even while editing.
fn element_end(ts: &[T], mut i: usize) -> Option<usize> {
    if punct(ts.get(i), '@') {
        i += 1;
        while matches!(ts.get(i), Some(T::Ident(_))) || punct(ts.get(i), ':') {
            i += 1
        }
    }
    let mut depth = 0usize;
    loop {
        if !punct(ts.get(i), '<') {
            return None;
        }
        i += 1;
        let closing = punct(ts.get(i), '/');
        if closing {
            i += 1
        }
        if !matches!(ts.get(i), Some(T::Ident(_))) {
            return None;
        }
        while !punct(ts.get(i), '>') {
            if punct(ts.get(i), '<') || matches!(ts.get(i),Some(T::Ident(x)) if x=="as") {
                return None;
            }
            ts.get(i)?;
            i += 1;
        }
        if closing {
            depth = depth.checked_sub(1)?
        } else if !punct(ts.get(i - 1), '/') {
            depth += 1
        }
        i += 1;
        if depth == 0 {
            return Some(i);
        }
        while !punct(ts.get(i), '<') {
            ts.get(i)?;
            i += 1;
        }
    }
}

fn rewrite(tokens: TokenStream, record: &mut impl FnMut(&T, &T)) -> TokenStream {
    let ts: Vec<_> = tokens.into_iter().collect();
    let mut out = TokenStream::new();
    let mut i = 0;
    while i < ts.len() {
        if (punct(ts.get(i), '<') || punct(ts.get(i), '@'))
            && expression_start(&ts[..i])
            && let Some(end) = element_end(&ts, i)
        {
            record(&ts[i], &ts[end - 1]);
            let body: TokenStream = ts[i..end].iter().map(|t| group(t, record)).collect();
            out.extend(quote!(::rsx::rsx! {#body}));
            i = end;
        } else {
            // An explicit rsx! already encloses the outer element.
            if i >= 2 && punct(ts.get(i - 1), '!') && matches!(&ts[i-2],T::Ident(n) if n=="rsx") {
                out.extend([ts[i].clone()]);
            } else {
                out.extend([group(&ts[i], record)]);
            }
            i += 1;
        }
    }
    out
}
fn group(t: &T, record: &mut impl FnMut(&T, &T)) -> T {
    if let T::Group(g) = t {
        let mut nested = Group::new(g.delimiter(), rewrite(g.stream(), record));
        nested.set_span(g.span());
        nested.into()
    } else {
        t.clone()
    }
}

pub fn module(input: TokenStream) -> syn::Result<TokenStream> {
    use syn::parse::Parser;
    let (vis, name) = (|s: syn::parse::ParseStream| {
        Ok((s.parse::<syn::Visibility>()?, s.parse::<syn::Ident>()?))
    })
    .parse2(input)?;
    let file = format!("{name}.rsx");
    let path = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| syn::Error::new(name.span(), "expected a Cargo project"))?,
    )
    .join("src")
    .join(&file);
    let source = std::fs::read_to_string(&path)
        .map_err(|e| syn::Error::new(name.span(), format!("{}: {e}", path.display())))?;
    let body = rewrite(
        source.parse().map_err(|e: proc_macro2::LexError| {
            syn::Error::new(name.span(), format!("{file}: {e}"))
        })?,
        &mut |_, _| {},
    );
    Ok(quote! {
        #[cfg(rust_analyzer)]
        #[path=#file]
        #vis mod #name;
        #[cfg(not(rust_analyzer))]
        #vis mod #name {
            const _: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/src/",#file));
            #body
        }
    })
}

#[cfg(feature = "tools")]
pub fn project(source: &str, prefix: &str) -> (String, Vec<(usize, usize)>) {
    let Ok(ts) = source.parse::<TokenStream>() else {
        return (source.to_owned(), vec![]);
    };
    let mut inserts = vec![];
    rewrite(ts, &mut |first, last| {
        inserts.push((first.span().byte_range().start, prefix));
        inserts.push((last.span().byte_range().end, "}"));
    });
    inserts.sort_by_key(|entry| entry.0);
    let mut out = String::new();
    let mut prev = 0;
    for &(at, s) in &inserts {
        out.push_str(&source[prev..at]);
        out.push_str(s);
        prev = at;
    }
    out.push_str(&source[prev..]);
    (
        out,
        inserts.into_iter().map(|(at, s)| (at, s.len())).collect(),
    )
}
