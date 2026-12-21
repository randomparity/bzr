use std::io::IsTerminal;

use crate::cli::CreateArgs;
use crate::commands::runtime::interaction::editor;
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::result_types::{write_result, ActionResult, DryRunResult, ResourceKind};
use crate::output::writers::Writers;
use crate::types::bug::CreateBugParams;
use crate::types::output::OutputFormat;
use crate::types::template::BugTemplate;

const SENTINEL: &str = "# ------------------------ >8 ------------------------";

/// CLI-over-template field merge, computed once and shared between
/// the editor preview and the final `CreateBugParams` build.
struct MergedFields {
    product: String,
    component: String,
    version: Option<String>,
    priority: Option<String>,
    severity: Option<String>,
    assigned_to: Option<String>,
    op_sys: Option<String>,
    platform: Option<String>,
    url: Option<String>,
    whiteboard: Option<String>,
    target_milestone: Option<String>,
    deadline: Option<String>,
    cc: Vec<String>,
    keywords: Vec<String>,
    groups: Vec<String>,
    flags: Vec<String>,
    template_description: Option<String>,
}

impl MergedFields {
    fn preview_params(&self) -> CreateBugParams {
        CreateBugParams {
            product: self.product.clone(),
            component: self.component.clone(),
            version: self
                .version
                .clone()
                .unwrap_or_else(|| "unspecified".to_string()),
            priority: self.priority.clone(),
            severity: self.severity.clone(),
            assigned_to: self.assigned_to.clone(),
            op_sys: self.op_sys.clone(),
            platform: self.platform.clone(),
            ..Default::default()
        }
    }
}

/// Parse the post-editor buffer into `(summary, description)`.
fn parse_editor_buffer(raw: &str) -> Result<(String, String)> {
    let mut iter = raw
        .lines()
        .take_while(|l| l.trim_end() != SENTINEL)
        .skip_while(|l| l.trim().is_empty());

    let summary = iter
        .next()
        .map(|l| l.trim().to_string())
        .ok_or_else(|| crate::error::BzrError::input("empty buffer, aborting".into()))?;

    let body: Vec<&str> = iter.collect();
    let start = body.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
    let end = body
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .map_or(0, |i| i + 1);
    let description = body
        .get(start..end)
        .map(|s| s.join("\n"))
        .unwrap_or_default();

    Ok((summary, description))
}

fn build_editor_template(
    summary_pre_fill: Option<&str>,
    template_description: Option<&str>,
    params: &CreateBugParams,
) -> String {
    let mut buf = String::new();
    buf.push_str(summary_pre_fill.unwrap_or(""));
    buf.push('\n');
    buf.push('\n');
    if let Some(body) = template_description {
        buf.push_str(body);
        if !body.ends_with('\n') {
            buf.push('\n');
        }
        buf.push('\n');
    }
    buf.push_str(SENTINEL);
    buf.push('\n');
    buf.push_str("# Do not modify or remove the line above.\n");
    buf.push_str("# Everything below it will be ignored.\n");
    buf.push_str("#\n");
    let row = |label: &str, val: &str| format!("# {label:<12}{val}\n");
    let unset = "<unset>";
    buf.push_str(&row("Product:", &params.product));
    buf.push_str(&row("Component:", &params.component));
    buf.push_str(&row("Version:", &params.version));
    buf.push_str(&row(
        "Priority:",
        params.priority.as_deref().unwrap_or(unset),
    ));
    buf.push_str(&row(
        "Severity:",
        params.severity.as_deref().unwrap_or(unset),
    ));
    buf.push_str(&row(
        "Assignee:",
        params.assigned_to.as_deref().unwrap_or(unset),
    ));
    buf.push_str(&row("OpSys:", params.op_sys.as_deref().unwrap_or(unset)));
    buf.push_str(&row(
        "Platform:",
        params.platform.as_deref().unwrap_or(unset),
    ));
    buf
}

