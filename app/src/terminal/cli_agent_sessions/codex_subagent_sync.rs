use std::ffi::{CStr, CString};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::ptr;

use chrono::{DateTime, TimeZone, Utc};

use super::CLIAgentSubagent;

/// Live turn execution state inferred from a Codex thread's local rollout JSONL file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexLiveStatus {
    InProgress,
    Blocked,
    Success,
}

/// Snapshot of an active Codex thread's concise title, live status, and child subagents (read-only).
#[derive(Debug, Clone, Default)]
pub struct CodexThreadSnapshot {
    pub thread_id: Option<String>,
    pub title: Option<String>,
    pub live_status: Option<CodexLiveStatus>,
    pub subagents: Vec<CLIAgentSubagent>,
}

/// Finds the Codex home directory (`$CODEX_HOME` or `~/.codex`).
fn codex_home_dir() -> Option<PathBuf> {
    std::env::var("CODEX_HOME")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
}

/// Finds the latest Codex state SQLite database under `~/.codex/state_*.sqlite`
/// (preferring the highest numeric suffix, e.g. `state_5.sqlite`).
pub fn latest_codex_state_db_path() -> Option<PathBuf> {
    let codex_home = codex_home_dir()?;

    let entries = std::fs::read_dir(&codex_home).ok()?;
    let mut best: Option<(u32, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(num_str) = name
            .strip_prefix("state_")
            .and_then(|rest| rest.strip_suffix(".sqlite"))
            && let Ok(ver) = num_str.parse::<u32>()
        {
            if best.as_ref().is_none_or(|(best_v, _)| ver > *best_v) {
                best = Some((ver, path));
            }
        }
    }
    best.map(|(_, path)| path)
}

/// Queries Codex thread title + subagents for an active Codex terminal session (strictly read-only).
pub fn scan_thread_snapshot(
    cwd: Option<&str>,
    session_id: Option<&str>,
    session_started_at: DateTime<Utc>,
    limit: i32,
) -> CodexThreadSnapshot {
    let Some(db_path) = latest_codex_state_db_path() else {
        return CodexThreadSnapshot::default();
    };
    query_codex_thread_snapshot(&db_path, cwd, session_id, session_started_at, limit)
}

struct SqliteDbGuard(*mut libsqlite3_sys::sqlite3);
impl Drop for SqliteDbGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                libsqlite3_sys::sqlite3_close(self.0);
            }
        }
    }
}

struct SqliteStmtGuard(*mut libsqlite3_sys::sqlite3_stmt);
impl Drop for SqliteStmtGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                libsqlite3_sys::sqlite3_finalize(self.0);
            }
        }
    }
}

unsafe fn column_text(stmt: *mut libsqlite3_sys::sqlite3_stmt, col: i32) -> String {
    let ptr = unsafe { libsqlite3_sys::sqlite3_column_text(stmt, col) };
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr.cast()) }
        .to_string_lossy()
        .into_owned()
}

