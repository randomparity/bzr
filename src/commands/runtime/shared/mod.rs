//! Shared command runtime helpers grouped by architectural role.

mod body_source;
mod capability;
mod connection;
mod field_catalogue;
mod merge;
mod multi_bug;
mod tag_changes;

pub(crate) use body_source::{
    body_file_uses_stdin, classify_body_source, materialize_body_source, materialize_comment_body,
    materialize_optional_comment_body, read_file_with_context, read_stdin_to_string,
    read_to_string_from, BodySource, CommentBodyRequirement,
};
pub(crate) use capability::{
    require_server_capability, EXTERNAL_BUGS_EXTENSION, RED_HAT_EXTENSION,
};
pub(crate) use connection::{connect_and_configure, connect_and_configure_with_target};
pub(crate) use field_catalogue::{
    accepted_bug_fields, connect_and_validate_bug_fields, validate_bug_fields,
};
pub(crate) use merge::{merge_set, merge_vec};
pub(crate) use multi_bug::{list_per_bug, retain_bug_id, validate_permissive, PermissiveReads};
pub(crate) use tag_changes::describe_tag_changes;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