/// Resolve the bug description from `--description` / `--description-file`,
/// falling back to piped input read from `reader` when stdin is not a
/// terminal. `Ok(None)` means no source supplied at an interactive terminal,
/// which is what activates the `$EDITOR` flow. With `no_input`, a missing
/// explicit source fails before either fallback.
///
/// The terminal check and the reader are parameters rather than ambient
/// process state so the flag-omitted stdin fallback can be driven from a unit
/// test without reading the test harness's own stdin. A harness that supplies
/// an open pipe never reaches EOF, so an ambient read blocks forever with no
/// timeout and no diagnostic (#817). [`resolve_description`] supplies the real
/// process values, mirroring the `should_prompt` / `read_yes_no` split in
/// `crate::commands::runtime::interaction::confirm`.
///
/// The seam covers that fallback only. `--description -` and
/// `--description-file -` resolve to `BodySource::Stdin` and deliberately read
/// process stdin inside `materialize_body_source`, ignoring `reader`, so those
/// two arms must not be driven from a unit test whose harness stdin may be an
/// open pipe.
fn resolve_description_from(
    description: Option<&str>,
    description_file: Option<&std::path::Path>,
    stdin_is_tty: bool,
    no_input: bool,
    reader: &mut impl std::io::Read,
) -> Result<Option<String>> {
    let explicit = crate::commands::runtime::shared::materialize_body_source(
        crate::commands::runtime::shared::classify_body_source(
            description,
            description_file,
            "--description",
            "--description-file",
        )?,
        "--description-file",
    )?;
    if explicit.is_some() {
        return Ok(explicit);
    }
    if no_input {
        return Err(crate::error::BzrError::input(
            "no description supplied; provide --description or --description-file with --no-input"
                .into(),
        ));
    }
    if !stdin_is_tty {
        let buf = crate::commands::runtime::shared::read_to_string_from(
            reader,
            "read bug description from stdin",
        )?;
        if buf.trim().is_empty() {
            return Err(crate::error::BzrError::input(
                "no description supplied (piped stdin is empty)".into(),
            ));
        }
        return Ok(Some(buf));
    }
    Ok(None)
}

/// Wire the real process stdin into [`resolve_description_from`]. `Stdin`
/// itself is passed rather than a `StdinLock`, so the lock is taken inside
/// the read and only on the branch that reads -- the same single
/// `lock().read_to_string(..)` call the shared `read_stdin_to_string` helper
/// makes.
fn resolve_description(
    description: Option<&str>,
    description_file: Option<&std::path::Path>,
    no_input: bool,
) -> Result<Option<String>> {
    resolve_description_from(
        description,
        description_file,
        std::io::stdin().is_terminal(),
        no_input,
        &mut std::io::stdin(),
    )
}

/// Validate `--comment-tag` values against the resolved description.
/// Bugzilla only applies `comment_tags` to the comment created from
/// `description` on `Bug.create`, so tags without one are a usage error,
/// mirroring `bug update`'s "--comment-tag requires --comment or
/// --comment-file" convention. `no_description_message` lets each create
/// path (flag-form vs. `--from-json`) name its own description sources.
pub(super) fn resolve_comment_tags(
    tags: &[String],
    has_description: bool,
    no_description_message: &str,
) -> Result<Vec<String>> {
    if !tags.is_empty() && !has_description {
        return Err(crate::error::BzrError::input(no_description_message.into()));
    }
    let mut out = Vec::with_capacity(tags.len());
    for raw in tags {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(crate::error::BzrError::input_field(
                "--comment-tag: list value cannot be empty or whitespace-only".into(),
                "--comment-tag",
                None,
            ));
        }
        out.push(trimmed.to_string());
    }
    Ok(out)
}

fn load_template(
    name: Option<&str>,
    config_path_override: Option<&std::path::Path>,
) -> Result<Option<BugTemplate>> {
    let Some(name) = name else { return Ok(None) };
    let config = crate::config::Config::load_at(config_path_override)?;
    let t = config
        .templates
        .get(name)
        .ok_or_else(|| crate::error::BzrError::config(format!("template '{name}' not found")))?;
    Ok(Some(t.clone()))
}

