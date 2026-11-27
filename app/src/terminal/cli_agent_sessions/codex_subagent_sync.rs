use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;

use chrono::{DateTime, TimeZone, Utc};

use super::CLIAgentSubagent;

/// Finds the latest Codex state SQLite database under `~/.codex/state_*.sqlite`
/// (preferring the highest numeric suffix, e.g. `state_5.sqlite`).
pub fn latest_codex_state_db_path() -> Option<PathBuf> {
    let codex_home = std::env::var("CODEX_HOME")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))?;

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

/// Queries Codex subagents for an active Codex terminal session (strictly read-only).
///
/// Uses `session_id` as `parent_thread_id` when available; otherwise resolves the most
/// recently updated top-level Codex thread matching `cwd`.
pub fn scan_subagents(
    cwd: Option<&str>,
    session_id: Option<&str>,
    limit: i32,
) -> Vec<CLIAgentSubagent> {
    let Some(db_path) = latest_codex_state_db_path() else {
        return Vec::new();
    };
    query_codex_subagents(&db_path, cwd, session_id, limit)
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
) -> Option<String> {
    if let Some(sid) = session_id.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(sid.to_owned());
    }

    let target_cwd = normalize_cwd(cwd?);
    let c_cwd = CString::new(target_cwd).ok()?;
    let sql = CString::new(
        "SELECT id FROM threads \
         WHERE rtrim(cwd, '/') = ?1 \
           AND source NOT LIKE '{\"subagent\"%' \
           AND COALESCE(archived, 0) = 0 \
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
        if libsqlite3_sys::sqlite3_step(stmt.0) == libsqlite3_sys::SQLITE_ROW {
            let id = column_text(stmt.0, 0);
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    None
}

/// Pure SQLite query for Codex subagents spawned by a parent thread.
pub fn query_codex_subagents(
    db_path: &Path,
    cwd: Option<&str>,
    session_id: Option<&str>,
    limit: i32,
) -> Vec<CLIAgentSubagent> {
    let Some(db) = open_readonly_db(db_path) else {
        return Vec::new();
    };
    let Some(parent_id) = resolve_parent_thread_id(db.0, cwd, session_id) else {
        return Vec::new();
    };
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
        libsqlite3_sys::sqlite3_prepare_v2(db.0, sql.as_ptr(), -1, &mut raw_stmt, ptr::null_mut())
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
