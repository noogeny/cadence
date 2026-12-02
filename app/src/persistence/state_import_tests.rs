use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::{fs, thread};

use diesel::connection::SimpleConnection;
use diesel::sqlite::SqliteConnection;
use diesel::{Connection, QueryableByName, RunQueryDsl};
use diesel_migrations::MigrationHarness;
use tempfile::{TempDir, tempdir};

use super::{StateImportError, StateImportOutcome, import_state_backup};

struct Fixture {
    directory: TempDir,
    source: PathBuf,
    target: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let exports = root.join("exports ?#% 中文");
        let state = root.join("state ?#% 中文");
        fs::create_dir(&exports).unwrap();
        fs::create_dir(&state).unwrap();
        let source = exports.join("export.sqlite");
        let target = state.join("warp.sqlite");
        let mut conn = SqliteConnection::establish(source.to_str().unwrap()).unwrap();
        conn.run_pending_migrations(persistence::MIGRATIONS)
            .unwrap();
        conn.batch_execute(
            "INSERT INTO windows (id, active_tab_index) VALUES (1, 0);
             INSERT INTO tabs (id, window_id, custom_title) VALUES (1, 1, '保留的会话');
             INSERT INTO commands (command, pwd) VALUES ('printf backup', '/exported/project');
             CREATE TABLE backup_payload (id INTEGER PRIMARY KEY, payload BLOB NOT NULL);
             INSERT INTO backup_payload VALUES (1, X'0001FF8042');",
        )
        .unwrap();
        drop(conn);
        Self {
            directory,
            source,
            target,
        }
    }

    fn connection(&self) -> SqliteConnection {
        SqliteConnection::establish(self.source.to_str().unwrap()).unwrap()
    }

    fn root(&self) -> PathBuf {
        self.directory.path().canonicalize().unwrap()
    }

    fn assert_rejected(&self, predicate: impl FnOnce(&StateImportError) -> bool) {
        let before = fs::read(&self.source).unwrap();
        let source_entries = entries(self.source.parent().unwrap());
        let target_entries = entries(self.target.parent().unwrap());
        let error = import_state_backup(&self.source, &self.target).unwrap_err();
        assert!(predicate(&error), "unexpected error: {error:?}");
        assert!(!self.target.try_exists().unwrap());
        assert_eq!(fs::read(&self.source).unwrap(), before);
        assert_eq!(entries(self.source.parent().unwrap()), source_entries);
        assert_eq!(entries(self.target.parent().unwrap()), target_entries);
    }
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    let mut entries = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    entries.sort();
    entries
}

#[derive(QueryableByName)]
struct Payload {
    #[diesel(sql_type = diesel::sql_types::Binary)]
    payload: Vec<u8>,
}

#[test]
fn imports_exact_backup_bytes_and_sqlite_contents_without_side_effects() {
    let fixture = Fixture::new();
    let original = fs::read(&fixture.source).unwrap();
    let source_entries = entries(fixture.source.parent().unwrap());
    let outcome = import_state_backup(&fixture.source, &fixture.target).unwrap();
    let StateImportOutcome::Imported(report) = outcome else {
        panic!("expected a new import");
    };
    assert_eq!(report.bytes_copied, original.len() as u64);
    assert!(report.recorded_migrations > 0);
    assert!(report.temporary_cleanup_error.is_none());
    #[cfg(unix)]
    assert!(report.directory_sync_error.is_none());
    assert_eq!(fs::read(&fixture.source).unwrap(), original);
    assert_eq!(fs::read(&fixture.target).unwrap(), original);
    assert_eq!(entries(fixture.source.parent().unwrap()), source_entries);
    assert_eq!(
        entries(fixture.target.parent().unwrap()),
        vec![fixture.target.clone()]
    );

    let mut conn = SqliteConnection::establish(fixture.target.to_str().unwrap()).unwrap();
    let payload = diesel::sql_query("SELECT payload FROM backup_payload WHERE id = 1")
        .get_result::<Payload>(&mut conn)
        .unwrap();
    assert_eq!(payload.payload, [0, 1, 255, 128, 66]);
}