fn run_editor_flow(
    summary_pre_fill: Option<&str>,
    merged: &MergedFields,
    quiet: bool,
) -> Result<(String, String)> {
    let preview = merged.preview_params();
    let template_buf = build_editor_template(
        summary_pre_fill,
        merged.template_description.as_deref(),
        &preview,
    );
    let raw = editor::launch(&template_buf, "bug-create", quiet)?;
    parse_editor_buffer(&raw)
}

fn merge_fields(args: &CreateArgs, tmpl: Option<&BugTemplate>) -> Result<MergedFields> {
    let CreateArgs {
        product,
        component,
        version,
        priority,
        severity,
        assignee,
        op_sys,
        platform,
        create_fields,
        ..
    } = args;
    let resolved_product = product
        .clone()
        .or_else(|| tmpl.and_then(|t| t.product.clone()))
        .ok_or_else(|| {
            crate::error::BzrError::input_field(
                "--product is required (provide it directly or via a template)".into(),
                "product",
                None,
            )
        })?;
    let resolved_component = component
        .clone()
        .or_else(|| tmpl.and_then(|t| t.component.clone()))
        .ok_or_else(|| {
            crate::error::BzrError::input_field(
                "--component is required (provide it directly or via a template)".into(),
                "component",
                None,
            )
        })?;
    Ok(MergedFields {
        product: resolved_product,
        component: resolved_component,
        version: version
            .clone()
            .or_else(|| tmpl.and_then(|t| t.version.clone())),
        priority: priority
            .clone()
            .or_else(|| tmpl.and_then(|t| t.priority.clone())),
        severity: severity
            .clone()
            .or_else(|| tmpl.and_then(|t| t.severity.clone())),
        assigned_to: assignee
            .clone()
            .or_else(|| tmpl.and_then(|t| t.assignee.clone())),
        op_sys: op_sys
            .clone()
            .or_else(|| tmpl.and_then(|t| t.op_sys.clone())),
        platform: platform
            .clone()
            .or_else(|| tmpl.and_then(|t| t.rep_platform.clone())),
        url: create_fields
            .url
            .clone()
            .or_else(|| tmpl.and_then(|t| t.url.clone())),
        whiteboard: create_fields
            .whiteboard
            .clone()
            .or_else(|| tmpl.and_then(|t| t.whiteboard.clone())),
        target_milestone: create_fields
            .target_milestone
            .clone()
            .or_else(|| tmpl.and_then(|t| t.target_milestone.clone())),
        deadline: create_fields
            .deadline
            .clone()
            .or_else(|| tmpl.and_then(|t| t.deadline.clone())),
        cc: merge_template_vec(&create_fields.cc, tmpl, |t| &t.cc),
        keywords: merge_template_vec(&create_fields.keywords, tmpl, |t| &t.keywords),
        groups: merge_template_vec(&create_fields.groups, tmpl, |t| &t.groups),
        flags: merge_template_vec(&create_fields.flag, tmpl, |t| &t.flags),
        template_description: tmpl.and_then(|t| t.description.clone()),
    })
}

fn merge_template_vec(
    cli_values: &[String],
    tmpl: Option<&BugTemplate>,
    template_values: impl FnOnce(&BugTemplate) -> &[String],
) -> Vec<String> {
    if cli_values.is_empty() {
        tmpl.map(template_values).unwrap_or_default().to_vec()
    } else {
        cli_values.to_vec()
    }
}

/// Create one bug and report it (or preview under `--dry-run`). Shared by the
/// flag/editor path and the `--from-json` single-object path.
pub(super) async fn create_and_report(
    params: &CreateBugParams,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    if ctx.dry_run() {
        write_create_dry_run(params, format, w);
        return Ok(());
    }
    let client = crate::commands::runtime::shared::connect_and_validate_bug_fields(
        ctx,
        &crate::commands::runtime::input::extra_fields::key_union(std::iter::once(
            &params.extra_fields,
        )),
    )
    .await?;
    let id = client.create_bug(params).await?;
    write_result(
        &ActionResult::created(id, ResourceKind::Bug),
        &format!("Created bug #{id}"),
        format,
        w.out,
    );
    Ok(())
}

