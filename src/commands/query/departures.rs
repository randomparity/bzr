use crate::client::BugzillaClient;
use crate::types::query::{
    Comparison, CurrentState, Departure, DepartureDetails, DepartureHistory, DepartureOutcome,
    Observation,
};
use crate::types::{AuthMode, BugAdjacencyError};

const LIMIT: usize = 20;

pub(super) async fn explain(
    client: &BugzillaClient,
    result: &mut Comparison,
    previous: &[Observation],
) {
    let mut departures = Vec::with_capacity(result.left.len());
    for (index, &id) in result.left.iter().enumerate() {
        let outcome = if index >= LIMIT {
            DepartureOutcome::Limited
        } else if let Ok(i) = previous.binary_search_by_key(&id, |row| row.id) {
            lookup(client, &previous[i]).await
        } else {
            DepartureOutcome::Failed {
                operation: "snapshot",
                error: "data_integrity",
            }
        };
        departures.push(Departure { id, outcome });
    }
    result.details = Some(DepartureDetails {
        departures,
        departure_limit_reached: result.left.len() >= LIMIT,
    });
}

// ADR 0281 permits one strict Bug.get and either history or proof, never both.
async fn lookup(client: &BugzillaClient, row: &Observation) -> DepartureOutcome {
    if i64::try_from(row.id).is_err() {
        return DepartureOutcome::Failed {
            operation: "state",
            error: "id_out_of_range",
        };
    }
    let bug = match client.get_bug_adjacency(&row.id.to_string()).await {
        Ok(Ok(bug)) => bug,
        Ok(Err(BugAdjacencyError::NotFoundId | BugAdjacencyError::NotFoundAlias)) => {
            return DepartureOutcome::NotFound
        }
        Ok(Err(BugAdjacencyError::Inaccessible)) => return denied(client).await,
        Err(error) => {
            return DepartureOutcome::Failed {
                operation: "state",
                error: error.error_type(),
            }
        }
    };
    let history = match client
        .departure_history(row.id, &row.last_change_time)
        .await
    {
        Ok(Some(entries)) => DepartureHistory::Recorded(entries),
        Ok(None) => DepartureHistory::Unsupported,
        // Visibility may have changed between reads. Don't publish provisional data.
        Err(error) => {
            return DepartureOutcome::Failed {
                operation: "history",
                error: error.error_type(),
            }
        }
    };
    DepartureOutcome::Visible {
        current: CurrentState {
            status: bug.status,
            resolution: bug.resolution,
            product: bug.product,
            version: bug.version,
            target_milestone: bug.target_milestone,
        },
        history,
    }
}

async fn denied(client: &BugzillaClient) -> DepartureOutcome {
    if client.auth_mode() != AuthMode::Anonymous {
        if let Err(error) = client.prove_current_credentials().await {
            return DepartureOutcome::Undetermined {
                error: error.error_type(),
            };
        }
    }
    DepartureOutcome::Inaccessible
}