#[test]
fn preserves_an_existing_target_without_comparing_or_opening_the_source() {
    let fixture = Fixture::new();
    let existing = b"existing user state";
    fs::write(&fixture.target, existing).unwrap();
    let source_before = fs::read(&fixture.source).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::TargetExists
    ));
    assert!(matches!(
        import_state_backup(
            &fixture.source.with_file_name("missing.sqlite"),
            &fixture.target
        )
        .unwrap(),
        StateImportOutcome::TargetExists
    ));
    assert_eq!(fs::read(&fixture.target).unwrap(), existing);
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert_eq!(
        entries(fixture.target.parent().unwrap()),
        vec![fixture.target.clone()]
    );
}

#[test]
fn repeated_import_reports_target_exists_even_for_a_different_backup() {
    let fixture = Fixture::new();
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::Imported(_)
    ));
    let imported = fs::read(&fixture.target).unwrap();
    let mut conn = fixture.connection();
    conn.batch_execute("UPDATE backup_payload SET payload = X'ABCDEF' WHERE id = 1")
        .unwrap();
    drop(conn);
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::TargetExists
    ));
    assert_eq!(fs::read(&fixture.target).unwrap(), imported);
}

#[test]
fn rejects_empty_non_sqlite_and_truncated_backups_and_cleans_only_its_temp() {
    for kind in ["empty", "non_sqlite", "truncated"] {
        let fixture = Fixture::new();
        let original = fs::read(&fixture.source).unwrap();
        let damaged = match kind {
            "empty" => Vec::new(),
            "non_sqlite" => b"this is not a SQLite database".to_vec(),
            "truncated" => original[..original.len() / 2].to_vec(),
            _ => unreachable!(),
        };
        fs::write(&fixture.source, damaged).unwrap();
        let unrelated = fixture
            .target
            .with_file_name(".cadence-state-import-unrelated");
        fs::write(&unrelated, b"must survive failed import").unwrap();
        fixture.assert_rejected(|error| matches!(error, StateImportError::InvalidBackup(_)));
        assert_eq!(fs::read(unrelated).unwrap(), b"must survive failed import");
    }
}

#[test]
fn rejects_source_sidecars_including_empty_files() {
    for suffix in ["-wal", "-shm", "-journal"] {
        let fixture = Fixture::new();
        let sidecar = fixture
            .source
            .with_file_name(format!("export.sqlite{suffix}"));
        fs::write(&sidecar, b"").unwrap();
        fixture.assert_rejected(
            |error| matches!(error, StateImportError::SidecarExists(path) if path == &sidecar),
        );
        assert_eq!(fs::read(sidecar).unwrap(), b"");
    }
}

#[test]
fn rejects_a_live_wal_database_without_checkpointing_or_changing_it() {
    let fixture = Fixture::new();
    let mut conn = fixture.connection();
    conn.batch_execute(
        "PRAGMA journal_mode = WAL;
         PRAGMA wal_autocheckpoint = 0;
         UPDATE backup_payload SET payload = X'112233' WHERE id = 1;",
    )
    .unwrap();
    let wal = fixture.source.with_file_name("export.sqlite-wal");
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    fixture.assert_rejected(|error| matches!(error, StateImportError::SidecarExists(_)));
    assert_eq!(fs::read(wal).unwrap(), wal_before);
    drop(conn);
}

#[test]
fn rejects_a_detached_wal_main_file_even_if_its_integrity_check_would_pass() {
    let fixture = Fixture::new();
    let mut conn = fixture.connection();
    conn.batch_execute(
        "PRAGMA journal_mode = WAL;
         PRAGMA wal_autocheckpoint = 0;
         UPDATE backup_payload SET payload = X'112233' WHERE id = 1;",
    )
    .unwrap();
    let detached = fixture.root().join("detached.sqlite");
    fs::copy(&fixture.source, &detached).unwrap();
    let before = fs::read(&detached).unwrap();
    assert_eq!(before[18], 2);
    assert!(matches!(
        import_state_backup(&detached, &fixture.target),
        Err(StateImportError::InvalidBackup(_))
    ));
    assert_eq!(fs::read(detached).unwrap(), before);
    assert!(entries(fixture.target.parent().unwrap()).is_empty());
    drop(conn);
}