fn validate_stdin_sources(args: &CreateArgs, stdin_is_tty: bool, no_input: bool) -> Result<()> {
    let file_dash = |path: Option<&std::path::Path>| path == Some(std::path::Path::new("-"));
    let implicit = args.from_json.is_none()
        && args.description.is_none()
        && args.description_file.is_none()
        && !stdin_is_tty
        && !no_input;
    let sources = [
        ("--from-json -", args.from_json.as_deref() == Some("-")),
        ("--description -", args.description.as_deref() == Some("-")),
        (
            "--description-file -",
            file_dash(args.description_file.as_deref()),
        ),
        (
            "--with-comment-file -",
            file_dash(args.with_comment_file.as_deref()),
        ),
        (
            "--field-json -",
            args.create_fields.field_json.as_deref() == Some("-"),
        ),
        ("implicit piped description", implicit),
    ];
    let mut selected = sources.into_iter().filter(|(_, reads)| *reads);
    if let (Some((first, _)), Some((second, _))) = (selected.next(), selected.next()) {
        return Err(crate::error::BzrError::input(format!(
            "{first} cannot be combined with {second}: stdin can only be read once. \
             Supply --description or --description-file separately and pass one source a file path."
        )));
    }
    Ok(())
}

pub(super) async fn handle(
    args: &CreateArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let CreateArgs {
        from_json,
        template: template_name,
        summary,
        description,
        description_file,
        blocks,
        depends_on,
        create_fields,
        comment_tag,
        ..
    } = args;

    validate_stdin_sources(args, std::io::stdin().is_terminal(), ctx.no_input())?;

    if let Some(arg) = from_json {
        return super::create_json::handle(args, arg, ctx, w).await;
    }

    let resolved_description = resolve_description(
        description.as_deref(),
        description_file.as_deref(),
        ctx.no_input(),
    )?;
    let editor_flow_active = resolved_description.is_none();

    let tmpl = load_template(template_name.as_deref(), ctx.config_path_override())?;
    let merged = merge_fields(args, tmpl.as_ref())?;
    let flags = crate::commands::runtime::input::flags::parse_flags(&merged.flags)?;
    let deadline =
        crate::validation::parse_optional_date_only(merged.deadline.as_deref(), "--deadline")?;

    let (resolved_summary, final_description): (Option<String>, Option<String>) =
        if editor_flow_active {
            let (parsed_summary, parsed_description) =
                run_editor_flow(summary.as_deref(), &merged, w.stdout_suppressed())?;
            (Some(parsed_summary), Some(parsed_description))
        } else {
            (summary.clone(), resolved_description)
        };
    let comment_tags = resolve_comment_tags(
        comment_tag,
        final_description.is_some(),
        "--comment-tag requires a bug description (via --description, --description-file, \
         piped stdin, or $EDITOR)",
    )?;

    let mut params = CreateBugParams {
        product: merged.product,
        component: merged.component,
        summary: resolved_summary.ok_or_else(|| {
            crate::error::BzrError::input_field(
                "--summary is required (or run interactively without --description, \
                 --description-file, or piped stdin to compose in $EDITOR)"
                    .into(),
                "summary",
                None,
            )
        })?,
        version: merged.version.unwrap_or_else(|| "unspecified".to_string()),
        description: final_description,
        priority: merged.priority,
        severity: merged.severity,
        assigned_to: merged.assigned_to,
        op_sys: merged.op_sys,
        platform: merged.platform,
        alias: create_fields.alias.clone(),
        url: merged.url,
        whiteboard: merged.whiteboard,
        target_milestone: merged.target_milestone,
        deadline,
        blocks: blocks.clone(),
        depends_on: depends_on.clone(),
        cc: merged.cc,
        keywords: merged.keywords,
        groups: merged.groups,
        groups_present: false,
        flags,
        extra_fields: crate::types::bug::ExtraBugFields::new(),
    };
    params.extra_fields = crate::commands::runtime::input::extra_fields::check_against(
        &params,
        crate::commands::runtime::input::extra_fields::parse(
            &create_fields.field,
            create_fields.field_json.as_deref(),
        )?,
    )?;
    // Building the plan reads attachment files and validates the comment body
    // *before* the bug is created, so a bad input never files an unfinishable
    // bug. An empty plan keeps the byte-identical plain single-create path.
    let plan = build_compound_plan(args, comment_tags)?;
    plan.validate_extra_fields(&params.extra_fields)?;
    if plan.is_empty() {
        create_and_report(&params, ctx, w).await
    } else {
        super::compound::create_with_sub_steps(&params, plan, ctx, w).await
    }
}

