//! Whether a program ended by a crash, read from the log of its run.

use serde::Serialize;

use crate::container;

/// Crash evidence in a runner log.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CrashSignals {
    /// Exception codes Wine reported as unhandled (`c0000005`, ...).
    pub unhandled_exception_codes: Vec<String>,
    /// The log lines that showed it, at most 8.
    pub lines: Vec<String>,
}

impl CrashSignals {
    pub fn crashed(&self) -> bool {
        !self.unhandled_exception_codes.is_empty() || !self.lines.is_empty()
    }
}

/// Unhandled exceptions and Wine's fatal `unimplemented function` aborts.
pub fn detect_crash_signals(log: &str) -> CrashSignals {
    let diagnosis = container::analyze_wine_launch_log("run", log, 20_000);
    let mut signals = CrashSignals::default();
    for ex in diagnosis.exceptions.iter().filter(|e| {
        matches!(
            e.source.as_str(),
            "unhandled_page_fault" | "unhandled_exception"
        )
    }) {
        if !signals
            .unhandled_exception_codes
            .contains(&ex.exception_code)
        {
            signals
                .unhandled_exception_codes
                .push(ex.exception_code.clone());
        }
    }
    let mut crashpad_handling_at = None;
    for (line_number, line) in log.lines().enumerate() {
        let lower = line.to_ascii_lowercase();
        let message = lower.trim();
        // Sentry can handle a crash before Wine logs it as an unhandled
        // exception.
        if message == "[sentry] info flushing session and queue before crashpad handler" {
            crashpad_handling_at = Some(line_number);
        }
        let crashpad_handoff = message == "[sentry] info handing control over to crashpad"
            && crashpad_handling_at
                .take()
                .is_some_and(|start| line_number - start <= 32);
        let fatal = lower.contains("wine: unhandled")
            || lower.contains("unhandled exception:")
            || (lower.contains("wine: call from") && lower.contains("unimplemented function"))
            || crashpad_handoff;
        if fatal && signals.lines.len() < 8 {
            signals.lines.push(line.trim().to_string());
        }
    }
    signals
}