#[test]
fn rejects_orphan_target_sidecars_without_adopting_or_removing_them() {
    for suffix in ["-wal", "-shm", "-journal"] {
        let fixture = Fixture::new();
        let sidecar = fixture
            .target
            .with_file_name(format!("warp.sqlite{suffix}"));
        fs::write(&sidecar, b"existing target journal").unwrap();
        fixture.assert_rejected(
            |error| matches!(error, StateImportError::SidecarExists(path) if path == &sidecar),
        );
        assert_eq!(fs::read(sidecar).unwrap(), b"existing target journal");
    }
}

#[test]
fn rejects_missing_state_tables_columns_and_migration_history() {
    for damage in [
        "DROP TABLE commands",
        "ALTER TABLE commands DROP COLUMN command",
        "DROP TABLE __diesel_schema_migrations",
    ] {
        let fixture = Fixture::new();
        let mut conn = fixture.connection();
        conn.batch_execute(damage).unwrap();
        drop(conn);
        fixture.assert_rejected(|error| matches!(error, StateImportError::InvalidBackup(_)));
    }
}

#[test]
fn rejects_unknown_empty_and_non_contiguous_migration_history() {
    for damage in [
        "INSERT INTO __diesel_schema_migrations (version) VALUES ('20991231235959')",
        "DELETE FROM __diesel_schema_migrations",
        "DELETE FROM __diesel_schema_migrations WHERE version =
         (SELECT MIN(version) FROM __diesel_schema_migrations)",
    ] {
        let fixture = Fixture::new();
        let mut conn = fixture.connection();
        conn.batch_execute(damage).unwrap();
        drop(conn);
        fixture.assert_rejected(|error| matches!(error, StateImportError::InvalidBackup(_)));
    }
}

#[test]
fn accepts_a_known_older_schema_without_running_migrations_on_the_backup() {
    let fixture = Fixture::new();
    let mut conn = fixture.connection();
    conn.revert_last_migration(persistence::MIGRATIONS).unwrap();
    let recorded = conn.applied_migrations().unwrap().len();
    drop(conn);
    let before = fs::read(&fixture.source).unwrap();
    let StateImportOutcome::Imported(report) =
        import_state_backup(&fixture.source, &fixture.target).unwrap()
    else {
        panic!("expected a new import");
    };
    assert_eq!(report.recorded_migrations, recorded);
    assert_eq!(fs::read(&fixture.target).unwrap(), before);
    assert_eq!(fs::read(&fixture.source).unwrap(), before);
}

#[test]
fn rejects_foreign_key_violations_in_an_otherwise_valid_sqlite_file() {
    let fixture = Fixture::new();
    let mut conn = fixture.connection();
    conn.batch_execute(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO tabs (id, window_id) VALUES (2, 999999);",
    )
    .unwrap();
    drop(conn);
    fixture.assert_rejected(|error| matches!(error, StateImportError::InvalidBackup(_)));
}

#[test]
fn can_retry_after_validation_failure_without_leftover_temp_files() {
    let fixture = Fixture::new();
    let valid = fs::read(&fixture.source).unwrap();
    fs::write(&fixture.source, b"invalid fixture").unwrap();
    fixture.assert_rejected(|error| matches!(error, StateImportError::InvalidBackup(_)));
    fs::write(&fixture.source, &valid).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::Imported(_)
    ));
    assert_eq!(fs::read(&fixture.target).unwrap(), valid);
    assert_eq!(
        entries(fixture.target.parent().unwrap()),
        vec![fixture.target.clone()]
    );
}

#[test]
fn concurrent_imports_publish_once_and_leave_no_temporary_files() {
    let fixture = Fixture::new();
    let original = fs::read(&fixture.source).unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let workers = (0..2)
        .map(|_| {
            let source = fixture.source.clone();
            let target = fixture.target.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                import_state_backup(&source, &target).unwrap()
            })
        })
        .collect::<Vec<_>>();
    let outcomes = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        outcomes
            .iter()
            .filter(|result| matches!(result, StateImportOutcome::Imported(_)))
            .count(),
        1
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|result| matches!(result, StateImportOutcome::TargetExists))
            .count(),
        1
    );
    assert_eq!(fs::read(&fixture.target).unwrap(), original);
    assert_eq!(fs::read(&fixture.source).unwrap(), original);
    assert_eq!(
        entries(fixture.target.parent().unwrap()),
        vec![fixture.target.clone()]
    );
}

