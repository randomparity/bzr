use crate::output::escape_terminal_controls;

/// Describe requested tag changes for a preview's table line, such as
/// `add triage, blocked; remove stale`.
pub(crate) fn describe_tag_changes(add: &[String], remove: &[String]) -> String {
    [("add", add), ("remove", remove)]
        .into_iter()
        .filter(|(_, tags)| !tags.is_empty())
        .map(|(verb, tags)| {
            let tags: Vec<_> = tags
                .iter()
                .map(|tag| escape_terminal_controls(tag))
                .collect();
            format!("{verb} {}", tags.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}
