//! Imports explicitly exported, standalone state backups without discovering application paths.

use std::fmt;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use diesel::connection::SimpleConnection;
use diesel::migration::{MigrationConnection, MigrationSource};
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use diesel::sqlite::{Sqlite, SqliteConnection};
use diesel::{Connection, QueryableByName, RunQueryDsl};
use diesel_migrations::MigrationHarness;
use tempfile::{Builder, NamedTempFile};

/// Result of importing an explicitly exported state backup.
#[derive(Debug)]
pub enum StateImportOutcome {
    Imported(StateImportReport),
    /// An existing target is never opened, compared with the backup, or replaced.
    TargetExists,
}

/// Publication details, including errors that occur after the target becomes visible.
#[derive(Debug)]
pub struct StateImportReport {
    pub bytes_copied: u64,
    /// Number of migrations already recorded in the exported backup.
    pub recorded_migrations: usize,
    /// Publication succeeded, but removing the importer's temporary link failed.
    pub temporary_cleanup_error: Option<io::Error>,
    /// Publication succeeded, but directory durability could not be confirmed.
    pub directory_sync_error: Option<io::Error>,
}

#[derive(Debug)]
pub enum StateImportError {
    Io(io::Error),
    InvalidPath(&'static str),
    SidecarExists(PathBuf),
    SourceChanged,
    InvalidBackup(String),
    CleanupFailed {
        error: io::Error,
        original: Option<Box<StateImportError>>,
    },
}

impl fmt::Display for StateImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "state import I/O failed: {error}"),
            Self::InvalidPath(reason) => write!(formatter, "invalid state import path: {reason}"),
            Self::SidecarExists(path) => {
                write!(
                    formatter,
                    "standalone backup required; sidecar exists: {}",
                    path.display()
                )
            }
            Self::SourceChanged => write!(formatter, "exported backup changed during import"),
            Self::InvalidBackup(reason) => write!(formatter, "invalid state backup: {reason}"),
            Self::CleanupFailed { error, original } => {
                if let Some(original) = original {
                    write!(
                        formatter,
                        "{original}; temporary file cleanup also failed: {error}"
                    )
                } else {
                    write!(
                        formatter,
                        "target exists; temporary file cleanup failed: {error}"
                    )
                }
            }
        }
    }
}

impl std::error::Error for StateImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) | Self::CleanupFailed { error, .. } => Some(error),
            Self::InvalidPath(_)
            | Self::SidecarExists(_)
            | Self::SourceChanged
            | Self::InvalidBackup(_) => None,
        }
    }
}

impl From<io::Error> for StateImportError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<diesel::result::Error> for StateImportError {
    fn from(error: diesel::result::Error) -> Self {
        Self::InvalidBackup(error.to_string())
    }
}

/// Copies an explicitly exported SQLite file to a new database file in an existing state directory.
///
/// Both paths must be in stable, trusted directories without symlink components or `..`. The
/// exporter must have finished and the target app must be stopped. Group Container paths are
/// rejected before filesystem access. No directories are created and SQLite only opens the private
/// copy. WAL-mode files and any source/target WAL, SHM or journal sidecar are conservatively rejected.
///
/// Known, contiguous migration histories with the core state tables are supported. Schema validation
/// checks recorded table, index and trigger definitions, allowing SQL whitespace and keyword case
/// differences. It does not migrate the copied bytes; pending migrations belong to initialization.
/// A published target is reported as `Imported` even if subsequent cleanup or directory fsync fails.
pub fn import_state_backup(
    source: &Path,
    target: &Path,
) -> Result<StateImportOutcome, StateImportError> {
    let source = absolute_file_path(source)?;
    let target = absolute_file_path(target)?;
    check_parent_directories(&target)?;
    if entry_exists(&target)? {
        return Ok(StateImportOutcome::TargetExists);
    }
    reject_sidecars(&target)?;
    check_parent_directories(&source)?;
    let metadata = regular_file_metadata(&source)?;
    reject_sidecars(&source)?;

    let parent = target
        .parent()
        .ok_or(StateImportError::InvalidPath("missing target parent"))?;
    let mut temporary = Builder::new()
        .prefix(".cadence-state-import-")
        .tempfile_in(parent)?;
    let result = (|| {
        let (bytes_copied, recorded_migrations) =
            prepare_backup(&source, &metadata, &mut temporary)?;
        check_parent_directories(&target)?;
        if entry_exists(&target)? {
            return Ok(StateImportOutcome::TargetExists);
        }
        reject_sidecars(&target)?;
        if publish_backup(&temporary, &target)? {
            Ok(StateImportOutcome::Imported(StateImportReport {
                bytes_copied,
                recorded_migrations,
                temporary_cleanup_error: None,
                directory_sync_error: None,
            }))
        } else {
            Ok(StateImportOutcome::TargetExists)
        }
    })();
    let cleanup = temporary.close();
    match result {
        Ok(StateImportOutcome::Imported(mut report)) => {
            report.temporary_cleanup_error = cleanup.err();
            report.directory_sync_error = File::open(parent)
                .and_then(|directory| directory.sync_all())
                .err();
            Ok(StateImportOutcome::Imported(report))
        }
        Ok(StateImportOutcome::TargetExists) => match cleanup {
            Ok(()) => Ok(StateImportOutcome::TargetExists),
            Err(error) => Err(StateImportError::CleanupFailed {
                error,
                original: None,
            }),
        },
        Err(original) => match cleanup {
            Ok(()) => Err(original),
            Err(error) => Err(StateImportError::CleanupFailed {
                error,
                original: Some(Box::new(original)),
            }),
        },
    }
}

