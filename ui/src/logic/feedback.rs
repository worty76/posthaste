//! Pure Markdown formatting for the Settings Feedback / Issue Report dialog.

use posthaste_model::{FeedbackKind, Os};

pub fn os_name(os: Os) -> &'static str {
    match os {
        Os::Macos => "macOS",
        Os::Windows => "Windows",
        Os::Linux => "Linux",
    }
}

/// One-line non-personal diagnostic summary attached to reports.
pub fn diagnostics_line(version: &str, os: Os, session: &str, language: &str) -> String {
    format!(
        "Posthaste v{version} · {} ({session}) · {language}",
        os_name(os)
    )
}

/// Formats a copyable Markdown report for Discord or GitHub.
pub fn format_markdown(
    kind: FeedbackKind,
    title: &str,
    details: &str,
    version: &str,
    os: Os,
    session: &str,
    language: &str,
) -> String {
    let tag = match kind {
        FeedbackKind::Bug => "Bug",
        FeedbackKind::Improvement => "Improvement",
        FeedbackKind::Feature => "Feature",
    };
    let diag = diagnostics_line(version, os, session, language);
    let details = details.trim();
    if details.is_empty() {
        format!("**[{tag}] {}**\n\n_{diag}_", title.trim())
    } else {
        format!("**[{tag}] {}**\n\n{details}\n\n_{diag}_", title.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_markdown_report_with_safe_diagnostics() {
        let md = format_markdown(
            FeedbackKind::Feature,
            "Add weekly view",
            "Would help review tasks.",
            "0.7.5",
            Os::Linux,
            "wayland",
            "en",
        );
        assert!(md.starts_with("**[Feature] Add weekly view**"));
        assert!(md.contains("Would help review tasks."));
        assert!(md.contains("Posthaste v0.7.5 · Linux (wayland) · en"));
    }
}
