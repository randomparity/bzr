mod server_urls;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use proc_macro2::{Span, TokenStream};
use syn::parse::Parser;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Macro};

#[derive(Clone, Debug)]
struct Fact {
    site: String,
    kind: &'static str,
    tokens: String,
    line: usize,
}

impl Fact {
    fn key(&self, file: &str) -> String {
        format!("{}\t{}\t{}\t{}", self.kind, file, self.site, self.tokens)
    }
}

fn normalized(span: Span) -> String {
    let Some(text) = span.source_text() else {
        return "<unavailable-source>".into();
    };
    match text.parse::<TokenStream>() {
        Ok(tokens) => tokens.to_string().escape_default().to_string(),
        Err(_) => "<invalid-tokens>".into(),
    }
}

#[derive(Default)]
struct Collector {
    scope: Vec<String>,
    facts: Vec<Fact>,
}

impl Collector {
    fn record(&mut self, kind: &'static str, span: Span) {
        self.facts.push(Fact {
            site: self.scope.join("::"),
            kind,
            tokens: normalized(span),
            line: span.start().line,
        });
    }
}

fn safe_value(expr: &Expr) -> bool {
    match expr {
        Expr::Lit(_) => true,
        Expr::Assign(assign) => safe_value(&assign.right),
        Expr::Macro(expr) => expr.mac.path.is_ident("format") && safe_macro(&expr.mac),
        Expr::MethodCall(call) => {
            ["as_str", "into", "to_owned", "to_string"]
                .iter()
                .any(|name| call.method == name)
                && call.args.is_empty()
                && safe_value(&call.receiver)
        }
        Expr::Call(call) => {
            let Expr::Path(path) = call.func.as_ref() else {
                return false;
            };
            let names: Vec<_> = path
                .path
                .segments
                .iter()
                .map(|s| s.ident.to_string())
                .collect();
            names.len() == 3
                && names[0] == "crate"
                && names[1] == "http"
                && [
                    "safe_url",
                    "diagnostic_text",
                    "redacted_body_excerpt",
                    "single_line_body_preview",
                ]
                .contains(&names[2].as_str())
        }
        _ => false,
    }
}

fn literal_has_implicit_capture(value: &str) -> bool {
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
            } else {
                let mut field = String::new();
                for ch in chars.by_ref() {
                    if ch == '}' {
                        break;
                    }
                    field.push(ch);
                }
                if !["", ":?", ":#?"].contains(&field.as_str()) {
                    return true;
                }
            }
        }
    }
    false
}