#[test]
fn rejects_missing_sources_and_directories_without_creating_a_target() {
    let fixture = Fixture::new();
    assert!(matches!(
        import_state_backup(
            &fixture.source.with_file_name("absent.sqlite"),
            &fixture.target
        ),
        Err(StateImportError::Io(_))
    ));
    assert!(matches!(
        import_state_backup(fixture.source.parent().unwrap(), &fixture.target),
        Err(StateImportError::InvalidPath(_))
    ));
    assert!(entries(fixture.target.parent().unwrap()).is_empty());
}

#[test]
fn requires_an_existing_target_parent_and_does_not_create_directories() {
    let fixture = Fixture::new();
    let target = fixture.root().join("missing").join("warp.sqlite");
    let before = fs::read(&fixture.source).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &target),
        Err(StateImportError::Io(_))
    ));
    assert!(!target.parent().unwrap().try_exists().unwrap());
    assert_eq!(fs::read(&fixture.source).unwrap(), before);
}

#[test]
fn rejects_group_container_paths_lexically_before_any_filesystem_lookup() {
    let fixture = Fixture::new();
    let protected = fixture
        .root()
        .join("Group Containers")
        .join("export.sqlite");
    assert!(matches!(
        import_state_backup(&protected, &fixture.target),
        Err(StateImportError::InvalidPath(_))
    ));
    assert!(matches!(
        import_state_backup(&fixture.source, &protected),
        Err(StateImportError::InvalidPath(_))
    ));
    assert!(!protected.parent().unwrap().try_exists().unwrap());
    assert!(entries(fixture.target.parent().unwrap()).is_empty());
}

#[cfg(unix)]
#[test]
fn rejects_source_symlinks_and_parent_symlinks_and_preserves_a_target_symlink() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let source_link = fixture.root().join("source-link.sqlite");
    symlink(&fixture.source, &source_link).unwrap();
    assert!(matches!(
        import_state_backup(&source_link, &fixture.target),
        Err(StateImportError::InvalidPath(_))
    ));
    let parent_link = fixture.root().join("parent-link");
    symlink(fixture.target.parent().unwrap(), &parent_link).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &parent_link.join("warp.sqlite")),
        Err(StateImportError::InvalidPath(_))
    ));
    symlink("nonexistent-user-target", &fixture.target).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::TargetExists
    ));
    assert_eq!(
        fs::read_link(&fixture.target).unwrap(),
        Path::new("nonexistent-user-target")
    );
}

#[cfg(unix)]
#[test]
fn imports_read_only_sources_and_publishes_with_owner_only_permissions() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let fixture = Fixture::new();
    fs::set_permissions(&fixture.source, fs::Permissions::from_mode(0o400)).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::Imported(_)
    ));
    assert_eq!(fs::metadata(&fixture.source).unwrap().mode() & 0o777, 0o400);
    assert_eq!(fs::metadata(&fixture.target).unwrap().mode() & 0o777, 0o600);
}

#[test]
fn byte_verification_rejects_same_length_changes_truncation_and_append() {
    use std::fs::File;

    for changed in [b"abXd".as_slice(), b"abc".as_slice(), b"abcde".as_slice()] {
        let directory = tempdir().unwrap();
        let source = directory.path().join("source");
        let copied = directory.path().join("copy");
        fs::write(&source, b"abcd").unwrap();
        fs::write(&copied, b"abcd").unwrap();
        let mut input = File::open(&source).unwrap();
        fs::write(&source, changed).unwrap();
        let mut copy = File::open(copied).unwrap();
        assert!(matches!(
            super::verify_source_bytes(&mut input, &mut copy),
            Err(StateImportError::SourceChanged)
        ));
        assert_eq!(fs::read(&source).unwrap(), changed);
    }
}