fn open_readonly_db(db_path: &Path) -> Option<SqliteDbGuard> {
    if !db_path.is_file() {
        return None;
    }
    let path_str = db_path.to_str()?;

    // First try standard read-only open (handles live WAL updates cleanly when directory is readable).
    if let Ok(c_path) = CString::new(path_str) {
        let mut raw_db: *mut libsqlite3_sys::sqlite3 = ptr::null_mut();
        let flags = libsqlite3_sys::SQLITE_OPEN_READONLY | libsqlite3_sys::SQLITE_OPEN_NOMUTEX;
        let rc = unsafe {
            libsqlite3_sys::sqlite3_open_v2(c_path.as_ptr(), &mut raw_db, flags, ptr::null())
        };
        if rc == libsqlite3_sys::SQLITE_OK && !raw_db.is_null() {
            unsafe {
                libsqlite3_sys::sqlite3_busy_timeout(raw_db, 100);
            }
            return Some(SqliteDbGuard(raw_db));
        }
        if !raw_db.is_null() {
            unsafe {
                libsqlite3_sys::sqlite3_close(raw_db);
            }
        }
    }

    // Fallback to immutable URI read-only open if WAL/shm files cannot be locked.
    let uri = format!("file:{path_str}?mode=ro&immutable=1");
    let c_uri = CString::new(uri).ok()?;
    let mut raw_db: *mut libsqlite3_sys::sqlite3 = ptr::null_mut();
    let flags = libsqlite3_sys::SQLITE_OPEN_READONLY
        | libsqlite3_sys::SQLITE_OPEN_URI
        | libsqlite3_sys::SQLITE_OPEN_NOMUTEX;
    let rc = unsafe {
        libsqlite3_sys::sqlite3_open_v2(c_uri.as_ptr(), &mut raw_db, flags, ptr::null())
    };
    let guard = SqliteDbGuard(raw_db);
    if rc == libsqlite3_sys::SQLITE_OK && !guard.0.is_null() {
        Some(guard)
    } else {
        None
    }
}

fn normalize_cwd(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn resolve_parent_thread_id(
    db: *mut libsqlite3_sys::sqlite3,
    cwd: Option<&str>,
    session_id: Option<&str>,
    session_started_at: DateTime<Utc>,
) -> Option<String> {
    if let Some(sid) = session_id.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(sid.to_owned());
    }

    let target_cwd = normalize_cwd(cwd?);
    let c_cwd = CString::new(target_cwd).ok()?;
    // Only bind an unbound Codex terminal to a thread updated at or after this session started
    // (5s skew tolerance), so a brand-new `codex` tab never pulls in closed historical threads.
    let min_updated_at = session_started_at.timestamp().saturating_sub(5);
    let sql = CString::new(
        "SELECT id FROM threads \
         WHERE rtrim(cwd, '/') = ?1 \
           AND source NOT LIKE '{\"subagent\"%' \
           AND COALESCE(archived, 0) = 0 \
           AND COALESCE(updated_at, 0) >= ?2 \
         ORDER BY updated_at DESC \
         LIMIT 1",
    )
    .ok()?;

    let mut raw_stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
    let prep_rc = unsafe {
        libsqlite3_sys::sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw_stmt, ptr::null_mut())
    };
    let stmt = SqliteStmtGuard(raw_stmt);
    if prep_rc != libsqlite3_sys::SQLITE_OK || stmt.0.is_null() {
        return None;
    }

    unsafe {
        libsqlite3_sys::sqlite3_bind_text(
            stmt.0,
            1,
            c_cwd.as_ptr(),
            -1,
            libsqlite3_sys::SQLITE_TRANSIENT(),
        );
        libsqlite3_sys::sqlite3_bind_int64(stmt.0, 2, min_updated_at);
        if libsqlite3_sys::sqlite3_step(stmt.0) == libsqlite3_sys::SQLITE_ROW {
            let id = column_text(stmt.0, 0);
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    None
}

/// Pure SQLite query for Codex thread title + child subagents.
pub fn query_codex_thread_snapshot(
    db_path: &Path,
    cwd: Option<&str>,
    session_id: Option<&str>,
    session_started_at: DateTime<Utc>,
    limit: i32,
) -> CodexThreadSnapshot {
    let Some(db) = open_readonly_db(db_path) else {
        return CodexThreadSnapshot::default();
    };
    let Some(parent_id) = resolve_parent_thread_id(db.0, cwd, session_id, session_started_at) else {
        return CodexThreadSnapshot::default();
    };

    let thread_info = query_thread_info(db.0, &parent_id);
    let rollout_path = thread_info
        .as_ref()
        .map(|(_, _, _, rp)| rp.clone())
        .filter(|rp| !rp.is_empty());
    let db_title = thread_info.map(|(n, t, f, _)| (n, t, f));
    let title = resolve_codex_display_title(&parent_id, db_title);
    let subagents = query_subagents_for_parent(db.0, &parent_id, limit);
    let mut live_status = rollout_path
        .as_deref()
        .and_then(|rp| infer_codex_live_status_from_rollout(Path::new(rp)));
    if subagents.iter().any(|s| s.is_running) && live_status != Some(CodexLiveStatus::Blocked) {
        live_status = Some(CodexLiveStatus::InProgress);
    }

    CodexThreadSnapshot {
        thread_id: Some(parent_id),
        title,
        live_status,
        subagents,
    }
}

fn query_thread_info(
    db: *mut libsqlite3_sys::sqlite3,
    parent_id: &str,
) -> Option<(String, String, String, String)> {
    let c_parent = CString::new(parent_id).ok()?;
    let sql = CString::new(
        "SELECT COALESCE(name, ''), COALESCE(title, ''), COALESCE(first_user_message, ''), COALESCE(rollout_path, '') \
         FROM threads WHERE id = ?1 LIMIT 1",
    )
    .ok()?;

    let mut raw_stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
    let prep_rc = unsafe {
        libsqlite3_sys::sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw_stmt, ptr::null_mut())
    };
    let stmt = SqliteStmtGuard(raw_stmt);
    if prep_rc != libsqlite3_sys::SQLITE_OK || stmt.0.is_null() {
        return None;
    }

    unsafe {
        libsqlite3_sys::sqlite3_bind_text(
            stmt.0,
            1,
            c_parent.as_ptr(),
            -1,
            libsqlite3_sys::SQLITE_TRANSIENT(),
        );
        if libsqlite3_sys::sqlite3_step(stmt.0) == libsqlite3_sys::SQLITE_ROW {
            let name = column_text(stmt.0, 0);
            let title = column_text(stmt.0, 1);
            let first_msg = column_text(stmt.0, 2);
            let rollout_path = column_text(stmt.0, 3);
            return Some((name, title, first_msg, rollout_path));
        }
    }
    None
}