/// Build the comment + attachment + comment-tag plan from the flag-form
/// compound flags. `comment_tags` is resolved by the caller (it depends on
/// the resolved description, computed earlier in `handle`).
fn build_compound_plan(
    args: &CreateArgs,
    comment_tags: Vec<String>,
) -> Result<super::compound::CompoundPlan> {
    Ok(super::compound::CompoundPlan {
        comment: resolve_compound_comment(args)?,
        attachments: build_attachment_plan(args)?,
        comment_tags,
    })
}

/// Materialize the `--with-comment` / `--with-comment-file` body (clap enforces
/// they are mutually exclusive). Rejects an empty / whitespace-only body so a
/// typo never files a bug that then fails an empty-comment POST.
fn resolve_compound_comment(
    args: &CreateArgs,
) -> Result<Option<crate::types::comment::AddCommentParams>> {
    use crate::commands::runtime::shared::{
        classify_body_source, materialize_comment_body, BodySource, CommentBodyRequirement,
    };
    let source = match (&args.with_comment, &args.with_comment_file) {
        (Some(text), None) => BodySource::Literal(text.clone()),
        (inline, file) => classify_body_source(
            inline.as_deref(),
            file.as_deref(),
            "--with-comment",
            "--with-comment-file",
        )?,
    };
    let text = materialize_comment_body(
        source,
        "--with-comment-file",
        CommentBodyRequirement::Optional,
    )?;
    if args.with_comment_private && text.is_none() {
        return Err(crate::error::BzrError::input_field(
            "--with-comment-private requires --with-comment or --with-comment-file".into(),
            "--with-comment-private",
            None,
        ));
    }
    Ok(text.map(|text| crate::types::comment::AddCommentParams {
        text,
        is_private: args.with_comment_private,
    }))
}

/// Pair `--with-attachment` paths with `--attachment-description` summaries by
/// position, reading each file. More descriptions than attachments (which
/// includes any description with zero attachments) is a validation error.
fn build_attachment_plan(
    args: &CreateArgs,
) -> Result<Vec<crate::types::attachment::UploadAttachmentParams>> {
    let files = &args.with_attachment;
    let descriptions = &args.attachment_description;
    if descriptions.len() > files.len() {
        return Err(crate::error::BzrError::input(format!(
            "--attachment-description given {} time(s) but there are {} --with-attachment file(s); \
             descriptions pair with attachments by position",
            descriptions.len(),
            files.len(),
        )));
    }
    let mut attachments = Vec::with_capacity(files.len());
    for (index, file) in files.iter().enumerate() {
        let (params, _size) =
            crate::commands::runtime::input::attachment_input::prepare_attachment_params(
                crate::commands::runtime::input::attachment_input::AttachmentInput {
                    file,
                    summary: descriptions.get(index).map(String::as_str),
                    content_type: None,
                    is_patch: false,
                    is_private: false,
                    comment: None,
                    flags: vec![],
                },
            )?;
        attachments.push(params);
    }
    Ok(attachments)
}

/// Emit the would-be create payload without writing, marked `"action":"dry-run"`.
/// No bug exists yet, so `ids` is empty; `changes` carries the resolved
/// `CreateBugParams`.
fn write_create_dry_run(params: &CreateBugParams, format: OutputFormat, w: &mut Writers<'_>) {
    write_result(
        &DryRunResult::new(ResourceKind::Bug, &[], params),
        &format!(
            "Dry run: would create a bug in {}/{} (no bug created)",
            params.product, params.component
        ),
        format,
        w.out,
    );
}

#[cfg(test)]
#[path = "create_tests.rs"]
mod tests;
