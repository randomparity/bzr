/// Per-command metadata used before command execution starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommandCapabilities {
    supports_dry_run: bool,
    credential_requirement: Option<&'static str>,
}

impl CommandCapabilities {
    #[must_use]
    pub(crate) const fn anonymous() -> Self {
        Self {
            supports_dry_run: false,
            credential_requirement: None,
        }
    }

    #[must_use]
    pub(crate) const fn authenticated(command_name: &'static str) -> Self {
        Self {
            supports_dry_run: false,
            credential_requirement: Some(command_name),
        }
    }

    #[must_use]
    const fn dry_run_mutation(command_name: &'static str) -> Self {
        Self {
            supports_dry_run: true,
            credential_requirement: Some(command_name),
        }
    }

    #[must_use]
    pub(crate) const fn supports_dry_run(self) -> bool {
        self.supports_dry_run
    }

    #[must_use]
    pub(crate) const fn credential_requirement(self) -> Option<&'static str> {
        self.credential_requirement
    }
}

// Each declaration supplies both the dispatch capability and its advertised name.
macro_rules! dry_run_capabilities {
    ($($local:ident = $local_name:literal),+; $first:ident = $first_name:literal, $($command:ident = $name:literal),+ $(,)?) => {
        impl CommandCapabilities {
            $(pub(crate) const $local: Self = Self {
                supports_dry_run: true, credential_requirement: None,
            };)+
            pub(crate) const $first: Self = Self::dry_run_mutation($first_name);
            $(pub(crate) const $command: Self = Self::dry_run_mutation($name);)+
        }

        pub(crate) const DRY_RUN_COMMANDS: &str = concat!($first_name, $(", ", $name),+, $(", ", $local_name),+);
    };
}

dry_run_capabilities! {
    CONFIG_UPDATE_SERVER = "config update-server",
    SKILLS_INSTALL = "skills install";
    BUG_CREATE = "bug create",
    BUG_CLONE = "bug clone",
    BUG_UNDO = "bug undo",
    BUG_UPDATE = "bug update",
    BUG_TAG = "bug tag",
    BUG_EXTERNAL_BUG = "bug external-bug",
    BUG_RESOLVE = "bug resolve",
    BUG_CLOSE = "bug close",
    BUG_REOPEN = "bug reopen",
    BUG_DUP = "bug dup",
    COMMENT_ADD = "comment add",
    COMMENT_TAG = "comment tag",
    ATTACHMENT_UPLOAD = "attachment upload",
    ATTACHMENT_UPDATE = "attachment update",
    PRODUCT_CREATE = "product create",
    PRODUCT_UPDATE = "product update",
    COMPONENT_CREATE = "component create",
    COMPONENT_UPDATE = "component update",
    USER_CREATE = "user create",
    USER_UPDATE = "user update",
    GROUP_CREATE = "group create",
    GROUP_UPDATE = "group update",
    GROUP_ADD_USER = "group add-user",
    GROUP_REMOVE_USER = "group remove-user",
}