fn safe_macro(mac: &Macro) -> bool {
    let parser = syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated;
    let Ok(args) = parser.parse2(mac.tokens.clone()) else {
        return false;
    };
    if args.is_empty() {
        return false;
    }
    for arg in args {
        if let Expr::Lit(lit) = &arg {
            if let syn::Lit::Str(text) = &lit.lit {
                // Implicit captures are inputs even when a macro has only one literal token.
                if literal_has_implicit_capture(&text.value()) {
                    return false;
                }
            }
        }
        if !safe_value(&arg) {
            return false;
        }
    }
    true
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        self.scope.push(node.ident.to_string());
        visit::visit_item_mod(self, node);
        self.scope.pop();
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.scope.push(node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
        self.scope.pop();
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.scope.push(node.sig.ident.to_string());
        visit::visit_impl_item_fn(self, node);
        self.scope.pop();
    }

    fn visit_expr_tuple(&mut self, node: &'ast syn::ExprTuple) {
        // Uniform candidates, independent of whether a builder consumes them directly,
        // through a vec/push/map, or via another producer. Non-key pairs need explicit review.
        if node.elems.len() == 2 {
            if let Some(key) = node.elems.first() {
                self.record("key", key.span());
            }
        }
        visit::visit_expr_tuple(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        if ["insert", "header"].contains(&name.as_str()) {
            if let Some(key) = node.args.first() {
                self.record("key", key.span());
            }
        }
        if name == "query" || name == "get_json_query" {
            let index = usize::from(name == "get_json_query");
            if let Some(query) = node.args.iter().nth(index) {
                self.record("key-source", query.span());
            }
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let Expr::Path(path) = node.func.as_ref() {
            if path.path.segments.iter().any(|s| s.ident == "BzrError") {
                if !node.args.iter().all(safe_value) {
                    self.record("diagnostic", node.span());
                }
                return;
            }
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        if node.path.segments.iter().any(|s| s.ident == "BzrError") {
            self.record("diagnostic", node.span());
        }
        visit::visit_expr_struct(self, node);
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        if node.ident == "CreateUserParams" {
            self.scope.push(node.ident.to_string());
            for attr in &node.attrs {
                if !attr.path().is_ident("doc") {
                    self.record("serde", attr.span());
                }
            }
            for field in &node.fields {
                self.record("serde", field.span());
            }
            self.scope.pop();
        }
        visit::visit_item_struct(self, node);
    }

    fn visit_variant(&mut self, node: &'ast syn::Variant) {
        if node.ident == "HttpStatus" {
            self.scope.push("HttpStatus".into());
            for attr in &node.attrs {
                if attr.path().is_ident("error") {
                    self.record("boundary", attr.span());
                }
            }
            self.scope.pop();
        }
        visit::visit_variant(self, node);
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        let name = mac
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        if name == "vec" {
            // syn's visitor cannot descend into macro token trees. Reparse vec's expression list
            // while retaining the original tokens' source spans (and hence producer locations).
            let parser = syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated;
            if let Ok(values) = parser.parse2(mac.tokens.clone()) {
                for value in &values {
                    self.visit_expr(value);
                }
            } else {
                self.record("macro", mac.span());
            }
        } else if name == "json" {
            self.record("key-source", mac.span());
        } else if name == "credential_fields" {
            self.record("declaration", mac.span());
        } else if [
            "debug", "trace", "warn", "info", "error", "event", "write", "writeln",
        ]
        .contains(&name.as_str())
        {
            if !safe_macro(mac) {
                self.record("diagnostic", mac.span());
            }
        } else if name == "macro_rules" && normalized(mac.span()).contains("credential_fields") {
            self.record("declaration", mac.span());
        }
        visit::visit_macro(self, mac);
    }
}

fn collect(file: &str, source: &str) -> Result<Vec<Fact>, String> {
    let source = source.replace("\r\n", "\n");
    let ast = syn::parse_file(&source).map_err(|error| {
        format!(
            "{file}:{}: cannot parse Rust: {error}; repair source before checking policy",
            error.span().start().line
        )
    })?;
    let mut collector = Collector::default();
    collector.visit_file(&ast);
    Ok(collector.facts)
}

fn counts(file: &str, facts: &[Fact]) -> BTreeMap<String, usize> {
    let mut result = BTreeMap::new();
    for fact in facts {
        *result.entry(fact.key(file)).or_default() += 1;
    }
    result
}

fn discover(dir: &Path, result: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            discover(&path, result)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if !name.ends_with("_tests.rs") && name != "test_helpers.rs" {
                result.push(path);
            }
        }
    }
    Ok(())
}

fn sources(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = vec![
        root.join("src/bugzilla_auth.rs"),
        root.join("src/http.rs"),
        root.join("src/server_url.rs"),
    ];
    for dir in ["src/client", "src/xmlrpc"] {
        discover(&root.join(dir), &mut files)
            .map_err(|error| format!("{dir}: {error}; restore covered directory"))?;
    }
    files.push(root.join("src/types/user.rs"));
    files.push(root.join("src/error.rs"));
    files.sort();
    Ok(files)
}

fn policy_path(path: &Path) -> String {
    let mut components = Vec::new();
    for component in path.components() {
        components.push(component.as_os_str().to_string_lossy());
    }
    components.join("/")
}

fn collect_sources(
    root: &Path,
    actual: &mut BTreeMap<String, usize>,
    locations: &mut BTreeMap<String, Vec<usize>>,
) -> Result<(), String> {
    for path in sources(root)? {
        let file = policy_path(path.strip_prefix(root).map_err(|error| error.to_string())?);
        let source = std::fs::read_to_string(&path)
            .map_err(|error| format!("{file}: {error}; restore covered source"))?;
        let mut facts = collect(&file, &source)?;
        // These are focused direct dependencies, not broader source-tree diagnostic ownership.
        if file == "src/error.rs" {
            facts.retain(|fact| fact.kind == "boundary");
        }
        if file == "src/types/user.rs" {
            facts.retain(|fact| fact.kind == "serde");
        }
        for fact in &facts {
            locations
                .entry(fact.key(&file))
                .or_default()
                .push(fact.line);
        }
        actual.extend(counts(&file, &facts));
    }
    Ok(())
}

fn parse_row(line: &str, index: usize, label: &str) -> Result<(String, usize), String> {
    let parts: Vec<_> = line.split('\t').collect();
    if parts.len() != 6 || parts[5].is_empty() || parts[5] == "REVIEW REQUIRED" {
        return Err(format!(
            "{label}:{index}: invalid classification; \
            supply count, site, tokens and review rationale"
        ));
    }
    let count: usize = parts[0]
        .parse()
        .map_err(|_| format!("{label}:{index}: invalid inventory count; use a positive integer"))?;
    if count == 0 {
        return Err(format!(
            "{label}:{index}: empty classification; use a positive count"
        ));
    }
    Ok((parts[1..5].join("\t"), count))
}

struct Approved {
    count: usize,
    row: usize,
}

fn parse_policy(policy: &str) -> Result<BTreeMap<String, Approved>, String> {
    parse_policy_for(policy, "tools/http-diagnostics/policy.tsv")
}

fn parse_policy_for(policy: &str, label: &str) -> Result<BTreeMap<String, Approved>, String> {
    let mut approved = BTreeMap::new();
    for (index, line) in policy.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, count) = parse_row(line, index + 1, label)?;
        if approved
            .insert(
                key,
                Approved {
                    count,
                    row: index + 1,
                },
            )
            .is_some()
        {
            return Err(format!(
                "{label}:{}: duplicate classification; \
                consolidate reviewed occurrences",
                index + 1
            ));
        }
    }
    Ok(approved)
}