/// Tail-reads a Codex rollout JSONL file (strictly read-only) and infers whether the
/// latest turn is currently running, blocked on approval/input, or completed.
pub(crate) fn infer_codex_live_status_from_rollout(path: &Path) -> Option<CodexLiveStatus> {
    const MAX_TAIL_BYTES: u64 = 128 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let truncated = len > MAX_TAIL_BYTES;
    if truncated {
        file.seek(SeekFrom::Start(len - MAX_TAIL_BYTES)).ok()?;
    }
    let mut buf = Vec::with_capacity(len.min(MAX_TAIL_BYTES) as usize);
    file.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);

    let mut lines = text.lines();
    if truncated {
        // Discard potentially partial first line after seeking into the middle of the file.
        lines.next();
    }

    let mut status: Option<CodexLiveStatus> = None;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(top_type) = val.get("type").and_then(|v| v.as_str()) else {
            continue;
        };
        match top_type {
            "turn_context" => {
                status = Some(CodexLiveStatus::InProgress);
            }
            "event_msg" => {
                let payload_type = val
                    .get("payload")
                    .and_then(|p| p.get("type"))
                    .and_then(|t| t.as_str());
                match payload_type {
                    Some(
                        "task_started"
                        | "user_message"
                        | "exec_command_begin"
                        | "mcp_tool_call_begin"
                        | "item_started"
                        | "item_completed"
                        | "agent_reasoning",
                    ) => {
                        status = Some(CodexLiveStatus::InProgress);
                    }
                    Some(
                        "exec_approval_request"
                        | "apply_patch_approval_request"
                        | "request_user_input"
                        | "elicitation_request"
                        | "permission_request",
                    ) => {
                        status = Some(CodexLiveStatus::Blocked);
                    }
                    Some("task_complete" | "turn_aborted" | "turn_cancelled") => {
                        status = Some(CodexLiveStatus::Success);
                    }
                    _ => {}
                }
            }
            "response_item" => {
                let payload_type = val
                    .get("payload")
                    .and_then(|p| p.get("type"))
                    .and_then(|t| t.as_str());
                if matches!(
                    payload_type,
                    Some(
                        "reasoning"
                            | "custom_tool_call"
                            | "custom_tool_call_output"
                            | "function_call"
                            | "function_call_output"
                    )
                ) {
                    status = Some(CodexLiveStatus::InProgress);
                }
            }
            _ => {}
        }
    }
    status
}