fn publish_backup(temporary: &NamedTempFile, target: &Path) -> Result<bool, StateImportError> {
    // A hard link publishes complete, synced bytes and atomically refuses an existing name.
    match fs::hard_link(temporary.path(), target) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn absolute_file_path(path: &Path) -> Result<PathBuf, StateImportError> {
    if path.as_os_str().is_empty() || path.file_name().is_none() {
        return Err(StateImportError::InvalidPath(
            "a database filename is required",
        ));
    }
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    for component in path.components() {
        match component {
            Component::ParentDir => return Err(StateImportError::InvalidPath("parent traversal")),
            Component::Normal(name)
                if name
                    .to_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case("Group Containers")) =>
            {
                return Err(StateImportError::InvalidPath(
                    "Group Container access is forbidden",
                ));
            }
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::Normal(_) => {}
        }
    }
    // Raw trailing separators or `/.` would make lstat follow a final symlink on Unix.
    Ok(path.components().collect())
}

fn check_parent_directories(path: &Path) -> Result<(), StateImportError> {
    let parent = path
        .parent()
        .ok_or(StateImportError::InvalidPath("missing parent"))?;
    let mut directory = PathBuf::new();
    for component in parent.components() {
        directory.push(component.as_os_str());
        if !fs::symlink_metadata(&directory)?.is_dir() {
            return Err(StateImportError::InvalidPath(
                "parent must be a directory, not a symlink",
            ));
        }
    }
    Ok(())
}

fn entry_exists(path: &Path) -> Result<bool, StateImportError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn reject_sidecars(path: &Path) -> Result<(), StateImportError> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        let sidecar = PathBuf::from(name);
        if entry_exists(&sidecar)? {
            return Err(StateImportError::SidecarExists(sidecar));
        }
    }
    Ok(())
}

fn regular_file_metadata(path: &Path) -> Result<Metadata, StateImportError> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(StateImportError::InvalidPath(
            "source must be a regular file, not a symlink",
        ));
    }
    Ok(metadata)
}

fn same_file(first: &Metadata, second: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        first.dev() == second.dev() && first.ino() == second.ino()
    }
    #[cfg(not(unix))]
    {
        first.is_file() && second.is_file()
    }
}

fn prepare_backup(
    source: &Path,
    metadata: &Metadata,
    temporary: &mut NamedTempFile,
) -> Result<(u64, usize), StateImportError> {
    let mut input = File::open(source)?;
    let opened = input.metadata()?;
    if !opened.is_file() || !same_file(metadata, &opened) {
        return Err(StateImportError::SourceChanged);
    }
    let copied = io::copy(
        &mut (&mut input).take(metadata.len()),
        temporary.as_file_mut(),
    )?;
    if copied != metadata.len() {
        return Err(StateImportError::SourceChanged);
    }
    temporary.as_file().sync_all()?;
    temporary.as_file_mut().seek(SeekFrom::Start(0))?;
    let mut header = [0; 100];
    if let Err(error) = temporary.as_file_mut().read_exact(&mut header) {
        return if error.kind() == io::ErrorKind::UnexpectedEof {
            Err(StateImportError::InvalidBackup(
                "missing SQLite header".into(),
            ))
        } else {
            Err(error.into())
        };
    }
    if &header[..16] != b"SQLite format 3\0" || header[18] != 1 || header[19] != 1 {
        return Err(StateImportError::InvalidBackup(
            "a standalone SQLite backup in rollback-journal format is required".into(),
        ));
    }
    let recorded_migrations = validate_backup(temporary.path())?;
    verify_source_bytes(&mut input, temporary.as_file_mut())?;
    check_parent_directories(source)?;
    if !same_file(metadata, &regular_file_metadata(source)?) {
        return Err(StateImportError::SourceChanged);
    }
    #[cfg(not(unix))]
    {
        let mut current = File::open(source)?;
        verify_source_bytes(&mut current, temporary.as_file_mut())?;
    }
    reject_sidecars(source)?;
    Ok((copied, recorded_migrations))
}

