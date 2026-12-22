use super::{normalized, Fact};
use std::collections::BTreeMap;
use std::path::Path;
use syn::parse::Parser;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
#[derive(Default)]
struct Collector {
    scope: Vec<String>,
    facts: Vec<Fact>,
    aliases: std::collections::BTreeSet<String>,
    bindings: BTreeMap<String, bool>,
}
impl Collector {
    fn url_receiver(&self, expr: &syn::Expr) -> bool {
        if let Some(is_url) = self.constructor_kind(expr) {
            return is_url;
        }
        if let syn::Expr::Path(path) = expr {
            if let Some(name) = path.path.get_ident() {
                if let Some(is_url) = self.bindings.get(&name.to_string()) {
                    return *is_url;
                }
            }
        }
        if let syn::Expr::Paren(paren) = expr {
            return self.url_receiver(&paren.expr);
        }
        if let syn::Expr::Reference(reference) = expr {
            return self.url_receiver(&reference.expr);
        }
        self.url_text(&normalized(expr.span()))
    }
    fn path_kind(&self, path: &syn::Path) -> Option<bool> {
        if path
            .segments
            .iter()
            .any(|part| part.ident == "Path" || part.ident == "PathBuf")
        {
            return Some(false);
        }
        path.segments
            .iter()
            .any(|part| part.ident == "Url" || self.aliases.contains(&part.ident.to_string()))
            .then_some(true)
    }

    fn call_kind(&self, call: &syn::ExprCall) -> Option<bool> {
        let syn::Expr::Path(path) = call.func.as_ref() else {
            return None;
        };
        match path.qself.as_ref().map(|qself| qself.ty.as_ref()) {
            Some(syn::Type::Path(ty)) => self.path_kind(&ty.path),
            _ => self.path_kind(&path.path),
        }
    }

    fn constructor_kind(&self, expr: &syn::Expr) -> Option<bool> {
        match expr {
            syn::Expr::Paren(value) => self.constructor_kind(&value.expr),
            syn::Expr::Reference(value) => self.constructor_kind(&value.expr),
            syn::Expr::Try(value) => self.constructor_kind(&value.expr),
            syn::Expr::Call(call) => self.call_kind(call),
            _ => None,
        }
    }

