#[proc_macro]
pub fn rsx(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    rsx_core::expand(input.into()).into()
}

#[proc_macro]
pub fn module(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    rsx_core::module(input.into())
        .unwrap_or_else(|err| err.into_compile_error())
        .into()
}
