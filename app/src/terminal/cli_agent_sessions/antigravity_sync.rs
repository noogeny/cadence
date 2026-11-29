use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;

use chrono::{DateTime, Duration as ChronoDuration, NaiveDateTime, Utc};

/// Snapshot of a single child subagent spawned by an Antigravity (`agy`) conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntigravitySubagentSummary {
    pub conversation_id: String,
    pub name: String,
    pub title: Option<String>,
    pub is_running: bool,
    pub depth: u8,
    pub last_modified_utc: Option<DateTime<Utc>>,
}

/// Snapshot of a single Antigravity (`agy`) conversation read from
/// `~/.gemini/antigravity-cli/conversation_summaries.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntigravityConversationSummary {
    pub conversation_id: String,
    pub title: String,
    pub is_running: bool,
    pub last_modified_utc: Option<DateTime<Utc>>,
    pub workspace_paths: Vec<String>,
    pub subagents: Vec<AntigravitySubagentSummary>,
}

/// Returns the default local path to Antigravity CLI's SQLite summary database.
pub fn default_summaries_db_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("ANTIGRAVITY_CLI_DATA_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("conversation_summaries.db"));
        }
    }
    dirs::home_dir().map(|home| {
        home.join(".gemini")
            .join("antigravity-cli")
            .join("conversation_summaries.db")
    })
}

/// Finds the best matching local Antigravity conversation (and its child subagents) for a terminal session.
pub fn find_matching_conversation(
    cwd: Option<&str>,
    bound_conversation_id: Option<&str>,
    claimed_conversation_ids: &HashSet<String>,
    session_started_at: DateTime<Utc>,
) -> Option<AntigravityConversationSummary> {
    let db_path = default_summaries_db_path()?;
    let rows = query_recent_conversations(&db_path, 40)?;
    let mut matched = select_matching_conversation(
        &rows,
        cwd,
        bound_conversation_id,
        claimed_conversation_ids,
        session_started_at,
    )?;
    matched.subagents = query_child_conversations(&db_path, &matched.conversation_id, 12);
    Some(matched)
}

/// Pure selection logic over queried Antigravity conversation rows.
pub fn select_matching_conversation(
    rows: &[AntigravityConversationSummary],
    cwd: Option<&str>,
    bound_conversation_id: Option<&str>,
    claimed_conversation_ids: &HashSet<String>,
    session_started_at: DateTime<Utc>,
) -> Option<AntigravityConversationSummary> {
    // 1. Once a terminal tab has bound to a specific conversation_id, stay locked to it.
    if let Some(bound_id) = bound_conversation_id {
        if let Some(found) = rows.iter().find(|r| r.conversation_id == bound_id) {
            return Some(found.clone());
        }
    }

    let normalized_cwd = cwd.map(normalize_path_str);

    // 2. Otherwise match unclaimed conversations whose workspace matches this terminal's cwd.
    let mut matching: Vec<&AntigravityConversationSummary> = rows
        .iter()
        .filter(|row| !claimed_conversation_ids.contains(&row.conversation_id))
        .filter(|row| match normalized_cwd.as_deref() {
            Some(target) => row
                .workspace_paths
                .iter()
                .any(|ws| paths_match(ws, target)),
            None => true,
        })
        .collect();

    if matching.is_empty() {
        return None;
    }

    // Only bind an unbound terminal session to a conversation that was actively updated
    // at or after this terminal started `agy` (small 5s tolerance for clock/write skew).
    // Never steal old/closed historical conversations from the same directory when a brand-new
    // `agy` session has not yet submitted a prompt.
    let start_cutoff = session_started_at - ChronoDuration::seconds(5);
    matching.retain(|r| r.last_modified_utc.is_some_and(|ts| ts >= start_cutoff));
    if matching.is_empty() {
        return None;
    }

    // Prefer a currently running conversation in this workspace.
    if let Some(running) = matching.iter().find(|r| r.is_running) {
        return Some((*running).clone());
    }

    matching.first().map(|r| (*r).clone())
}

