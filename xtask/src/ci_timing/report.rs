use crate::test_runtime::comparison::Outcome;
use crate::test_runtime::report::escape;

use super::comparison::{outcome, RunReport};
use super::record::Workflow;

pub fn markdown(reports: &[RunReport]) -> String {
    let mut text = format!("# CI timing: {:?}\n", outcome(reports));
    for (workflow, title) in [
        (Workflow::Ci, "CI pushes to main"),
        (Workflow::Functional, "Scheduled functional tests"),
    ] {
        text.push_str(&format!("\n## {title}\n"));
        let mut runs = reports
            .iter()
            .filter(|report| report.run.workflow == workflow)
            .peekable();
        if runs.peek().is_none() {
            text.push_str("\nNo new runs.\n");
        }
        for report in runs {
            text.push_str(&section(report));
        }
    }
    text
}

fn section(report: &RunReport) -> String {
    let run = report.run;
    let mut text = format!(
        "\n### Run {} attempt {}: {:?}\n\nCommit: {}\n\n\
        | Job or step | Conclusion | Duration | Baseline | Change | Alert |\n\
        | --- | --- | ---: | ---: | ---: | --- |\n",
        run.run_id,
        run.attempt,
        run.conclusion,
        escape(&run.commit.to_string())
    );
    for row in &report.rows {
        let seconds = row.seconds.map(f64::from);
        let change = seconds
            .zip(row.baseline)
            .map(|(seconds, baseline)| seconds - baseline);
        text.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            escape(&row.series),
            row.conclusion
                .map_or_else(|| "—".into(), |conclusion| format!("{conclusion:?}")),
            seconds.map_or_else(|| "—".into(), |value| format!("{value} s")),
            row.baseline
                .map_or_else(|| "—".into(), |value| format!("{value} s")),
            change.map_or_else(|| "—".into(), |value| format!("{value:+} s")),
            if row.level == Outcome::Clean {
                String::new()
            } else {
                format!("{:?}", row.level)
            }
        ));
    }
    text
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
