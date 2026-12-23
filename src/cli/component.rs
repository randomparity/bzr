use clap::Subcommand;

#[derive(Subcommand)]
#[expect(
    clippy::doc_markdown,
    reason = "doc examples are literal shell commands; wrapping URLs in <> or identifiers in backticks would degrade copy-paste UX"
)]
pub(crate) enum ComponentAction {
    /// List a product's components.
    ///
    /// Reads the product's component set (the same data shown by
    /// `bzr product view <product>`) and prints each component's ID,
    /// name, description, default assignee, and active flag. JSON output
    /// is the full component array.
    ///
    /// Examples:
    ///
    ///   bzr component list --product MyApp
    ///   bzr --json component list --product MyApp | jq -r '.data[].name'
    ///
    /// See bzr-component-view(1) for a single component's detail.
    #[command(verbatim_doc_comment)]
    List {
        /// Product name
        #[arg(long)]
        product: String,
        #[command(flatten)]
        projection: crate::cli::ProjectionArgs,
    },

    /// View a single component within a product.
    ///
    /// Looks the component up by exact name within the given product and
    /// prints its ID, description, default assignee, and active flag. JSON
    /// output is the `Component` object. Errors if the product has no
    /// component with that name.
    ///
    /// Examples:
    ///
    ///   bzr component view MyApp Backend
    ///   bzr --json component view MyApp Backend
    ///
    /// See bzr-component-list(1) to enumerate a product's components.
    #[command(verbatim_doc_comment)]
    View {
        /// Product name
        product: String,
        /// Component name (exact match)
        name: String,
        #[command(flatten)]
        projection: crate::cli::ProjectionArgs,
    },

    /// Create a new component within a product (admin only).
    ///
    /// Requires Bugzilla admin permissions on the target product.
    /// All four flags are required: `--product`, `--name`,
    /// `--description`, and `--default-assignee`. The default
    /// assignee must be an existing user account; the component
    /// will appear in `bzr product view <product>` once created.
    ///
    /// Components belong to exactly one product -- moving a
    /// component across products is not supported by the Bugzilla
    /// REST API.
    ///
    /// Examples:
    ///
    ///   bzr component create --product MyApp --name Backend \
    ///     --description "Backend services" \
    ///     --default-assignee dev@example.com
    ///   bzr component create --product MyApp --name Frontend \
    ///     --description "UI / web client" \
    ///     --default-assignee ui-team@example.com
    ///
    /// See bzr-product-view(1) to verify the new component appears.
    #[command(verbatim_doc_comment)]
    Create {
        /// Read component fields from a JSON object (`-` reads stdin)
        #[arg(long, value_name = "PATH")]
        from_json: Option<String>,
        /// Product name
        #[arg(long, required_unless_present = "from_json")]
        product: Option<String>,
        /// Component name
        #[arg(long, required_unless_present = "from_json")]
        name: Option<String>,
        /// Component description
        #[arg(long, required_unless_present = "from_json")]
        description: Option<String>,
        /// Default assignee email
        #[arg(long, required_unless_present = "from_json")]
        default_assignee: Option<String>,
    },

    /// Update a component on a Red Hat Bugzilla server (admin only).
    ///
    /// This command uses Red Hat Bugzilla's XML-RPC `Component.update`
    /// capability. Stock Bugzilla does not advertise that capability and is
    /// refused before an update request is sent.
    ///
    /// Examples:
    ///
    ///   bzr component update --product MyApp --component Backend \
    ///     --description "Updated backend services"
    ///   bzr component update --product MyApp --component Backend \
    ///     --is-active false
    ///   bzr component update --from-json update.json --is-active false
    ///
    /// Product and component may come from flags or JSON; repeated targets
    /// must agree. Explicit editable flags override JSON, including false.
    #[command(verbatim_doc_comment)]
    Update {
        /// Read component fields from a JSON object (`-` reads stdin)
        #[arg(long, value_name = "PATH")]
        from_json: Option<String>,
        /// Product containing the component
        #[arg(long, required_unless_present = "from_json")]
        product: Option<String>,
        /// Current component name
        #[arg(long, required_unless_present = "from_json")]
        component: Option<String>,
        /// New component description
        #[arg(long)]
        description: Option<String>,
        /// New default assignee email
        #[arg(long)]
        default_assignee: Option<String>,
        /// Whether the component is active
        #[arg(long)]
        is_active: Option<bool>,
    },
}

#[cfg(test)]
#[path = "component_tests.rs"]
mod tests;
