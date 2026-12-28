use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::cli::BlockersArgs;
use crate::client::BugzillaClient;
use crate::error::{BzrError, Result};
use crate::output::resources::blockers::{write_blockers, Blocker, Issue, Report};
use crate::output::writers::Writers;
use crate::types::{AuthMode, BugAdjacencyError, OutputFormat};

#[derive(Default)]
struct Observation {
    open: Option<bool>,
    children: Vec<u64>,
    cut: bool,
}

#[derive(Default)]
struct Walk {
    scheduled: BTreeSet<u64>,
    pending: VecDeque<(u64, Vec<u64>)>,
    graph: BTreeMap<u64, Observation>,
    blockers: Vec<Blocker>,
    issues: Vec<Issue>,
}

impl Walk {
    fn discover(
        &mut self,
        path: &[u64],
        deps: Vec<u64>,
        args: &BlockersArgs,
        node: &mut Observation,
    ) -> Result<()> {
        for id in deps {
            if id == 0 {
                return Err(BzrError::DataIntegrity(format!(
                    "invalid dependency ID {id} in depends_on"
                )));
            }
            if self.scheduled.contains(&id) {
                node.children.push(id);
                continue;
            }
            if node.cut {
                continue;
            }
            let mut next = path.to_vec();
            next.push(id);
            if path.len() > usize::from(args.depth) {
                node.cut = true;
                self.issues.push(Issue {
                    kind: "depth_limit",
                    path: next,
                    detail: format!("Stopped at {} hops", args.depth),
                });
            } else if self.scheduled.len() >= usize::from(args.max_bugs) {
                node.cut = true;
                self.issues.push(Issue {
                    kind: "bug_limit",
                    path: next,
                    detail: format!("Stopped at {} bug reads", args.max_bugs),
                });
            } else {
                node.children.push(id);
                self.scheduled.insert(id);
                self.pending.push_back((id, next));
            }
        }
        Ok(())
    }

    async fn visit(
        &mut self,
        client: &BugzillaClient,
        args: &BlockersArgs,
        id: u64,
        path: Vec<u64>,
    ) -> Result<()> {
        let bug = match client.get_bug_with_resolution(&id.to_string()).await? {
            Ok(bug) => bug,
            Err(fault) => {
                self.issues.push(resource_issue(client, fault, path).await);
                return Ok(());
            }
        };
        let open = bug.resolution.as_deref().map(str::is_empty);
        let mut node = Observation {
            open,
            ..Observation::default()
        };
        if id == args.id || open == Some(true) {
            self.discover(&path, bug.depends_on, args, &mut node)?;
        }
        self.graph.insert(id, node);
        if id == args.id {
            return Ok(());
        }
        if open.is_none() {
            self.issues.push(Issue {
                kind: "undetermined",
                path,
                detail: "Missing resolution".into(),
            });
        } else if open == Some(true) {
            self.blockers.push(Blocker {
                id,
                path,
                summary: bug.summary,
                status: bug.status,
                has_open_blockers: None,
            });
        }
        Ok(())
    }

    fn has_open_children(&self, id: u64) -> Option<bool> {
        let node = self.graph.get(&id)?;
        let mut known = !node.cut;
        for child in &node.children {
            match self.graph.get(child).and_then(|child| child.open) {
                Some(true) => return Some(true),
                None => known = false,
                Some(false) => {}
            }
        }
        known.then_some(false)
    }

    fn finish(mut self, root: u64) -> Report {
        let mut blockers = std::mem::take(&mut self.blockers);
        for blocker in &mut blockers {
            blocker.has_open_blockers = self.has_open_children(blocker.id);
        }
        find_cycles(
            &self.graph,
            root,
            &mut Vec::new(),
            &mut BTreeSet::new(),
            &mut self.issues,
        );
        Report {
            root,
            complete: self.issues.is_empty(),
            blockers,
            issues: self.issues,
        }
    }
}

// Breadth-first discovery alone cannot distinguish a shared dependency from a cycle.
fn find_cycles(
    graph: &BTreeMap<u64, Observation>,
    id: u64,
    path: &mut Vec<u64>,
    seen: &mut BTreeSet<u64>,
    issues: &mut Vec<Issue>,
) {
    let Some(node) = graph.get(&id) else { return };
    if !seen.insert(id) {
        if path.contains(&id) {
            let mut witness = path.clone();
            witness.push(id);
            issues.push(Issue {
                kind: "cycle",
                path: witness,
                detail: format!("Returns to #{id}"),
            });
        }
        return;
    }
    path.push(id);
    for child in &node.children {
        find_cycles(graph, *child, path, seen, issues);
    }
    path.pop();
}

async fn resource_issue(
    client: &BugzillaClient,
    fault: BugAdjacencyError,
    path: Vec<u64>,
) -> Issue {
    if fault == BugAdjacencyError::Inaccessible && client.auth_mode() != AuthMode::Anonymous {
        if let Err(error) = client.prove_current_credentials().await {
            let cause = error.http_status().map_or_else(
                || error.error_type().to_owned(),
                |status| format!("HTTP {status}"),
            );
            return Issue {
                kind: "undetermined",
                path,
                detail: format!("Bugzilla 102, credential proof failed ({cause})"),
            };
        }
    }
    Issue {
        kind: fault.type_name(),
        path,
        detail: format!("Bugzilla {}", fault.api_code()),
    }
}

pub(super) async fn handle(
    client: &BugzillaClient,
    args: &BlockersArgs,
    format: OutputFormat,
    w: &mut Writers<'_>,
) -> Result<()> {
    let mut walk = Walk::default();
    walk.scheduled.insert(args.id);
    walk.pending.push_back((args.id, vec![args.id]));
    while let Some((id, path)) = walk.pending.pop_front() {
        walk.visit(client, args, id, path).await?;
    }
    write_blockers(&walk.finish(args.id), format, w);
    Ok(())
}

#[cfg(test)]
#[path = "blockers_tests.rs"]
mod tests;