fn normalize_path_str(raw: &str) -> String {
    let stripped = raw.strip_prefix("file://").unwrap_or(raw);
    let decoded = percent_decode_basic(stripped);
    let trimmed = decoded.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn paths_match(workspace_path: &str, terminal_cwd: &str) -> bool {
    let ws = normalize_path_str(workspace_path);
    if ws == terminal_cwd {
        return true;
    }
    // Also match when terminal cwd is a subdirectory of the agy workspace (or vice versa).
    terminal_cwd
        .strip_prefix(&ws)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn percent_decode_basic(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_workspace_uris(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_default()
        .into_iter()
        .map(|uri| normalize_path_str(&uri))
        .collect()
}

fn parse_timestamp_utc(raw: &str) -> Option<DateTime<Utc>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Utc));
    }
    // SQLite Go/Cortex format: "2026-11-27 04:11:29.438941+00:00"
    let rfc_like = trimmed.replacen(' ', "T", 1);
    if let Ok(dt) = DateTime::parse_from_rfc3339(&rfc_like) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S%.f") {
        return Some(naive.and_utc());
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return Some(naive.and_utc());
    }
    None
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

/// Opens `db_path` strictly read-only and returns up to `limit` most recently modified
/// Antigravity conversation summaries.
pub fn query_recent_conversations(
    db_path: &Path,
    limit: i32,
) -> Option<Vec<AntigravityConversationSummary>> {
    if !db_path.is_file() {
        return None;
    }

    let c_path = CString::new(db_path.to_str()?).ok()?;
    let mut raw_db: *mut libsqlite3_sys::sqlite3 = ptr::null_mut();
    let open_flags = libsqlite3_sys::SQLITE_OPEN_READONLY | libsqlite3_sys::SQLITE_OPEN_NOMUTEX;
    let rc = unsafe {
        libsqlite3_sys::sqlite3_open_v2(c_path.as_ptr(), &mut raw_db, open_flags, ptr::null())
    };
    let db = SqliteDbGuard(raw_db);
    if rc != libsqlite3_sys::SQLITE_OK || db.0.is_null() {
        return None;
    }

    unsafe {
        libsqlite3_sys::sqlite3_busy_timeout(db.0, 100);
    }

    let sql = CString::new(
        "SELECT conversation_id, title, status, not_fully_idle, last_modified_time, workspace_uris \
         FROM conversation_summaries \
         WHERE COALESCE(parent_conversation_id, '') = '' AND COALESCE(nesting_depth, 0) = 0 \
         ORDER BY last_modified_time DESC \
         LIMIT ?",
    )
    .ok()?;

    let mut raw_stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
    let prep_rc = unsafe {
        libsqlite3_sys::sqlite3_prepare_v2(
            db.0,
            sql.as_ptr(),
            -1,
            &mut raw_stmt,
            ptr::null_mut(),
        )
    };
    let stmt = SqliteStmtGuard(raw_stmt);
    if prep_rc != libsqlite3_sys::SQLITE_OK || stmt.0.is_null() {
        return None;
    }

    unsafe {
        libsqlite3_sys::sqlite3_bind_int(stmt.0, 1, limit);
    }

    let mut results = Vec::new();
    loop {
        let step_rc = unsafe { libsqlite3_sys::sqlite3_step(stmt.0) };
        if step_rc == libsqlite3_sys::SQLITE_ROW {
            let conversation_id = unsafe { column_text(stmt.0, 0) };
            let title = unsafe { column_text(stmt.0, 1) };
            let status = unsafe { column_text(stmt.0, 2) };
            let not_fully_idle = unsafe { libsqlite3_sys::sqlite3_column_int(stmt.0, 3) };
            let last_modified_raw = unsafe { column_text(stmt.0, 4) };
            let workspace_uris_raw = unsafe { column_text(stmt.0, 5) };

            if conversation_id.is_empty() {
                continue;
            }

            let is_running = status == "CASCADE_RUN_STATUS_RUNNING" || not_fully_idle != 0;
            results.push(AntigravityConversationSummary {
                conversation_id,
                title: title.trim().to_owned(),
                is_running,
                last_modified_utc: parse_timestamp_utc(&last_modified_raw),
                workspace_paths: parse_workspace_uris(&workspace_uris_raw),
                subagents: Vec::new(),
            });
        } else {
            break;
        }
    }

    Some(results)
}