fn verify_source_bytes(input: &mut File, copy: &mut File) -> Result<(), StateImportError> {
    input.seek(SeekFrom::Start(0))?;
    copy.seek(SeekFrom::Start(0))?;
    let mut expected = [0; 64 * 1024];
    let mut actual = [0; 64 * 1024];
    loop {
        let count = copy.read(&mut expected)?;
        if count == 0 {
            break;
        }
        if let Err(error) = input.read_exact(&mut actual[..count]) {
            return if error.kind() == io::ErrorKind::UnexpectedEof {
                Err(StateImportError::SourceChanged)
            } else {
                Err(error.into())
            };
        }
        if actual[..count] != expected[..count] {
            return Err(StateImportError::SourceChanged);
        }
    }
    if input.read(&mut actual[..1])? != 0 {
        return Err(StateImportError::SourceChanged);
    }
    Ok(())
}

fn immutable_uri(path: &Path) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut uri = String::from("file:");
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            uri.push(char::from(HEX[usize::from(byte >> 4)]));
            uri.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    uri.push_str("?mode=ro&immutable=1");
    uri
}

#[derive(QueryableByName)]
struct IntegrityRow {
    #[diesel(sql_type = Text)]
    integrity_check: String,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

#[derive(QueryableByName)]
struct MigrationRow {
    #[diesel(sql_type = Text)]
    version: String,
}

#[derive(QueryableByName)]
struct TableRow {
    #[diesel(sql_type = Text)]
    name: String,
}

#[derive(QueryableByName)]
struct SchemaObjectRow {
    #[diesel(sql_type = Text)]
    object_type: String,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    definition: String,
}

impl SchemaObjectRow {
    fn matches(&self, other: &Self) -> bool {
        self.object_type == other.object_type
            && self.name == other.name
            && schema_sql_tokens(&self.definition) == schema_sql_tokens(&other.definition)
    }
}

fn schema_objects(
    conn: &mut SqliteConnection,
    table: &str,
) -> Result<Vec<SchemaObjectRow>, StateImportError> {
    Ok(diesel::sql_query(
        "SELECT type AS object_type, name, sql AS definition FROM sqlite_schema
         WHERE tbl_name = ? AND sql IS NOT NULL ORDER BY type, name",
    )
    .bind::<Text, _>(table)
    .load(conn)?)
}

fn schema_sql_tokens(sql: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = sql.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        if ch == '-' && chars.peek() == Some(&'-') {
            chars.next();
            for ch in chars.by_ref() {
                if ch == '\n' {
                    break;
                }
            }
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut previous = '\0';
            for ch in chars.by_ref() {
                if previous == '*' && ch == '/' {
                    break;
                }
                previous = ch;
            }
            continue;
        }
        let mut token = ch.to_string();
        if matches!(ch, '\'' | '"' | '`' | '[') {
            let closing = if ch == '[' { ']' } else { ch };
            while let Some(next) = chars.next() {
                token.push(next);
                if next == closing {
                    if closing != ']' && chars.next_if_eq(&closing).is_some() {
                        token.push(closing);
                    } else {
                        break;
                    }
                }
            }
        } else if ch.is_alphanumeric() || matches!(ch, '_' | '$') {
            while let Some(next) =
                chars.next_if(|ch| ch.is_alphanumeric() || matches!(*ch, '_' | '$'))
            {
                token.push(next);
            }
            token.make_ascii_uppercase();
        }
        tokens.push(token);
    }
    tokens
}

