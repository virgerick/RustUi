//! Macros derive de RustUi.

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, parse_macro_input};

/// Convierte un struct en un modelo observable: genera `<Nombre>Model`, un struct `Copy`
/// con una `Signal` por campo (mismo nombre y visibilidad), e implementa `Observable`.
///
/// ```ignore
/// #[derive(Clone, Observable)]
/// struct Perfil {
///     nombre: String,
///     #[observable(nested)]
///     direccion: Direccion, // también Observable: su campo es `DireccionModel`
/// }
///
/// let perfil = Perfil { .. }.observe();
/// TextField::new("Nombre", perfil.nombre);
/// let copia: Perfil = perfil.get();
/// ```
///
/// Atributos: `#[observable(model = "OtroNombre")]` en el struct; `#[observable(nested)]`
/// en campos cuyo tipo también deriva `Observable`.
#[proc_macro_derive(Observable, attributes(observable))]
pub fn derive_observable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) {
        Ok(ts) => ts.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Ruta al crate reactivo: `rustui::reactive` si el usuario depende de `rustui`, o
/// `rustui_reactive` directamente.
fn reactive_path() -> TokenStream2 {
    match crate_name("rustui") {
        Ok(FoundCrate::Itself) => return quote!(crate::reactive),
        Ok(FoundCrate::Name(n)) => {
            let n = Ident::new(&n, Span::call_site());
            return quote!(::#n::reactive);
        }
        Err(_) => {}
    }
    match crate_name("rustui-reactive") {
        Ok(FoundCrate::Name(n)) => {
            let n = Ident::new(&n, Span::call_site());
            quote!(::#n)
        }
        // Dentro del propio crate (y sus pruebas) existe `extern crate self as rustui_reactive`.
        _ => quote!(::rustui_reactive),
    }
}

struct Options {
    model: Option<Ident>,
    nested: bool,
}

fn options(attrs: &[syn::Attribute]) -> syn::Result<Options> {
    let mut o = Options {
        model: None,
        nested: false,
    };
    for attr in attrs.iter().filter(|a| a.path().is_ident("observable")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("nested") {
                o.nested = true;
                Ok(())
            } else if meta.path.is_ident("model") {
                let s: syn::LitStr = meta.value()?.parse()?;
                o.model = Some(s.parse()?);
                Ok(())
            } else {
                Err(meta.error("se esperaba `nested` o `model = \"Nombre\"`"))
            }
        })?;
    }
    Ok(o)
}

fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let rx = reactive_path();
    let name = &input.ident;
    let vis = &input.vis;
    let opts = options(&input.attrs)?;
    if opts.nested {
        return Err(syn::Error::new_spanned(
            name,
            "`nested` va en los campos, no en el struct",
        ));
    }
    let model = opts.model.unwrap_or_else(|| format_ident!("{}Model", name));

    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            name,
            "Observable solo se puede derivar en structs",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            name,
            "Observable necesita un struct con campos con nombre",
        ));
    };

    let mut decls = Vec::new();
    let mut observe = Vec::new();
    let mut get = Vec::new();
    let mut get_untracked = Vec::new();
    let mut set = Vec::new();
    let mut bounds = Vec::new();
    for f in &fields.named {
        let ident = f.ident.as_ref().expect("campo con nombre");
        let ty = &f.ty;
        let fvis = &f.vis;
        let doc = f.attrs.iter().filter(|a| a.path().is_ident("doc"));
        let fo = options(&f.attrs)?;
        if fo.model.is_some() {
            return Err(syn::Error::new_spanned(ident, "`model` va en el struct"));
        }
        if fo.nested {
            let mty = quote!(<#ty as #rx::Observable>::Model);
            decls.push(quote!(#(#doc)* #fvis #ident: #mty));
            observe.push(quote!(#ident: #rx::Observable::observe(value.#ident)));
            get.push(quote!(#ident: #rx::ObservableModel::get(&self.#ident)));
            get_untracked.push(quote!(#ident: #rx::ObservableModel::get_untracked(&self.#ident)));
            set.push(quote!(#rx::ObservableModel::set(&self.#ident, value.#ident)));
            bounds.push(quote!(#ty: #rx::Observable));
        } else {
            decls.push(quote!(#(#doc)* #fvis #ident: #rx::Signal<#ty>));
            observe.push(quote!(#ident: #rx::state(value.#ident)));
            get.push(quote!(#ident: self.#ident.get()));
            get_untracked.push(quote!(#ident: self.#ident.get_untracked()));
            set.push(quote!(self.#ident.set(value.#ident)));
            bounds.push(quote!(#ty: ::core::clone::Clone + 'static));
        }
    }

    let (impl_g, ty_g, where_g) = input.generics.split_for_impl();
    let mut where_all: Vec<TokenStream2> = where_g
        .map(|w| w.predicates.iter().map(|p| quote!(#p)).collect())
        .unwrap_or_default();
    where_all.extend(bounds);
    let model_doc = format!(
        "Modelo observable de [`{name}`]: una señal por campo. Es `Copy`; se crea con \
         `Observable::observe`."
    );

    Ok(quote! {
        #[doc = #model_doc]
        #vis struct #model #impl_g #where_g {
            #(#decls,)*
        }

        impl #impl_g ::core::clone::Clone for #model #ty_g where #(#where_all,)* {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl #impl_g ::core::marker::Copy for #model #ty_g where #(#where_all,)* {}

        impl #impl_g #rx::Observable for #name #ty_g where #(#where_all,)* Self: 'static {
            type Model = #model #ty_g;

            fn observe(self) -> Self::Model {
                let value = self;
                #model { #(#observe,)* }
            }
        }

        impl #impl_g #rx::ObservableModel for #model #ty_g where #(#where_all,)* #name #ty_g: 'static {
            type Value = #name #ty_g;

            fn get(&self) -> Self::Value {
                #name { #(#get,)* }
            }

            fn get_untracked(&self) -> Self::Value {
                #name { #(#get_untracked,)* }
            }

            fn set(&self, value: Self::Value) {
                #rx::batch(|| { #(#set;)* });
            }
        }

        // Atajos sin importar el trait.
        impl #impl_g #model #ty_g where #(#where_all,)* #name #ty_g: 'static {
            /// Copia del valor completo (registra dependencia de todos los campos).
            #vis fn get(&self) -> #name #ty_g {
                #rx::ObservableModel::get(self)
            }

            /// Copia del valor completo sin registrar dependencias.
            #vis fn get_untracked(&self) -> #name #ty_g {
                #rx::ObservableModel::get_untracked(self)
            }

            /// Reemplaza todos los campos a la vez (en un solo `batch`).
            #vis fn set(&self, value: #name #ty_g) {
                #rx::ObservableModel::set(self, value)
            }
        }
    })
}

/// Registra una función `fn() -> impl View` como preview: se ve aislada con
/// `RUSTUI_PREVIEW=1 cargo run` (o `rustui::preview::run()`), sin navegar la app.
/// Solo existe en compilaciones de depuración.
///
/// ```ignore
/// #[preview]
/// fn tarjeta() -> impl View { Tarjeta::new("Hola") }
///
/// #[preview("Tarjeta en modo largo")]
/// fn tarjeta_larga() -> impl View { Tarjeta::new("Un texto muy largo…") }
/// ```
#[proc_macro_attribute]
pub fn preview(attr: TokenStream, item: TokenStream) -> TokenStream {
    let title = if attr.is_empty() {
        None
    } else {
        Some(parse_macro_input!(attr as syn::LitStr))
    };
    let func = parse_macro_input!(item as syn::ItemFn);
    match expand_preview(title, &func) {
        Ok(ts) => ts.into(),
        Err(e) => {
            let e = e.to_compile_error();
            quote!(#func #e).into()
        }
    }
}

fn expand_preview(title: Option<syn::LitStr>, func: &syn::ItemFn) -> syn::Result<TokenStream2> {
    let sig = &func.sig;
    if !sig.inputs.is_empty() || !sig.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &sig.inputs,
            "#[preview] va en funciones sin parámetros ni genéricos: `fn nombre() -> impl View`",
        ));
    }
    if sig.asyncness.is_some() {
        return Err(syn::Error::new_spanned(
            sig,
            "#[preview] no admite funciones async",
        ));
    }
    let rustui = match crate_name("rustui") {
        Ok(FoundCrate::Itself) => quote!(crate),
        Ok(FoundCrate::Name(n)) => {
            let n = Ident::new(&n, Span::call_site());
            quote!(::#n)
        }
        Err(_) => {
            return Err(syn::Error::new_spanned(
                &sig.ident,
                "#[preview] necesita depender del crate `rustui`",
            ));
        }
    };
    let ident = &sig.ident;
    let name = ident.to_string();
    let title = title.map_or_else(|| name.replace('_', " "), |t| t.value());
    Ok(quote! {
        // En release la preview no se registra: que eso no genere avisos de código muerto.
        #[cfg_attr(not(debug_assertions), allow(dead_code))]
        #func

        #[cfg(debug_assertions)]
        #rustui::__private::inventory::submit! {
            #rustui::preview::Preview {
                title: #title,
                name: #name,
                module: ::core::module_path!(),
                file: ::core::file!(),
                line: ::core::line!(),
                build: || #rustui::__private::boxed(#ident()),
            }
        }
    })
}
