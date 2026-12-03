pub(super) fn is_initial_prompt_title(candidate: &str, initial_prompt: &str) -> bool {
    let candidate = normalize_whitespace(candidate);
    let initial_prompt = normalize_whitespace(initial_prompt);
    candidate == initial_prompt
        || candidate
            .strip_suffix('…')
            .or_else(|| candidate.strip_suffix("..."))
            .map(str::trim_end)
            .is_some_and(|prefix| !prefix.is_empty() && initial_prompt.starts_with(prefix))
}

pub(super) fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Condenses a verbose first user prompt into a clean, readable sidebar/tab title
/// when the agent has not yet written a dedicated summary name.
pub(super) fn condense_prompt_to_title(raw: &str) -> Option<String> {
    // Strip markdown formatting noise (bold, headings, inline code).
    let cleaned = raw
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .replace('\r', "\n");
    let first_line = cleaned
        .lines()
        .map(str::trim)
        .map(|l| l.trim_start_matches(['#', '-', '*', '>', ' ']).trim())
        .find(|l| !l.is_empty())?;

    let mut text = normalize_whitespace(first_line);
    for prefix in [
        "请帮我查一下",
        "请帮我查下",
        "请帮我看一下",
        "请帮我看下",
        "帮我查一下",
        "帮我查下",
        "帮我看一下",
        "帮我看下",
        "请帮我",
        "麻烦帮我",
        "帮我",
        "请问一下",
        "请问",
        "能不能帮我",
        "我想问一下",
        "我想问下",
        "Please help me ",
        "Can you help me ",
        "Help me ",
        "Please ",
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            let trimmed_rest = rest.trim_start_matches(['，', ',', '：', ':', ' ']);
            if trimmed_rest.chars().count() >= 4 {
                text = trimmed_rest.to_owned();
                break;
            }
        }
    }

    // Prefer the first self-contained clause when the prompt is a multi-clause sentence.
    if text.chars().count() > 22
        && let Some(clause) = text
            .split(['，', '。', '！', '？', '；', ';', '\n'])
            .map(str::trim)
            .find(|c| c.chars().count() >= 4)
    {
        text = clause.to_owned();
    }

    // Strip conversational question tails so raw prompts read like crisp topic titles.
    let mut trimmed = text
        .trim()
        .trim_end_matches(['？', '?', '！', '!', '。'])
        .trim();
    for suffix in [
        "是怎么样的",
        "是怎样的",
        "是什么样的",
        "怎么样",
        "咋样",
        "吗",
        "呀",
        "呢",
        "啊",
    ] {
        if let Some(stem) = trimmed.strip_suffix(suffix) {
            let stem = stem.trim();
            if stem.chars().count() >= 4 {
                trimmed = stem;
                break;
            }
        }
    }

    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn is_working_directory_title(cleaned: &str, working_directory: &str) -> bool {
    let wd = working_directory.trim().trim_end_matches('/');
    if !wd.is_empty() {
        if cleaned == wd {
            return true;
        }
        if let Some(basename) = std::path::Path::new(wd)
            .file_name()
            .and_then(|name| name.to_str())
            && cleaned.eq_ignore_ascii_case(basename)
        {
            return true;
        }
    }
    false
}

fn is_generic_cli_agent_osc_title(cleaned: &str, working_directory: &str) -> bool {
    if cleaned.is_empty() || is_working_directory_title(cleaned, working_directory) {
        return true;
    }
    let lower = cleaned.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "claude"
            | "claude code"
            | "codex"
            | "codex cli"
            | "agy"
            | "antigravity"
            | "gemini"
            | "gemini cli"
            | "opencode"
            | "zsh"
            | "bash"
            | "fish"
            | "sh"
            | "tmux"
            | "terminal"
            | "new session"
    )
}

pub(super) fn meaningful_cli_agent_osc_title(
    raw_title: &str,
    working_directory: &str,
) -> Option<String> {
    let trimmed = raw_title.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip leading terminal spinner / status symbols that Claude Code & Codex prepend
    // to OSC 0/2 window titles (e.g. Braille spinners U+2800..=U+28FF, ✳, ✦, •, etc.).
    let stripped = trimmed
        .trim_start_matches(|c: char| {
            c.is_whitespace()
                || ('\u{2800}'..='\u{28FF}').contains(&c)
                || matches!(
                    c,
                    '✳' | '✴'
                        | '✦'
                        | '✧'
                        | '✶'
                        | '✻'
                        | '✽'
                        | '●'
                        | '•'
                        | '·'
                        | '▸'
                        | '▶'
                        | '⏳'
                        | '✓'
                        | '✔'
                )
        })
        .trim();
    // Codex appends the working directory to its OSC title, including first-prompt defaults.
    let stripped = stripped
        .rsplit_once(" | ")
        .filter(|(_, suffix)| is_working_directory_title(suffix.trim(), working_directory))
        .map_or(stripped, |(title, _)| title.trim());
    if is_generic_cli_agent_osc_title(stripped, working_directory) {
        return None;
    }
    Some(stripped.to_owned())
}
