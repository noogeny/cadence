use regex::Regex;

use crate::cockpit::BlockedReason;
use crate::registry::CliAgentSpec;

/// Heuristic status detected from recent terminal output lines for CLI agents
/// that do not emit structured plugin events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetectedOutputState {
    Blocked {
        reason: BlockedReason,
        matched_line: String,
    },
    Working {
        matched_line: String,
    },
    Done {
        matched_line: String,
    },
    Unknown,
}

const DEFAULT_PERMISSION_PATTERNS: &[&str] = &[
    r"(?i)\b(allow|approve|permit)\b.*(\?|\[y/n\]|\(y/n\))",
    r"(?i)do you want to (run|execute|proceed|allow|apply)",
    r"(?i)waiting for (approval|confirmation|permission)",
    r"(?i)press enter to (continue|approve)",
    r"(?i)\[y/n\]\s*$",
    r"(?i)\(y/n\)\s*$",
];

const DEFAULT_QUESTION_PATTERNS: &[&str] = &[
    r"(?i)choose an option",
    r"(?i)select one of",
    r"(?i)needs your input",
];

const DEFAULT_WORKING_PATTERNS: &[&str] = &[
    r"(?i)\b(thinking|reasoning|analyzing|searching|editing|running tool)\b\.{0,3}",
    r"[⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏]",
];

/// Classifies recent terminal output lines (newest last) using custom agent patterns
/// first and built-in universal CLI agent heuristics as fallback.
pub fn classify_output_lines(lines: &[&str], agent: Option<&CliAgentSpec>) -> DetectedOutputState {
    // Inspect from the bottom (most recent output) upwards.
    for raw_line in lines.iter().rev().take(12) {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(spec) = agent {
            if matches_any(line, &spec.blocked_patterns) {
                return DetectedOutputState::Blocked {
                    reason: BlockedReason::NeedsInput,
                    matched_line: line.to_string(),
                };
            }
            if matches_any(line, &spec.done_patterns) {
                return DetectedOutputState::Done {
                    matched_line: line.to_string(),
                };
            }
            if matches_any(line, &spec.working_patterns) {
                return DetectedOutputState::Working {
                    matched_line: line.to_string(),
                };
            }
        }

        if matches_any_static(line, DEFAULT_PERMISSION_PATTERNS) {
            return DetectedOutputState::Blocked {
                reason: BlockedReason::PermissionRequest,
                matched_line: line.to_string(),
            };
        }
        if matches_any_static(line, DEFAULT_QUESTION_PATTERNS) {
            return DetectedOutputState::Blocked {
                reason: BlockedReason::QuestionAsked,
                matched_line: line.to_string(),
            };
        }
        if matches_any_static(line, DEFAULT_WORKING_PATTERNS) {
            return DetectedOutputState::Working {
                matched_line: line.to_string(),
            };
        }
    }

    DetectedOutputState::Unknown
}

fn matches_any(line: &str, patterns: &[String]) -> bool {
    patterns
        .iter()
        .filter_map(|p| Regex::new(p).ok())
        .any(|re| re.is_match(line))
}

fn matches_any_static(line: &str, patterns: &[&str]) -> bool {
    patterns
        .iter()
        .filter_map(|p| Regex::new(p).ok())
        .any(|re| re.is_match(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_permission_prompt_and_working_spinner() {
        let blocked = classify_output_lines(
            &[
                "Running git status...",
                "Allow command `rm -rf build`? [y/N]",
            ],
            None,
        );
        assert!(matches!(
            blocked,
            DetectedOutputState::Blocked {
                reason: BlockedReason::PermissionRequest,
                ..
            }
        ));

        let working = classify_output_lines(&["⠋ Thinking about refactor..."], None);
        assert!(matches!(working, DetectedOutputState::Working { .. }));
    }
}
