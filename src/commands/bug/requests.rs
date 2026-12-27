use std::collections::{BTreeMap, HashSet};

use crate::cli::{Direction, RequestsArgs};
use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::search::paging::MAX_PAGES;
use crate::commands::runtime::shared::connect_and_configure;
use crate::error::{BzrError, Result};
use crate::output::resources::bug::write_requests;
use crate::output::writers::Writers;
use crate::types::deserialization::JsonObject;
use crate::types::flag::{FlagRequest, FlagStatus, RequestFlag};
use crate::types::query::Observation;
use crate::types::AuthMode;

pub(super) async fn handle(
    args: &RequestsArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let named = args.user.as_deref().map(str::trim);
    if named == Some("") {
        return Err(BzrError::input("--user requires a nonblank login".into()));
    }
    let client = connect_and_configure(ctx).await?;
    client.warn_if_requests_override_mode();
    let anonymous = client.auth_mode() == AuthMode::Anonymous;
    let login = if anonymous {
        named
            .ok_or_else(|| BzrError::Auth("sign in or specify --user LOGIN".into()))?
            .to_owned()
    } else {
        let caller = client.request_login().await?;
        named.map_or(caller, str::to_owned)
    };
    let mut bugs = BTreeMap::new();
    if args.direction != Direction::Outgoing {
        search(&client, "requestees.login_name", &login, &mut bugs).await?;
    }
    if args.direction != Direction::Incoming {
        search(&client, "setters.login_name", &login, &mut bugs).await?;
    }

    let mut queue = Queue {
        login,
        anonymous,
        direction: args.direction,
        ids: HashSet::new(),
        rows: Vec::new(),
    };
    let mut attachments = HashSet::new();
    for (id, flags) in bugs {
        for flag in flags {
            queue.inspect(id, None, &flag)?;
        }
        for attachment in client.attachment_flags(id).await? {
            if !attachments.insert(attachment.id) {
                return Err(BzrError::DataIntegrity(format!(
                    "repeated attachment ID {} in flag requests",
                    attachment.id
                )));
            }
            for JsonObject(flag) in attachment.flags {
                queue.inspect(id, Some(attachment.id), &flag)?;
            }
        }
    }
    queue
        .rows
        .sort_by(|a, b| a.modification_date.cmp(&b.modification_date));
    write_requests(&queue.rows, ctx.format(), w.table_width(), w.out);
    Ok(())
}

async fn search(
    client: &BugzillaClient,
    field: &str,
    login: &str,
    bugs: &mut BTreeMap<u64, Vec<RequestFlag>>,
) -> Result<()> {
    let mut previous = 0;
    let mut offset = 0;
    for _ in 0..MAX_PAGES {
        let page = client.request_page(field, login, offset).await?;
        if page.is_empty() {
            return Ok(());
        }
        for bug in page {
            if bug.id <= previous {
                return Err(BzrError::DataIntegrity(
                    "Bug.search returned repeated, invalid or out-of-order bug IDs".into(),
                ));
            }
            previous = bug.id;
            offset += 1;
            let mut flags: Vec<_> = bug.flags.into_iter().map(|row| row.0).collect();
            flags.sort_unstable_by_key(|f| f.id);
            if bugs.get(&bug.id).is_some_and(|prior| prior != &flags) {
                return Err(BzrError::DataIntegrity(format!(
                    "flags changed between searches for bug {}. Retry bug requests",
                    bug.id
                )));
            }
            bugs.insert(bug.id, flags);
        }
    }
    Err(BzrError::DataIntegrity(format!(
        "bug requests exceeded {MAX_PAGES} search pages"
    )))
}

struct Queue {
    login: String,
    anonymous: bool,
    direction: Direction,
    ids: HashSet<u64>,
    rows: Vec<FlagRequest>,
}

impl Queue {
    fn inspect(
        &mut self,
        bug_id: u64,
        attachment_id: Option<u64>,
        flag: &RequestFlag,
    ) -> Result<()> {
        if flag.id == 0 || !self.ids.insert(flag.id) {
            return Err(BzrError::DataIntegrity(format!(
                "invalid or repeated flag ID on bug {bug_id}"
            )));
        }
        if flag.status != FlagStatus::Request {
            return Ok(());
        }
        self.check_actor(&flag.setter)?;
        if let Some(actor) = &flag.requestee {
            self.check_actor(actor)?;
        }
        if self.direction != Direction::Outgoing
            && flag
                .requestee
                .as_ref()
                .is_some_and(|actor| actor.eq_ignore_ascii_case(&self.login))
        {
            self.add(
                bug_id,
                attachment_id,
                flag,
                ("incoming", Some(&flag.setter)),
            )?;
        }
        if self.direction != Direction::Incoming && flag.setter.eq_ignore_ascii_case(&self.login) {
            self.add(
                bug_id,
                attachment_id,
                flag,
                ("outgoing", flag.requestee.as_deref()),
            )?;
        }
        Ok(())
    }

    fn check_actor(&self, actor: &str) -> Result<()> {
        if actor.trim().is_empty() || actor.trim() != actor {
            return Err(BzrError::DataIntegrity("invalid flag actor login".into()));
        }
        if self.anonymous
            && !actor.split_once('@').is_some_and(|(local, domain)| {
                !local.trim().is_empty() && !domain.trim().is_empty() && !domain.contains('@')
            })
        {
            return Err(BzrError::DataIntegrity(
                "flag actors may be masked for anonymous reads. Sign in and retry".into(),
            ));
        }
        Ok(())
    }

    fn add(
        &mut self,
        bug_id: u64,
        attachment_id: Option<u64>,
        flag: &RequestFlag,
        (direction, other): (&'static str, Option<&str>),
    ) -> Result<()> {
        let date = &flag.modification_date;
        if flag.name.trim().is_empty() || !Observation::valid_time(date) {
            return Err(BzrError::DataIntegrity(format!(
                "invalid flag name or date on bug {bug_id}"
            )));
        }
        self.rows.push(FlagRequest {
            bug_id,
            attachment_id,
            flag: flag.name.clone(),
            direction,
            other_party: other.map(str::to_owned),
            modification_date: date.clone(),
        });
        Ok(())
    }
}

#[cfg(test)]
#[path = "requests_tests.rs"]
mod tests;