fn lookup_session_index_thread_name(thread_id: &str) -> Option<String> {
    let index_path = codex_home_dir()?.join("session_index.jsonl");
    let content = std::fs::read_to_string(index_path).ok()?;
    // Walk newest entries first.
    for line in content.lines().rev().take(200) {
        if !line.contains(thread_id) {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(line)
            && val.get("id").and_then(|v| v.as_str()) == Some(thread_id)
            && let Some(name) = val
                .get("thread_name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            return Some(name.to_owned());
        }
    }
    None
}

fn resolve_codex_display_title(
    thread_id: &str,
    db_fields: Option<(String, String, String)>,
) -> Option<String> {
    let index_name = lookup_session_index_thread_name(thread_id);
    let (db_name, db_title, first_msg) = db_fields.unwrap_or_default();
    let normalized_first = normalize_whitespace(&first_msg);

    // Prefer an explicit AI-generated / user-renamed summary name whenever it differs
    // from the raw first user prompt.
    for candidate in [index_name.as_deref(), Some(db_name.as_str())]
        .into_iter()
        .flatten()
    {
        let trimmed = normalize_whitespace(candidate);
        if !trimmed.is_empty() && trimmed != normalized_first {
            return Some(trimmed);
        }
    }

    // Fallback: cleanly condense the thread's title/first prompt into a crisp label.
    for raw in [
        index_name.as_deref(),
        Some(db_name.as_str()),
        Some(db_title.as_str()),
        Some(first_msg.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(condensed) = condense_prompt_to_title(raw) {
            return Some(condensed);
        }
    }
    None
}

fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Condenses a verbose first user prompt into a clean, readable sidebar/tab title
/// when the agent has not yet written a dedicated summary name.
pub(crate) fn condense_prompt_to_title(raw: &str) -> Option<String> {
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
    let mut trimmed = text.trim().trim_end_matches(['？', '?', '！', '!', '。']).trim();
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

fn query_subagents_for_parent(
    db: *mut libsqlite3_sys::sqlite3,
    parent_id: &str,
    limit: i32,
) -> Vec<CLIAgentSubagent> {
    let Some(c_parent) = CString::new(parent_id).ok() else {
        return Vec::new();
    };

    let Some(sql) = CString::new(
        "SELECT e.child_thread_id, e.status, \
                COALESCE(t.agent_nickname, ''), COALESCE(t.agent_role, ''), \
                COALESCE(t.agent_path, ''), COALESCE(t.title, ''), \
                COALESCE(t.preview, ''), COALESCE(t.source, ''), COALESCE(t.updated_at, 0) \
         FROM thread_spawn_edges e \
         LEFT JOIN threads t ON t.id = e.child_thread_id \
         WHERE e.parent_thread_id = ?1 \
         ORDER BY (CASE WHEN lower(e.status) = 'open' THEN 0 ELSE 1 END), \
                  COALESCE(t.updated_at, 0) DESC \
         LIMIT ?2",
    )
    .ok() else {
        return Vec::new();
    };

    let mut raw_stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
    let prep_rc = unsafe {
        libsqlite3_sys::sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut raw_stmt, ptr::null_mut())
    };
    let stmt = SqliteStmtGuard(raw_stmt);
    if prep_rc != libsqlite3_sys::SQLITE_OK || stmt.0.is_null() {
        return Vec::new();
    }

    unsafe {
        libsqlite3_sys::sqlite3_bind_text(
            stmt.0,
            1,
            c_parent.as_ptr(),
            -1,
            libsqlite3_sys::SQLITE_TRANSIENT(),
        );
        libsqlite3_sys::sqlite3_bind_int(stmt.0, 2, limit);
    }

    let mut results = Vec::new();
    loop {
        let step_rc = unsafe { libsqlite3_sys::sqlite3_step(stmt.0) };
        if step_rc != libsqlite3_sys::SQLITE_ROW {
            break;
        }
        let child_id = unsafe { column_text(stmt.0, 0) };
        if child_id.is_empty() {
            continue;
        }
        let edge_status = unsafe { column_text(stmt.0, 1) };
        let nickname = unsafe { column_text(stmt.0, 2) };
        let role = unsafe { column_text(stmt.0, 3) };
        let agent_path = unsafe { column_text(stmt.0, 4) };
        let title_raw = unsafe { column_text(stmt.0, 5) };
        let preview_raw = unsafe { column_text(stmt.0, 6) };
        let source_raw = unsafe { column_text(stmt.0, 7) };
        let updated_at_secs = unsafe { libsqlite3_sys::sqlite3_column_int64(stmt.0, 8) };

        let is_running = edge_status.eq_ignore_ascii_case("open");
        let name = format_codex_subagent_name(&nickname, &role, &agent_path);
        let title = format_codex_subagent_title(&title_raw, &preview_raw, &agent_path);
        let depth = parse_depth_from_source(&source_raw).unwrap_or(1);
        let updated_at: Option<DateTime<Utc>> = (updated_at_secs > 0)
            .then(|| Utc.timestamp_opt(updated_at_secs, 0).single())
            .flatten();

        results.push(CLIAgentSubagent {
            id: child_id,
            name,
            title,
            is_running,
            depth,
            updated_at,
        });
    }

    results
}

fn format_codex_subagent_name(nickname: &str, role: &str, agent_path: &str) -> String {
    let nick = nickname.trim();
    let role = role.trim();
    let has_distinct_role = !role.is_empty() && !role.eq_ignore_ascii_case("default");
    match (nick.is_empty(), has_distinct_role) {
        (false, true) => format!("{nick} ({role})"),
        (false, false) => nick.to_owned(),
        (true, true) => role.to_owned(),
        (true, false) => agent_path
            .trim()
            .rsplit('/')
            .find(|s| !s.is_empty())
            .unwrap_or("subagent")
            .to_owned(),
    }
}

fn format_codex_subagent_title(title: &str, preview: &str, agent_path: &str) -> Option<String> {
    let t = title.trim();
    if !t.is_empty() {
        return Some(t.to_owned());
    }
    let p = preview.trim();
    if !p.is_empty() {
        return Some(p.to_owned());
    }
    agent_path
        .trim()
        .rsplit('/')
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}

fn parse_depth_from_source(source_json: &str) -> Option<u8> {
    let value: serde_json::Value = serde_json::from_str(source_json).ok()?;
    let depth = value
        .pointer("/subagent/thread_spawn/depth")
        .and_then(|v| v.as_u64())?;
    u8::try_from(depth.max(1)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_codex_subagent_names_and_depth() {
        assert_eq!(
            format_codex_subagent_name("Tesla", "security-check", "/root/security_created_at"),
            "Tesla (security-check)"
        );
        assert_eq!(
            format_codex_subagent_name("Bohr", "default", "/root/review_hotkill_codegen"),
            "Bohr"
        );
        assert_eq!(
            format_codex_subagent_title("", "", "/root/review_hotkill_codegen").as_deref(),
            Some("review_hotkill_codegen")
        );
        let src = r#"{"subagent":{"thread_spawn":{"parent_thread_id":"p1","depth":2,"agent_nickname":"Bohr"}}}"#;
        assert_eq!(parse_depth_from_source(src), Some(2));
    }
}
