pub(crate) mod attachment;
pub(crate) mod bug;
pub(crate) mod capabilities;
pub(crate) mod classification;
pub(crate) mod comment;
pub(crate) mod component;
pub(crate) mod deserialization;
pub(crate) mod field;
pub(crate) mod flag;
pub(crate) mod group;
pub(crate) mod output;
pub(crate) mod product;
pub(crate) mod query;
pub(crate) mod server_info;
pub(crate) mod sort_key;
pub(crate) mod template;
pub(crate) mod transport;
pub(crate) mod user;

pub use attachment::{Attachment, UpdateAttachmentParams, UploadAttachmentParams};
pub use bug::{
    partition_filters, Bug, BugAdjacencyBug, BugAdjacencyError, BugAdjacencyRequest,
    BugAdjacencyResult, ColumnSpec, CommentUpdate, CreateBugParams, FieldChange, FieldMapping,
    FilterField, HistoryEntry, HistoryRecord, IdListUpdate, NegationOp, Overrides, SearchParams,
    StringListUpdate, UpdateBugParams, FIELD_MAPPINGS,
};
pub use capabilities::{
    CustomFieldSummary, FlagTypeSummary, ServerCapabilities, StatusTransitionSummary,
};
pub use classification::{Classification, ClassificationProduct};
pub use comment::{AddCommentParams, Comment, UpdateCommentTagsParams};
pub use component::{Component, CreateComponentParams};
pub use field::{FieldName, FieldNameSource, FieldValue, StatusTransition};
pub use flag::{Flag, FlagStatus, FlagUpdate};
pub use group::{CreateGroupParams, GroupInfo, GroupMember, UpdateGroupParams};
pub use output::{OutputFormat, ProgressFormat, SortDirection};
pub use product::{
    CreateProductParams, Milestone, Product, ProductListType, UpdateProductParams, Version,
};
pub use query::{QueryKind, SavedQuery};
pub use server_info::{ExtensionInfo, ServerExtensions, ServerInfoResponse, ServerVersion};
pub use template::BugTemplate;
pub use transport::{ApiMode, AuthMethod, AuthMode};
pub use user::{
    BugzillaUser, CreateUserParams, UpdateUserParams, UserGroup, WhoamiOutput, WhoamiResponse,
};

pub(crate) use field::{history_field_key, resolve_field_alias, FIELD_ALIASES};

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
