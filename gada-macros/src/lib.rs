use proc_macro::{TokenStream, TokenTree};

#[proc_macro_attribute]
pub fn compile(_attr: TokenStream, item: TokenStream) -> TokenStream {
    if !is_fn_item(item.clone()) {
        panic!("#[compile] can only be applied to functions");
    }
    item
}

fn is_fn_item(item: TokenStream) -> bool {
    let tokens: Vec<TokenTree> = item.into_iter().collect();
    let mut i = 0;

    while i < tokens.len() {
        match &tokens[i] {
            TokenTree::Punct(p) if p.as_char() == '#' => {
                if i + 1 < tokens.len() && matches!(&tokens[i + 1], TokenTree::Group(_)) {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            TokenTree::Ident(id) => match id.to_string().as_str() {
                "pub" | "async" | "unsafe" | "const" | "extern" | "crate" => i += 1,
                "fn" => return true,
                _ => return false,
            },
            TokenTree::Punct(_) => return false,
            TokenTree::Literal(_) => i += 1,
            TokenTree::Group(_) => return false,
        }
    }

    false
}