/// Queries child/subagent conversations spawned by `parent_conversation_id`,
/// strictly read-only, sorted by running-first then most recently modified.
pub fn query_child_conversations(
    db_path: &Path,
    parent_conversation_id: &str,
    limit: i32,
) -> Vec<AntigravitySubagentSummary> {
    if !db_path.is_file() || parent_conversation_id.is_empty() {
        return Vec::new();
    }

    let Some(c_path) = db_path.to_str().and_then(|s| CString::new(s).ok()) else {
        return Vec::new();
    };
    let Some(c_parent) = CString::new(parent_conversation_id).ok() else {
        return Vec::new();
    };

    let mut raw_db: *mut libsqlite3_sys::sqlite3 = ptr::null_mut();
    let open_flags = libsqlite3_sys::SQLITE_OPEN_READONLY | libsqlite3_sys::SQLITE_OPEN_NOMUTEX;
    let rc = unsafe {
        libsqlite3_sys::sqlite3_open_v2(c_path.as_ptr(), &mut raw_db, open_flags, ptr::null())
    };
    let db = SqliteDbGuard(raw_db);
    if rc != libsqlite3_sys::SQLITE_OK || db.0.is_null() {
        return Vec::new();
    }

    unsafe {
        libsqlite3_sys::sqlite3_busy_timeout(db.0, 100);
    }

    let Some(sql) = CString::new(
        "SELECT conversation_id, agent_name, title, preview, status, not_fully_idle, nesting_depth, last_modified_time \
         FROM conversation_summaries \
         WHERE parent_conversation_id = ?1 \
            OR conversation_id IN (SELECT conversation_id FROM conversation_parents WHERE parent_id = ?1) \
         ORDER BY (CASE WHEN status = 'CASCADE_RUN_STATUS_RUNNING' OR not_fully_idle != 0 THEN 0 ELSE 1 END), \
                  last_modified_time DESC \
         LIMIT ?2",
    )
    .ok() else {
        return Vec::new();
    };

    let mut raw_stmt: *mut libsqlite3_sys::sqlite3_stmt = ptr::null_mut();
    let prep_rc = unsafe {
        libsqlite3_sys::sqlite3_prepare_v2(
            db.0,
            sql.as_ptr(),
            -1,
            &mut raw_stmt,
            ptr::null_mut(),
        )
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
        if step_rc == libsqlite3_sys::SQLITE_ROW {
            let conversation_id = unsafe { column_text(stmt.0, 0) };
            if conversation_id.is_empty() {
                continue;
            }
            let agent_name = unsafe { column_text(stmt.0, 1) };
            let title_raw = unsafe { column_text(stmt.0, 2) };
            let preview_raw = unsafe { column_text(stmt.0, 3) };
            let status = unsafe { column_text(stmt.0, 4) };
            let not_fully_idle = unsafe { libsqlite3_sys::sqlite3_column_int(stmt.0, 5) };
            let depth_raw = unsafe { libsqlite3_sys::sqlite3_column_int(stmt.0, 6) };
            let last_modified_raw = unsafe { column_text(stmt.0, 7) };

            let name = {
                let trimmed = agent_name.trim();
                if trimmed.is_empty() {
                    "subagent".to_owned()
                } else {
                    trimmed.to_owned()
                }
            };
            let title = {
                let t = title_raw.trim();
                if !t.is_empty() {
                    Some(t.to_owned())
                } else {
                    let p = preview_raw.trim();
                    (!p.is_empty()).then(|| p.to_owned())
                }
            };
            let is_running = status == "CASCADE_RUN_STATUS_RUNNING" || not_fully_idle != 0;
            let depth = u8::try_from(depth_raw.max(1)).unwrap_or(1);

            results.push(AntigravitySubagentSummary {
                conversation_id,
                name,
                title,
                is_running,
                depth,
                last_modified_utc: parse_timestamp_utc(&last_modified_raw),
            });
        } else {
            break;
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_row(
        id: &str,
        title: &str,
        ws: &str,
        is_running: bool,
        ts: &str,
    ) -> AntigravityConversationSummary {
        AntigravityConversationSummary {
            conversation_id: id.to_owned(),
            title: title.to_owned(),
            is_running,
            last_modified_utc: parse_timestamp_utc(ts),
            workspace_paths: vec![normalize_path_str(ws)],
            subagents: Vec::new(),
        }
    }

    #[test]
    fn selects_running_conversation_matching_cwd_and_respects_claimed_ids() {
        let now = parse_timestamp_utc("2026-11-27 04:12:00+00:00").unwrap();
        let rows = vec![
            sample_row(
                "conv-1",
                "Workflow Execution Failure Debugging",
                "file:///Users/dev/repo-a",
                true,
                "2026-11-27 04:11:29.438941+00:00",
            ),
            sample_row(
                "conv-2",
                "生成转岗面试题飞书文档",
                "file:///Users/dev/repo-b",
                false,
                "2026-11-27 04:10:00+00:00",
            ),
            sample_row(
                "conv-3",
                "Second Session in Repo A",
                "file:///Users/dev/repo-a",
                true,
                "2026-11-27 04:09:00+00:00",
            ),
        ];

        // First tab started before conv-1/conv-3 updated gets conv-1
        let started_before = parse_timestamp_utc("2026-11-27 04:08:00+00:00").unwrap();
        let m1 = select_matching_conversation(
            &rows,
            Some("/Users/dev/repo-a"),
            None,
            &HashSet::new(),
            started_before,
        )
        .unwrap();
        assert_eq!(m1.conversation_id, "conv-1");
        assert_eq!(m1.title, "Workflow Execution Failure Debugging");

        // Second tab in repo-a skips claimed conv-1 and gets conv-3
        let claimed = HashSet::from(["conv-1".to_owned()]);
        let m2 = select_matching_conversation(
            &rows,
            Some("/Users/dev/repo-a"),
            None,
            &claimed,
            started_before,
        )
        .unwrap();
        assert_eq!(m2.conversation_id, "conv-3");

        // A brand-new tab started AFTER historical conversations must NOT steal old sessions
        let fresh_start = parse_timestamp_utc("2026-11-27 05:00:00+00:00").unwrap();
        assert!(
            select_matching_conversation(
                &rows,
                Some("/Users/dev/repo-b"),
                None,
                &HashSet::new(),
                fresh_start,
            )
            .is_none()
        );

        // Bound tab stays locked to conv-2 even if another row is newer
        let m3 = select_matching_conversation(
            &rows,
            Some("/Users/dev/repo-a"),
            Some("conv-2"),
            &claimed,
            now,
        )
        .unwrap();
        assert_eq!(m3.conversation_id, "conv-2");
    }

    #[test]
    fn parses_go_sqlite_timestamps_and_file_uris() {
        assert!(parse_timestamp_utc("2026-11-27 04:11:29.438941+00:00").is_some());
        assert_eq!(
            parse_workspace_uris(r#"["file:///Users/dev/my%20repo/"]"#),
            vec!["/Users/dev/my repo".to_owned()]
        );
    }
}