fn check_classifications(
    actual: &BTreeMap<String, usize>,
    locations: &BTreeMap<String, Vec<usize>>,
    approved: &BTreeMap<String, Approved>,
) -> Result<(), String> {
    check_classifications_for(
        actual,
        locations,
        approved,
        "tools/http-diagnostics/policy.tsv",
        "use shared credential constants/safe formatters, or review a site-specific \
         classification in tools/http-diagnostics/policy.tsv",
    )
}

fn check_classifications_for(
    actual: &BTreeMap<String, usize>,
    locations: &BTreeMap<String, Vec<usize>>,
    approved: &BTreeMap<String, Approved>,
    label: &str,
    remedy: &str,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for (key, count) in actual {
        if approved.get(key).is_none_or(|entry| entry.count != *count) {
            let parts: Vec<_> = key.split('\t').collect();
            let observed = locations[key]
                .iter()
                .map(|line| format!("{}:{line}", parts[1]))
                .collect::<Vec<_>>()
                .join(", ");
            let approved_count = approved.get(key).map_or(0, |entry| entry.count);
            errors.push(format!(
                "{}:{}: unclassified {} at {}; observed {count}, approved {approved_count}; \
                matching locations: {observed}; {remedy}",
                parts[1], locations[key][0], parts[0], parts[2]
            ));
        }
    }
    for (key, entry) in approved {
        if !actual.contains_key(key) {
            let parts: Vec<_> = key.split('\t').collect();
            errors.push(format!(
                "{label}:{}: stale {} classification for {}:{}; \
                review changed source and replace obsolete policy entry",
                entry.row, parts[0], parts[1], parts[2]
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn run(root: &Path, inventory: bool) -> Result<(), String> {
    let mut actual = BTreeMap::new();
    let mut locations = BTreeMap::new();
    collect_sources(root, &mut actual, &mut locations)?;
    if inventory {
        for (key, count) in actual {
            println!("{count}\t{key}\tREVIEW REQUIRED");
        }
        return Ok(());
    }
    let policy_path = root.join("tools/http-diagnostics/policy.tsv");
    let policy = std::fs::read_to_string(&policy_path).map_err(|error| {
        format!(
            "{}: {error}; restore reviewed inventory",
            policy_path.display()
        )
    })?;
    check_classifications(&actual, &locations, &parse_policy(&policy)?)
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let server_urls = args.first().is_some_and(|arg| arg == "--server-urls");
    let remaining = &args[usize::from(server_urls)..];
    let inventory = remaining.first().is_some_and(|arg| arg == "--inventory");
    if remaining.len() > usize::from(inventory) {
        eprintln!("usage: http-diagnostics [--server-urls] [--inventory]");
        return std::process::ExitCode::FAILURE;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let result = if server_urls {
        server_urls::run(&root, inventory)
    } else {
        run(&root, inventory)
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

#[cfg(test)]
fn rejected(before: &str, after: &str) -> bool {
    let before = collect("fixture.rs", before).unwrap_or_else(|error| panic!("{error}"));
    let after = collect("fixture.rs", after).unwrap_or_else(|error| panic!("{error}"));
    counts("fixture.rs", &before) != counts("fixture.rs", &after)
}