#[derive(Debug, PartialEq, Eq, QueryableByName)]
struct ColumnRow {
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    declared_type: String,
    #[diesel(sql_type = Integer)]
    required: i32,
    #[diesel(sql_type = Nullable<Text>)]
    default_value: Option<String>,
    #[diesel(sql_type = Integer)]
    primary_key: i32,
    #[diesel(sql_type = Integer)]
    hidden: i32,
}

fn table_columns(
    conn: &mut SqliteConnection,
    table: &str,
) -> Result<Vec<ColumnRow>, StateImportError> {
    Ok(diesel::sql_query(
        "SELECT name, type AS declared_type, \"notnull\" AS required,
                dflt_value AS default_value, pk AS primary_key, hidden
         FROM pragma_table_xinfo(?) ORDER BY cid",
    )
    .bind::<Text, _>(table)
    .load(conn)?)
}

fn tables(conn: &mut SqliteConnection) -> Result<Vec<TableRow>, StateImportError> {
    Ok(diesel::sql_query(
        "SELECT name FROM sqlite_schema
         WHERE type = 'table' AND name NOT GLOB 'sqlite_*' ORDER BY name",
    )
    .load(conn)?)
}

fn validate_backup(path: &Path) -> Result<usize, StateImportError> {
    let mut conn = SqliteConnection::establish(&immutable_uri(path))
        .map_err(|error| StateImportError::InvalidBackup(error.to_string()))?;
    conn.batch_execute("PRAGMA trusted_schema = OFF; PRAGMA query_only = ON;")?;
    let integrity = diesel::sql_query("PRAGMA integrity_check").load::<IntegrityRow>(&mut conn)?;
    if integrity.len() != 1 || integrity[0].integrity_check != "ok" {
        return Err(StateImportError::InvalidBackup(
            "SQLite integrity_check failed".into(),
        ));
    }
    let violations = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM (SELECT 1 FROM pragma_foreign_key_check LIMIT 1)",
    )
    .get_result::<CountRow>(&mut conn)?;
    if violations.count != 0 {
        return Err(StateImportError::InvalidBackup(
            "SQLite foreign_key_check failed".into(),
        ));
    }
    let recorded =
        diesel::sql_query("SELECT version FROM __diesel_schema_migrations ORDER BY version")
            .load::<MigrationRow>(&mut conn)?;
    let mut known = <_ as MigrationSource<Sqlite>>::migrations(&persistence::MIGRATIONS)
        .map_err(|error| StateImportError::InvalidBackup(error.to_string()))?;
    known.sort_by_key(|migration| migration.name().version().as_owned());
    if recorded.is_empty()
        || recorded.len() > known.len()
        || recorded
            .iter()
            .zip(&known)
            .any(|(recorded, known)| recorded.version != known.name().version().to_string())
    {
        return Err(StateImportError::InvalidBackup(
            "migration history must be a nonempty, contiguous prefix of known migrations".into(),
        ));
    }
    let mut reference = SqliteConnection::establish(":memory:")
        .map_err(|error| StateImportError::InvalidBackup(error.to_string()))?;
    reference.setup()?;
    reference
        .run_migrations(&known[..recorded.len()])
        .map_err(|error| StateImportError::InvalidBackup(error.to_string()))?;
    let expected = tables(&mut reference)?;
    let actual = tables(&mut conn)?;
    for required in [
        "app",
        "windows",
        "tabs",
        "pane_nodes",
        "pane_leaves",
        "terminal_panes",
        "blocks",
        "commands",
        "workspace_metadata",
    ] {
        if !expected.iter().any(|table| table.name == required) {
            return Err(StateImportError::InvalidBackup(
                "schema predates supported core state".into(),
            ));
        }
    }
    for table in expected {
        let actual_objects = schema_objects(&mut conn, &table.name)?;
        let expected_objects = schema_objects(&mut reference, &table.name)?;
        if !actual.iter().any(|actual| actual.name == table.name)
            || table_columns(&mut conn, &table.name)? != table_columns(&mut reference, &table.name)?
            || actual_objects.len() != expected_objects.len()
            || actual_objects
                .iter()
                .zip(&expected_objects)
                .any(|(actual, expected)| !actual.matches(expected))
        {
            return Err(StateImportError::InvalidBackup(format!(
                "table {} does not match its recorded migrations",
                table.name
            )));
        }
    }
    Ok(recorded.len())
}

#[cfg(test)]
#[path = "state_import_tests.rs"]
mod tests;
