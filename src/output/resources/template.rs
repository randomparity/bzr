use std::collections::HashMap;
use std::io::Write;

use crate::types::output::OutputFormat;
use crate::types::template::BugTemplate;
use crate::validation::fields::FieldProjection;

use crate::output::formatting::{
    escape_terminal_controls, write_entries_projected, write_field, write_formatted_projected,
    write_list_field, write_optional_field,
};

fn template_saved_message(name: &str, verb: &str) -> String {
    format!("{verb} template '{name}'")
}

fn template_summary_line(name: &str, tmpl: &BugTemplate) -> String {
    let mut parts = Vec::new();
    if let Some(p) = &tmpl.product {
        parts.push(format!("product={p}"));
    }
    if let Some(c) = &tmpl.component {
        parts.push(format!("component={c}"));
    }
    if let Some(p) = &tmpl.priority {
        parts.push(format!("priority={p}"));
    }
    if let Some(s) = &tmpl.severity {
        parts.push(format!("severity={s}"));
    }
    if parts.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({})", parts.join(", "))
    }
}

pub fn write_template_saved<W: Write + ?Sized>(
    name: &str,
    verb: &str,
    format: OutputFormat,
    out: &mut W,
) {
    crate::output::result_types::write_saved(
        &crate::output::result_types::SavedResult::new(
            name,
            verb,
            crate::output::result_types::ResourceKind::Template,
        ),
        &template_saved_message(name, verb),
        format,
        out,
    );
}

pub fn write_template_list<W: Write + ?Sized, S: ::std::hash::BuildHasher>(
    templates: &HashMap<String, BugTemplate, S>,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    write_entries_projected(templates, format, projection, out, |templates, out| {
        if templates.is_empty() {
            let _ = writeln!(out, "No templates configured.");
            return;
        }
        let mut names: Vec<&str> = templates.keys().map(String::as_str).collect();
        names.sort_unstable();
        for name in names {
            // The summary line is one line by construction, so escaping the
            // composed string cannot swallow layout. These are local config
            // values, not server ones — one seam, no second standard.
            let _ = writeln!(
                out,
                "{}",
                escape_terminal_controls(&template_summary_line(name, &templates[name]))
            );
        }
    });
}

pub fn write_template_detail<W: Write + ?Sized>(
    name: &str,
    template: &BugTemplate,
    format: OutputFormat,
    projection: &FieldProjection,
    out: &mut W,
) {
    #[derive(serde::Serialize)]
    struct TemplateView<'a> {
        name: &'a str,
        #[serde(flatten)]
        template: &'a BugTemplate,
    }

    let view = TemplateView { name, template };
    write_formatted_projected(&view, format, projection, out, |view, out| {
        write_field(out, "Name", view.name);
        write_optional_field(out, "Product", view.template.product.as_deref());
        write_optional_field(out, "Component", view.template.component.as_deref());
        write_optional_field(out, "Version", view.template.version.as_deref());
        write_optional_field(out, "Priority", view.template.priority.as_deref());
        write_optional_field(out, "Severity", view.template.severity.as_deref());
        write_optional_field(out, "Assignee", view.template.assignee.as_deref());
        write_optional_field(out, "OS", view.template.op_sys.as_deref());
        write_optional_field(out, "Platform", view.template.rep_platform.as_deref());
        write_optional_field(out, "Description", view.template.description.as_deref());
        write_optional_field(out, "URL", view.template.url.as_deref());
        write_optional_field(out, "Whiteboard", view.template.whiteboard.as_deref());
        write_optional_field(
            out,
            "Target Milestone",
            view.template.target_milestone.as_deref(),
        );
        write_optional_field(out, "Deadline", view.template.deadline.as_deref());
        write_list_field(out, "CC", &view.template.cc);
        write_list_field(out, "Keywords", &view.template.keywords);
        write_list_field(out, "Groups", &view.template.groups);
        write_list_field(out, "Flags", &view.template.flags);
    });
}

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