    fn typed_binding(&mut self, pattern: &syn::Pat, ty: &syn::Type) {
        let syn::Pat::Ident(binding) = pattern else {
            return;
        };
        let text = normalized(ty.span());
        let is_path = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|name| ["Path", "PathBuf"].contains(&name));
        let signal = if is_path {
            Some(false)
        } else if self.url_text(&text) {
            Some(true)
        } else {
            None
        };
        self.bindings.remove(&binding.ident.to_string());
        if let Some(is_url) = signal {
            self.bindings.insert(binding.ident.to_string(), is_url);
        }
    }
    fn url_text(&self, text: &str) -> bool {
        let names: Vec<_> = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .collect();
        if names.contains(&"Path") || names.contains(&"PathBuf") {
            return false;
        }
        names.iter().any(|name| {
            ["Url", "url", "base", "base_url"].contains(name)
                || self.aliases.contains(*name)
                || self.bindings.get(*name).copied().unwrap_or(false)
        })
    }
    fn url_call(&self, call: &syn::ExprCall) -> bool {
        let syn::Expr::Path(path) = call.func.as_ref() else {
            return false;
        };
        path.path.segments.iter().any(|part| {
            let name = part.ident.to_string();
            ["Url", "url", "utf8_percent_encode", "percent_decode_str"].contains(&name.as_str())
                || self.aliases.contains(&name)
        }) || self.call_kind(call) == Some(true)
    }
    fn record(&mut self, span: proc_macro2::Span) {
        self.facts.push(Fact {
            site: self.scope.join("::"),
            kind: "url",
            tokens: normalized(span),
            line: span.start().line,
        });
    }
}
fn diagnostic_label(call: &syn::ExprCall, index: usize, arg: &syn::Expr) -> bool {
    if index != 1 {
        return false;
    }
    let syn::Expr::Path(path) = call.func.as_ref() else {
        return false;
    };
    if path
        .path
        .segments
        .last()
        .is_none_or(|part| part.ident != "read_body_bounded")
    {
        return false;
    }
    let syn::Expr::Lit(literal) = arg else {
        return false;
    };
    let syn::Lit::Str(_) = &literal.lit else {
        return false;
    };
    true
}
fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && match &attr.meta {
                syn::Meta::List(meta) => meta.tokens.to_string() == "test",
                syn::Meta::Path(_) | syn::Meta::NameValue(_) => false,
            }
    })
}
impl<'ast> Visit<'ast> for Collector {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if test_only(&node.attrs) {
            return;
        }
        self.scope.push(node.ident.to_string());
        visit::visit_item_mod(self, node);
        self.scope.pop();
    }
    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if test_only(&node.attrs) {
            return;
        }
        let owner = normalized(node.self_ty.span());
        let owner = match &node.trait_ {
            Some((path, _)) => format!("{} for {owner}", normalized(path.span())),
            None => owner,
        };
        self.scope.push(format!("impl[{owner}]"));
        visit::visit_item_impl(self, node);
        self.scope.pop();
    }
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if test_only(&node.attrs) {
            return;
        }
        let bindings = std::mem::take(&mut self.bindings);
        self.scope.push(node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
        self.scope.pop();
        self.bindings = bindings;
    }
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if test_only(&node.attrs) {
            return;
        }
        let bindings = std::mem::take(&mut self.bindings);
        self.scope.push(node.sig.ident.to_string());
        visit::visit_impl_item_fn(self, node);
        self.scope.pop();
        self.bindings = bindings;
    }
    fn visit_fn_arg(&mut self, node: &'ast syn::FnArg) {
        if let syn::FnArg::Typed(arg) = node {
            self.typed_binding(&arg.pat, &arg.ty);
        }
        visit::visit_fn_arg(self, node);
    }
    fn visit_block(&mut self, node: &'ast syn::Block) {
        let bindings = self.bindings.clone();
        visit::visit_block(self, node);
        self.bindings = bindings;
    }
    fn visit_local(&mut self, node: &'ast syn::Local) {
        visit::visit_local(self, node);
        if let syn::Pat::Type(typed) = &node.pat {
            self.typed_binding(&typed.pat, &typed.ty);
        } else if let syn::Pat::Ident(binding) = &node.pat {
            let signal = node.init.as_ref().and_then(|init| {
                self.constructor_kind(&init.expr)
                    .or_else(|| self.url_receiver(&init.expr).then_some(true))
            });
            self.bindings.remove(&binding.ident.to_string());
            if let Some(is_url) = signal {
                self.bindings.insert(binding.ident.to_string(), is_url);
            }
        }
    }
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if self.url_call(node) {
            self.record(node.span());
        }
        self.visit_expr(&node.func);
        for (index, arg) in node.args.iter().enumerate() {
            if !diagnostic_label(node, index, arg) {
                self.visit_expr(arg);
            }
        }
    }
    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        if [
            "host_str",
            "scheme",
            "origin",
            "fragment",
            "set_path",
            "set_query",
            "set_fragment",
            "query_pairs",
            "query_pairs_mut",
            "port",
            "port_or_known_default",
        ]
        .contains(&name.as_str())
            || (name == "query" && node.args.is_empty())
            || ([
                "join",
                "path",
                "username",
                "password",
                "set_username",
                "set_password",
            ]
            .contains(&name.as_str())
                && self.url_receiver(&node.receiver))
            || (["trim_end_matches", "trim_start_matches", "trim_matches"].contains(&name.as_str())
                && normalized(node.span()).contains('/'))
        {
            self.record(node.span());
        }
        visit::visit_expr_method_call(self, node);
    }
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}
    fn visit_lit_str(&mut self, node: &'ast syn::LitStr) {
        let value = node.value();
        if !value.chars().any(char::is_whitespace)
            && [
                "rest/",
                "/rest",
                "xmlrpc.cgi",
                "show_bug.cgi",
                "buglist.cgi",
            ]
            .iter()
            .any(|part| value.contains(part))
        {
            self.record(node.span());
        }
    }
    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let name = node.path.segments.last().map(|part| part.ident.to_string());
        if name.as_deref().is_some_and(|name| {
            ["format", "format_args", "write", "writeln", "vec"].contains(&name)
        }) {
            let parser = syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
            let values = parser.parse2(node.tokens.clone());
            if let Ok(values) = values {
                for value in values {
                    self.visit_expr(&value);
                }
            } else if name.as_deref() == Some("vec") {
                let group =
                    proc_macro2::Group::new(proc_macro2::Delimiter::Bracket, node.tokens.clone());
                let tokens = proc_macro2::TokenStream::from(proc_macro2::TokenTree::Group(group));
                if let Ok(repeat) = syn::parse2::<syn::ExprRepeat>(tokens) {
                    self.visit_expr(&repeat.expr);
                    self.visit_expr(&repeat.len);
                }
            }
        }
        visit::visit_macro(self, node);
    }
}
fn collect(file: &str, source: &str) -> Result<Vec<Fact>, String> {
    let ast = syn::parse_file(source).map_err(|error| {
        format!(
            "{file}:{}: cannot parse Rust: {error}; repair covered source",
            error.span().start().line
        )
    })?;
    let mut aliases = Aliases::default();
    aliases.visit_file(&ast);
    let mut collector = Collector {
        aliases: aliases.names,
        ..Collector::default()
    };
    collector.visit_file(&ast);
    Ok(collector.facts)
}
pub(super) fn run(root: &Path, inventory: bool) -> Result<(), String> {
    let mut files = Vec::new();
    super::discover(&root.join("src"), &mut files)
        .map_err(|error| format!("src: {error}; restore covered sources"))?;
    files.sort();
    let mut actual = BTreeMap::new();
    let mut locations = BTreeMap::new();
    for path in files {
        let file = super::policy_path(path.strip_prefix(root).map_err(|e| e.to_string())?);
        let source = std::fs::read_to_string(&path)
            .map_err(|error| format!("{file}: {error}; restore covered source"))?;
        let facts = collect(&file, &source)?;
        for fact in &facts {
            locations
                .entry(fact.key(&file))
                .or_insert_with(Vec::new)
                .push(fact.line);
        }
        actual.extend(super::counts(&file, &facts));
    }
    if inventory {
        for (key, count) in actual {
            println!("{count}\t{key}\tREVIEW REQUIRED");
        }
        return Ok(());
    }
    let label = "tools/http-diagnostics/server-urls.tsv";
    let policy = std::fs::read_to_string(root.join(label))
        .map_err(|error| format!("{label}: {error}; restore reviewed inventory"))?;
    super::check_classifications_for(
        &actual,
        &locations,
        &parse_policy(&policy, label)?,
        label,
        "use crate::server_url or review a specialized URL exception",
    )
}
fn parse_policy(policy: &str, label: &str) -> Result<BTreeMap<String, super::Approved>, String> {
    let policy = policy
        .lines()
        .map(|line| {
            if line.starts_with('#') {
                return line.to_owned();
            }
            let mut fields: Vec<_> = line.split('\t').collect();
            if fields.len() == 6 {
                fields[5] = fields[5].trim();
            }
            fields.join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n");
    super::parse_policy_for(&policy, label)
}

#[derive(Default)]
struct Aliases {
    names: std::collections::BTreeSet<String>,
}
impl<'ast> Visit<'ast> for Aliases {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if !test_only(&node.attrs) {
            visit::visit_item_mod(self, node);
        }
    }
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if !test_only(&node.attrs) {
            visit::visit_item_fn(self, node);
        }
    }
    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if !test_only(&node.attrs) {
            visit::visit_item_impl(self, node);
        }
    }
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        if !test_only(&node.attrs) {
            visit::visit_impl_item_fn(self, node);
        }
    }
    fn visit_use_rename(&mut self, node: &'ast syn::UseRename) {
        if ["Url", "utf8_percent_encode", "percent_decode_str"]
            .iter()
            .any(|name| node.ident == name)
        {
            self.names.insert(node.rename.to_string());
        }
    }
    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        if let syn::Type::Path(path) = node.ty.as_ref() {
            if path
                .path
                .segments
                .last()
                .is_some_and(|part| part.ident == "Url")
            {
                self.names.insert(node.ident.to_string());
            }
        }
    }
}

#[cfg(test)]
#[path = "server_urls_tests.rs"]
mod tests;
