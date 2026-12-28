use crate::cli::{BugAction, UpdateArgs};
use crate::commands::runtime::invocation::CommandContext;
use crate::error::Result;
use crate::output::writers::Writers;

mod collision;
pub(super) use collision::collect as collect_collision;
mod draft;
mod execute;
mod output;
mod payload;
mod receipt_file;
mod validate;

pub(super) use crate::commands::runtime::interaction::confirm::confirm_batch;
pub(super) use crate::commands::runtime::mutation::ensure_batch_complete;
pub(super) use draft::BugUpdateDraft;
pub(super) use execute::{
    apply_checked, apply_checked_connected, ensure_unchanged_since, update_batch,
    warn_if_minor_update_unsupported, ApplyRequest, UpdateOutput,
};
pub(super) use output::write_batch_result;
use payload::build_update_params;
pub(super) use payload::{build_update_params_from_draft, resolve_comment};
pub(super) use receipt_file::ReceiptFile;
use validate::validate_args;
pub(super) use validate::validate_unique_ids;

pub(super) fn validate_action(action: &BugAction) -> Result<()> {
    let file = match action {
        BugAction::Update(args) => {
            validate_args(args)?;
            &args.receipt_file
        }
        BugAction::Resolve(args) => &args.receipt_file,
        BugAction::Close(args) => &args.receipt_file,
        BugAction::Reopen(args) => &args.receipt_file,
        BugAction::Dup(args) => &args.receipt_file,
        _ => return Ok(()),
    };
    if file.as_deref() == Some(std::path::Path::new("-")) {
        return Err(crate::error::BzrError::input(
            "Choose a new file path for --receipt-file instead of '-'".into(),
        ));
    }
    Ok(())
}

pub(super) async fn handle(
    args: &UpdateArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    if let Some(arg) = args.from_json.as_deref() {
        return super::update_json::handle(args, arg, ctx, w).await;
    }
    let (ids, params) = build_update_params(args)?;
    apply_checked(
        ApplyRequest {
            ids,
            params,
            receipt_file: args.receipt_file.as_deref(),
            expect_unchanged_since: args.expect_unchanged_since.as_deref(),
        },
        ctx,
        w,
    )
    .await
}

#[cfg(test)]
pub(super) mod test_helpers;

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
