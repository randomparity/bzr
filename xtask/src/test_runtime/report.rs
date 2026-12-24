#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
use super::comparison::Summary;
use super::record::Run;

pub fn escape(value: &str) -> String {
    let mut result = String::new();
    for character in value.chars() {
        match character {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '|' => result.push_str("&#124;"),
            '\n' | '\r' => result.push(' '),
            '[' | ']' | '(' | ')' | '!' | '*' | '_' | '`' | '\\' => {
                result.push_str(&format!("&#{};", u32::from(character)));
            }
            other => result.push(other),
        }
    }
    result
}

fn duration(value: Option<f64>) -> String {
    value.map_or_else(|| "—".into(), |s| format!("{s:.6}s"))
}

pub fn markdown(run: &Run, summary: &Summary) -> String {
    let mut text = format!(
        "# Rust test runtime: {:?}\n\nContext: {}\n\nCommit: {}\n\n\
        Build elapsed (incremental cache state): {}\n\n\
        Doctest compilation + execution: {}\n\n\
        | Target | Median | Baseline | Delta | MAD | Threshold | Passed / ignored / filtered |\n\
        | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n",
        summary.outcome,
        escape(&run.context.label),
        escape(&run.commit),
        duration(run.build_seconds),
        duration(run.doctest_check_seconds)
    );
    for row in &summary.rows {
        text.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} / {} / {} |\n",
            escape(&row.id),
            duration(Some(row.seconds)),
            duration(row.baseline),
            duration(row.baseline.map(|baseline| row.seconds - baseline)),
            duration(row.mad),
            duration(row.threshold),
            row.counts.passed,
            row.counts.ignored,
            row.counts.filtered
        ));
    }
    for target in &run.doctests {
        text.push_str(&format!(
            "| {} (coverage only) | — | — | — | — | — | {} / {} / {} |\n",
            escape(&target.id),
            target.counts.passed,
            target.counts.ignored,
            target.counts.filtered
        ));
    }
    for message in &summary.messages {
        text.push_str(&format!("\n- {}\n", escape(message)));
    }
    text
}
