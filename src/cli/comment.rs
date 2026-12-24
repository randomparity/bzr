use clap::Subcommand;

#[derive(Subcommand)]
#[expect(
    clippy::doc_markdown,
    reason = "jq expressions in CLI help must stay literal, not backticked"
)]
pub(crate) enum CommentAction {
    /// List all comments on one or more bugs.
    ///
    /// Prints each comment's number, author, creation time, tags,
    /// and body in chronological order. Comment 0 is the bug's
    /// initial description. Use `--since` (ISO 8601 date or
    /// datetime) to limit output to comments newer than the given
    /// point.
    ///
    /// Multi-ID: the bugs are fetched in argument order. Table
    /// output separates them with a `Bug #N` header. JSON output
    /// stays one flat array -- each record carries its own
    /// `bug_id`, so consumers group with
    /// `jq '.data | group_by(.bug_id)'`. On a multi-ID call
    /// `bug_id` is kept even when `--fields` or `--exclude-fields`
    /// would drop it, since it is what makes a record
    /// attributable; a note goes to stderr when that happens.
    /// Single-ID output is unchanged.
    ///
    /// `--permissive` (multi-ID only) reports inaccessible or
    /// missing bugs as one line each on stderr and continues,
    /// exiting 0. Without it the first per-bug failure aborts the
    /// whole call. Session-wide failures (transport, auth,
    /// security) always bail. Because failures go only to stderr,
    /// a `--json` consumer cannot tell a bug that failed from a
    /// bug with no comments.
    ///
    /// Examples:
    ///
    ///   bzr comment list 12345
    ///   bzr comment list 12345 12346 12347
    ///   bzr comment list 12345 12346 --permissive
    ///   bzr comment list 12345 --since 2026-01-01
    ///   bzr comment list 12345 --json | jq '.data | length'
    ///   bzr comment list 12345 12346 --json | jq '.data | group_by(.bug_id)'
    ///
    /// See bzr-bug-history(1) for the full bug change log including
    /// non-comment events and bzr-comment-add(1) to post a comment.
    #[command(verbatim_doc_comment)]
    List {
        /// Bug ID(s)
        #[arg(required = true, num_args = 1..)]
        bug_ids: Vec<u64>,
        /// Continue past per-bug failures (multi-ID only).
        ///
        /// Missing or inaccessible bugs are reported one per line
        /// on stderr and the command exits 0. Without this flag the
        /// first per-bug failure aborts. Rejected with exit code 7
        /// when only one bug ID is given.
        #[arg(long)]
        permissive: bool,
        /// Only show comments created after this date (ISO 8601)
        #[arg(long)]
        since: Option<String>,
        #[command(flatten)]
        projection: crate::cli::ProjectionArgs,
    },

    /// Add a comment to a bug.
    ///
    /// The comment body is resolved in this order of precedence:
    /// `--body "..."`, `--body-file PATH`, piped stdin, then
    /// `$EDITOR` (when stdin is a terminal and no flag is set).
    /// `$EDITOR` may carry arguments; quote a program path that
    /// contains spaces. A value of `-` for `--body` or
    /// `--body-file` reads the body from stdin
    /// (`echo text | bzr comment add 1 --body -`).
    /// `--body` and `--body-file` are mutually exclusive. Empty
    /// bodies are rejected with exit code 7 (input validation).
    ///
    /// Comments are immutable once posted -- subsequent edits or
    /// retractions are not possible via the REST API. To flag a
    /// comment for review, use `bzr comment tag`.
    ///
    /// `--dry-run` reads the body from the same sources, including
    /// stdin and `$EDITOR`, and previews the comment without
    /// connecting to the server. It does not keep the text, or check
    /// that the bug exists or that you may comment on it.
    ///
    /// Examples:
    ///
    ///   bzr comment add 12345 --body "Reproduced on RHEL 9.4"
    ///   echo "see also #6789" | bzr comment add 12345 --body -
    ///   bzr comment add 12345 --body-file notes.txt
    ///   bzr comment add 12345     # opens $EDITOR
    ///   bzr --dry-run comment add 12345 --body-file notes.txt
    ///
    /// See bzr-comment-list(1) for the existing thread and
    /// bzr-comment-tag(1) for tagging comments after they're posted.
    #[command(verbatim_doc_comment)]
    Add {
        /// Bug ID
        bug_id: u64,
        /// Comment text.
        ///
        /// A value of `-` reads the body from stdin. Mutually
        /// exclusive with `--body-file`. When both are omitted, bzr
        /// reads from stdin if it's piped, otherwise it opens
        /// `$EDITOR` (or `vi` if `$EDITOR` is unset); quote an
        /// `$EDITOR` program path that contains spaces. Empty bodies
        /// are rejected with exit code 7.
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        /// Read the comment body from a UTF-8 file.
        ///
        /// A path of `-` reads from stdin. Mutually exclusive with
        /// `--body`; missing or non-UTF-8 paths exit 7.
        #[arg(long, value_name = "PATH", conflicts_with = "body")]
        body_file: Option<std::path::PathBuf>,
        /// Mark the comment as private (visible only to users with
        /// elevated permissions on the server).
        #[arg(long = "private")]
        private: bool,
    },

    /// Add or remove tags on a comment.
    ///
    /// Tags are server-side labels attached to a specific comment
    /// (not to the bug as a whole). They are most often used to
    /// flag spam, useful explanations, or comments that need
    /// follow-up. `--add` and `--remove` are repeatable; both can
    /// be combined in one invocation.
    ///
    /// Tag visibility and edit permissions depend on server
    /// configuration -- some installations restrict tag editing to
    /// users in a specific group. `--dry-run` previews the requested
    /// changes without connecting, so it checks neither.
    ///
    /// Examples:
    ///
    ///   bzr comment tag 200 --add spam
    ///   bzr comment tag 200 --add useful --remove spam
    ///   bzr comment tag 200 --add tag1 --add tag2
    ///   bzr --dry-run comment tag 200 --remove spam
    ///
    /// See bzr-comment-search-tags(1) to find comments by tag.
    #[command(verbatim_doc_comment)]
    Tag {
        /// Comment ID
        comment_id: u64,
        /// Tags to add
        #[arg(long)]
        add: Vec<String>,
        /// Tags to remove
        #[arg(long)]
        remove: Vec<String>,
    },

    /// Search comments by tag.
    ///
    /// Returns a list of comments whose tag set matches the query.
    /// The exact match semantics depend on the Bugzilla server --
    /// most installations do substring matching on the tag name.
    ///
    /// Examples:
    ///
    ///   bzr comment search-tags spam
    ///   bzr comment search-tags useful --json
    ///
    /// See bzr-comment-tag(1) to add or remove tags.
    #[command(verbatim_doc_comment)]
    SearchTags {
        /// Tag query
        query: String,
    },
}

#[cfg(test)]
#[path = "comment_tests.rs"]
mod tests;
