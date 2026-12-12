//! Grading-session failures known to pass: an overloaded or failing provider, a dropped connection, or the plan's
//! usage limit. A validation failure, a blocked check, an access violation or a budget stop is none of them.

use regex::Regex;
use std::sync::LazyLock;

/// The failures known to pass, tried in order against the end of the session's output.
static KINDS: LazyLock<[(&str, Regex); 3]> = LazyLock::new(|| {
    [
        ("overloaded", r"(?i)overloaded|API Error: 529"),
        (
            "server-error",
            r"(?i)API Error: 5\d\d|Internal server error|Connection error|ECONNRESET",
        ),
        (
            "usage-limit",
            r"(?i)usage limit|rate_limit_error|limit reached",
        ),
    ]
    .map(|(kind, pattern)| (kind, Regex::new(pattern).expect("a valid pattern")))
});

/// The kind of usage-limit failures, which pass only once the plan's window resets.
pub const USAGE_LIMIT: &str = "usage-limit";

pub(crate) fn first_characters(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

pub(crate) fn last_characters(text: &str, count: usize) -> String {
    let skip = text.chars().count().saturating_sub(count);
    text.chars().skip(skip).collect()
}

/// The kind of the first failure known to pass that `output` shows, with up to 120 characters on each side of it as
/// evidence on one line.
pub fn classify(output: &str) -> Option<(&'static str, String)> {
    KINDS.iter().find_map(|(kind, pattern)| {
        let found = pattern.find(output)?;
        let before = last_characters(&output[..found.start()], 120);
        let after = first_characters(&output[found.end()..], 120);
        let evidence = format!("{before}{}{after}", found.as_str()).replace('\n', " ");
        Some((*kind, evidence))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_failures_known_to_pass_are_classified() {
        for (output, kind) in [
            (
                "API Error: 529 {\"type\":\"overloaded_error\"}",
                "overloaded",
            ),
            ("API Error: 503 Service Unavailable", "server-error"),
            ("read ECONNRESET", "server-error"),
            ("Claude AI usage limit reached|1765000000", USAGE_LIMIT),
        ] {
            assert_eq!(classify(output).map(|(found, _)| found), Some(kind));
        }
        for output in [
            "validation failed: duplicate group g1 has conflicting verdicts",
            "the run tool refused go run ./cmd/import-boss",
            "Exceeded USD budget (3.00)",
            "",
        ] {
            assert_eq!(classify(output), None, "{output}");
        }
    }

    #[test]
    fn the_evidence_is_the_match_and_its_surroundings_on_one_line() {
        let output = format!("{}\nAPI Error: 529\n{}", "a".repeat(200), "b".repeat(200));
        let (_, evidence) = classify(&output).unwrap();
        assert_eq!(
            evidence,
            format!("{} API Error: 529 {}", "a".repeat(119), "b".repeat(119))
        );
    }
}