#[cfg(unix)]
#[test]
fn trailing_separators_and_dots_do_not_follow_a_final_symlink() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let protected = fixture
        .root()
        .join("Group Containers")
        .join("missing.sqlite");
    let source_link = fixture.root().join("source-link");
    symlink(&protected, &source_link).unwrap();
    symlink(&protected, &fixture.target).unwrap();
    for suffix in ["/", "/.", "/./"] {
        let mut source = source_link.as_os_str().to_os_string();
        source.push(suffix);
        assert!(matches!(
            import_state_backup(
                Path::new(&source),
                &fixture.target.with_file_name("new.sqlite")
            ),
            Err(StateImportError::InvalidPath(_))
        ));
        let mut target = fixture.target.as_os_str().to_os_string();
        target.push(suffix);
        assert!(matches!(
            import_state_backup(&fixture.source, Path::new(&target)).unwrap(),
            StateImportOutcome::TargetExists
        ));
    }
    assert_eq!(fs::read_link(&fixture.target).unwrap(), protected);
    assert!(!protected.parent().unwrap().try_exists().unwrap());
}

#[test]
fn rejects_missing_or_changed_required_indexes_triggers_and_constraints() {
    for damage in [
        "DROP TRIGGER update_last_modified_at_for_agent_conversations",
        "DROP INDEX ux_ai_queries_exchange_id",
        "DROP INDEX ux_ai_queries_exchange_id;
         CREATE INDEX ux_ai_queries_exchange_id ON ai_queries(exchange_id)",
        "DROP TABLE panels;
         CREATE TABLE panels (
             id INTEGER PRIMARY KEY NOT NULL, tab_id INTEGER NOT NULL UNIQUE,
             left_panel TEXT, right_panel TEXT
         )",
    ] {
        let fixture = Fixture::new();
        let mut conn = fixture.connection();
        conn.batch_execute(damage).unwrap();
        drop(conn);
        fixture.assert_rejected(|error| matches!(error, StateImportError::InvalidBackup(_)));
    }
}

#[test]
fn accepts_cosmetic_sql_changes_without_changing_the_imported_backup() {
    let fixture = Fixture::new();
    let mut conn = fixture.connection();
    conn.batch_execute(
        "DROP TRIGGER update_last_modified_at_for_agent_conversations;
         create trigger update_last_modified_at_for_agent_conversations after
         update on agent_conversations for each row
         when new.last_modified_at is old.last_modified_at begin
         /* Exported SQL can contain harmless formatting differences. */
         update agent_conversations set last_modified_at = current_timestamp
         where id = old.id; end;",
    )
    .unwrap();
    drop(conn);
    let original = fs::read(&fixture.source).unwrap();
    assert!(matches!(
        import_state_backup(&fixture.source, &fixture.target).unwrap(),
        StateImportOutcome::Imported(_)
    ));
    assert_eq!(fs::read(&fixture.source).unwrap(), original);
    assert_eq!(fs::read(&fixture.target).unwrap(), original);
}

#[test]
fn schema_sql_comparison_preserves_quoted_values_and_comment_markers() {
    assert_eq!(
        super::schema_sql_tokens("SELECT /* comment */ 'a  b--c', \"quoted name\" -- end\n"),
        vec!["SELECT", "'a  b--c'", ",", "\"quoted name\""]
    );
    assert_ne!(
        super::schema_sql_tokens("SELECT 'a  b'"),
        super::schema_sql_tokens("SELECT 'a b'")
    );
    assert_eq!(
        super::schema_sql_tokens("select 'it''s --/* literal */', [a b], `c d`"),
        vec![
            "SELECT",
            "'it''s --/* literal */'",
            ",",
            "[a b]",
            ",",
            "`c d`"
        ]
    );
}

#[test]
fn publisher_refuses_a_collision_created_after_backup_validation() {
    let fixture = Fixture::new();
    let before = fs::read(&fixture.source).unwrap();
    let metadata = fs::symlink_metadata(&fixture.source).unwrap();
    let mut temporary = tempfile::NamedTempFile::new_in(fixture.target.parent().unwrap()).unwrap();
    super::prepare_backup(&fixture.source, &metadata, &mut temporary).unwrap();
    fs::write(&fixture.target, b"concurrent winner").unwrap();
    assert!(!super::publish_backup(&temporary, &fixture.target).unwrap());
    assert_eq!(fs::read(&fixture.target).unwrap(), b"concurrent winner");
    assert_eq!(fs::read(&fixture.source).unwrap(), before);
    temporary.close().unwrap();
    assert_eq!(
        entries(fixture.target.parent().unwrap()),
        vec![fixture.target.clone()]
    );
}
