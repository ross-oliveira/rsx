//! Shared parser for the proc macro, formatter and language server.
use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{
    Ident, Lit, LitStr, Path, Result, Token,
    parse::{Parse, ParseStream},
    spanned::Spanned,
};

pub struct Markup {
    pub factory: Option<Path>,
    pub root: Tag,
}
pub struct Tag {
    pub open: Span,
    pub name: Path,
    pub attrs: Vec<(Ident, Value)>,
    pub children: Vec<Child>,
    pub close: Option<Path>,
    pub end: Span,
}
pub enum Child {
    Tag(Tag),
    Value(Value),
}
pub enum Value {
    Literal(Lit),
    Expr(syn::Block),
    Flag,
}

impl Parse for Value {
    fn parse(s: ParseStream) -> Result<Self> {
        if s.peek(syn::token::Brace) {
            return Ok(Self::Expr(s.parse()?));
        }
        if s.peek(Lit) {
            return Ok(Self::Literal(s.parse()?));
        }
        Err(s.error("expected a literal or { Rust expression }"))
    }
}
impl Parse for Markup {
    fn parse(s: ParseStream) -> Result<Self> {
        let factory = if s.peek(Token![@]) {
            s.parse::<Token![@]>()?;
            Some(s.call(Path::parse_mod_style)?)
        } else {
            None
        };
        Ok(Self {
            factory,
            root: s.parse()?,
        })
    }
}
impl Parse for Tag {
    fn parse(s: ParseStream) -> Result<Self> {
        let open = s.parse::<Token![<]>()?.span;
        let name = s.call(Path::parse_mod_style)?;
        let mut attrs: Vec<(Ident, Value)> = Vec::new();
        while s.peek(Ident) {
            let key: Ident = s.parse()?;
            if attrs.iter().any(|(k, _)| *k == key) {
                return Err(syn::Error::new(key.span(), "duplicate RSX attribute"));
            }
            let value = if s.peek(Token![=]) {
                s.parse::<Token![=]>()?;
                s.parse()?
            } else {
                Value::Flag
            };
            attrs.push((key, value));
        }
        let mut children = vec![];
        let close = if s.peek(Token![/]) {
            s.parse::<Token![/]>()?;
            None
        } else {
            s.parse::<Token![>]>()?;
            while !(s.peek(Token![<]) && s.peek2(Token![/])) {
                if s.is_empty() {
                    return Err(syn::Error::new(name.span(), "missing closing tag"));
                }
                children.push(if s.peek(Token![<]) {
                    Child::Tag(s.parse()?)
                } else {
                    Child::Value(s.parse()?)
                });
            }
            s.parse::<Token![<]>()?;
            s.parse::<Token![/]>()?;
            let end = s.call(Path::parse_mod_style)?;
            if !name
                .segments
                .iter()
                .map(|x| &x.ident)
                .eq(end.segments.iter().map(|x| &x.ident))
                || name.leading_colon.is_some() != end.leading_colon.is_some()
            {
                return Err(syn::Error::new(
                    end.span(),
                    format!("expected </{}>", quote!(#name)),
                ));
            }
            Some(end)
        };
        let end = s.parse::<Token![>]>()?.span;
        Ok(Self {
            open,
            name,
            attrs,
            children,
            close,
            end,
        })
    }
}
impl Value {
    // Only builder attributes are method invocations. Struct fields, factory
    // props and children keep their original values, including tuples.
    fn method_args(&self) -> TokenStream {
        match self {
            Self::Flag => return TokenStream::new(),
            Self::Expr(block) => {
                if let [syn::Stmt::Expr(syn::Expr::Tuple(tuple), None)] = &block.stmts[..]
                    && tuple.elems.len() >= 2
                    && tuple.attrs.is_empty()
                {
                    let args = &tuple.elems;
                    return quote!(#args);
                }
            }
            Self::Literal(_) => {}
        }
        self.tokens()
    }

    fn tokens(&self) -> TokenStream {
        match self {
            Self::Flag => quote!(true),
            Self::Literal(l) => quote!(#l),
            Self::Expr(b) => match &b.stmts[..] {
                [syn::Stmt::Expr(expr, None)] => quote!(#expr),
                _ => quote!(#b),
            },
        }
    }
}
impl Tag {
    fn emit(&self, factory: Option<&Path>) -> TokenStream {
        let name = &self.name;
        let kids: Vec<_> = self
            .children
            .iter()
            .map(|c| match c {
                Child::Tag(t) => t.emit(factory),
                Child::Value(v) => {
                    let v = v.tokens();
                    if factory.is_some() {
                        quote!(::core::convert::Into::into(#v))
                    } else {
                        v
                    }
                }
            })
            .collect();
        if let Some(f) = factory {
            let tag = LitStr::new(&quote!(#name).to_string().replace(' ', ""), name.span());
            let props = self.attrs.iter().map(|(k, v)| {
                let key = LitStr::new(&k.to_string(), k.span());
                let value = v.tokens();
                quote!((#key,::core::convert::Into::into(#value)))
            });
            return quote!(#f(#tag,::std::vec![#(#props),*],::std::vec![#(#kids),*]));
        }
        let content = match kids.as_slice() {
            [] if self.close.is_none() => TokenStream::new(),
            [one] => quote!(#one),
            _ => quote!((#(#kids,)*)),
        };
        if name
            .segments
            .last()
            .unwrap()
            .ident
            .to_string()
            .starts_with(char::is_uppercase)
        {
            let attrs = self.attrs.iter().map(|(k, v)| {
                let v = v.tokens();
                quote!(#k:#v,)
            });
            let child = (!kids.is_empty()).then(|| quote!(children:#content));
            quote_spanned!(name.span()=> #name { #(#attrs)* #child })
        } else {
            let attrs = self.attrs.iter().map(|(k, v)| {
                let args = v.method_args();
                quote!(.#k(#args))
            });
            quote!(#name(#content) #(#attrs)*)
        }
    }
}
pub fn expand(input: TokenStream) -> TokenStream {
    match syn::parse2::<Markup>(input) {
        Ok(m) => m.root.emit(m.factory.as_ref()),
        Err(err) => err.into_compile_error(),
    }
}

#[cfg(feature = "tools")]
mod format;
#[cfg(feature = "tools")]
mod tooling;
#[cfg(feature = "tools")]
pub use format::format;
#[cfg(feature = "tools")]
pub use tooling::*;
mod bare;
pub use bare::module;
#[cfg(feature = "tools")]
pub use bare::project;
