mod glibc;

use std::time::Duration;

use anyhow::anyhow;
pub use glibc::{GlibcVersion, RemoteLibc};
use warp_core::channel::ChannelState;

/// State machine for the remote server install → launch → initialize flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteServerSetupState {
    /// Checking if the binary exists on remote.
    Checking,
    /// Uploading and installing the local worker for the first time on this host.
    Installing { progress_percent: Option<u8> },
    /// Replacing an existing install with a differently-versioned binary.
    /// Rendered as "Updating..." in the UI so the user understands this
    /// isn't a fresh install.
    Updating,
    /// Binary is launched, waiting for InitializeResponse.
    Initializing,
    /// Handshake complete. Ready.
    Ready,
    /// Something failed. Fall back to ControlMaster.
    Failed { error: String },
    /// Preinstall check classified the host as incompatible with the
    /// prebuilt remote-server binary. The controller treats this as a
    /// clean fall-back to the legacy ControlMaster-backed SSH flow,
    /// distinct from `Failed` (which is rendered as a real error).
    Unsupported { reason: UnsupportedReason },
}

impl RemoteServerSetupState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported { .. })
    }

    pub fn is_terminal(&self) -> bool {
        self.is_ready() || self.is_failed() || self.is_unsupported()
    }

    pub fn is_in_progress(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Installing { .. } | Self::Updating | Self::Initializing
        )
    }

    pub fn is_connecting(&self) -> bool {
        matches!(
            self,
            Self::Installing { .. } | Self::Updating | Self::Initializing
        )
    }
}

impl From<&crate::transport::Error> for RemoteServerSetupState {
    fn from(error: &crate::transport::Error) -> Self {
        if let Some(reason) = UnsupportedReason::from_transport_error(error) {
            Self::Unsupported { reason }
        } else {
            Self::Failed {
                error: error.to_string(),
            }
        }
    }
}

/// Outcome of [`crate::transport::RemoteTransport::run_preinstall_check`].
///
/// The script runs over the existing SSH socket before any install UI
/// surfaces and reports whether the host can run the prebuilt
/// remote-server binary. The Rust side is intentionally a thin parser
/// over the script's structured stdout (see `preinstall_check.sh`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreinstallCheckResult {
    pub status: PreinstallStatus,
    pub libc: RemoteLibc,
    /// Verbatim, trimmed script stdout. Forwarded to telemetry for
    /// diagnosing `Unknown` outcomes on exotic distros.
    pub raw: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreinstallStatus {
    Supported,
    Unsupported {
        reason: UnsupportedReason,
    },
    /// Probe ran but couldn't classify the host. Treated as supported
    /// (fail open) by [`PreinstallCheckResult::is_supported`] so we keep
    /// today's install-and-try behavior on hosts where the probe is
    /// unreliable.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnsupportedReason {
    GlibcTooOld {
        detected: GlibcVersion,
        required: GlibcVersion,
    },
    NonGlibc {
        name: String,
    },
    UnsupportedOs {
        os: String,
    },
    UnsupportedArch {
        arch: String,
    },
}

impl UnsupportedReason {
    pub fn from_transport_error(error: &crate::transport::Error) -> Option<Self> {
        match error {
            crate::transport::Error::UnsupportedOs { os } => {
                Some(Self::UnsupportedOs { os: os.clone() })
            }
            crate::transport::Error::UnsupportedArch { arch } => {
                Some(Self::UnsupportedArch { arch: arch.clone() })
            }
            crate::transport::Error::TimedOut
            | crate::transport::Error::ScriptFailed { .. }
            | crate::transport::Error::Other(_) => None,
        }
    }

    pub fn as_telemetry_reason(&self) -> &'static str {
        match self {
            Self::GlibcTooOld { .. } => "glibc_too_old",
            Self::NonGlibc { .. } => "non_glibc",
            Self::UnsupportedOs { .. } => "unsupported_os",
            Self::UnsupportedArch { .. } => "unsupported_arch",
        }
    }
}

impl PreinstallCheckResult {
    pub fn unsupported(reason: UnsupportedReason) -> Self {
        Self {
            status: PreinstallStatus::Unsupported { reason },
            libc: RemoteLibc::Unknown,
            raw: String::new(),
        }
    }
    /// Whether the host is supported. Both `Supported` and `Unknown`
    /// return true — only positive detection of an incompatible libc
    /// triggers the silent fall-back.
    pub fn is_supported(&self) -> bool {
        match self.status {
            PreinstallStatus::Supported | PreinstallStatus::Unknown => true,
            PreinstallStatus::Unsupported { .. } => false,
        }
    }

    /// Parses the structured `key=value` stdout emitted by
    /// `preinstall_check.sh`. Tolerates unknown keys and lines without
    /// `=` (forward-compatibility): future versions of the script can
    /// add new keys without coordinating a client release.
    pub fn parse(stdout: &str) -> Self {
        let mut status_str: Option<&str> = None;
        let mut reason_str: Option<&str> = None;
        let mut libc_family: Option<&str> = None;
        let mut libc_version: Option<&str> = None;
        let mut required_glibc: Option<&str> = None;

        for line in stdout.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "status" => status_str = Some(value.trim()),
                "reason" => reason_str = Some(value.trim()),
                "libc_family" => libc_family = Some(value.trim()),
                "libc_version" => libc_version = Some(value.trim()),
                "required_glibc" => required_glibc = Some(value.trim()),
                _ => {} // ignore unknown keys
            }
        }

        let libc = glibc::parse_libc(libc_family, libc_version);
        let status = parse_status(status_str, reason_str, &libc, required_glibc);

        Self {
            status,
            libc,
            raw: stdout.trim().to_string(),
        }
    }
}

fn parse_status(
    status: Option<&str>,
    reason: Option<&str>,
    libc: &RemoteLibc,
    required_glibc: Option<&str>,
) -> PreinstallStatus {
    match status {
        Some("supported") => PreinstallStatus::Supported,
        Some("unsupported") => match reason {
            Some("glibc_too_old") => {
                let detected = match libc {
                    RemoteLibc::Glibc(v) => Some(*v),
                    _ => None,
                };
                let required = required_glibc.and_then(GlibcVersion::parse);
                match (detected, required) {
                    (Some(detected), Some(required)) => PreinstallStatus::Unsupported {
                        reason: UnsupportedReason::GlibcTooOld { detected, required },
                    },
                    // The script said `unsupported` + `glibc_too_old` but we
                    // can't recover the numbers — fail open rather than
                    // surface a malformed reason.
                    _ => PreinstallStatus::Unknown,
                }
            }
            Some("non_glibc") => {
                let name = match libc {
                    RemoteLibc::NonGlibc { name } => name.clone(),
                    _ => "unknown".to_string(),
                };
                PreinstallStatus::Unsupported {
                    reason: UnsupportedReason::NonGlibc { name },
                }
            }
            _ => PreinstallStatus::Unknown,
        },
        // status=unknown, missing, or anything else → fail open.
        _ => PreinstallStatus::Unknown,
    }
}

/// The bundled preinstall check script. Loaded as a string so the SSH
/// transport can pipe it through the existing ControlMaster socket via
/// [`crate::ssh::run_ssh_script`].
///
/// The script is intentionally self-contained — the supported-glibc
/// floor is hardcoded inside the script (see `preinstall_check.sh`)
/// rather than templated from Rust.
pub const PREINSTALL_CHECK_SCRIPT: &str = include_str!("preinstall_check.sh");

/// Detected remote platform from `uname -sm` output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemotePlatform {
    pub os: RemoteOs,
    pub arch: RemoteArch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteOs {
    Linux,
    MacOs,
}

impl RemoteOs {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::MacOs => "macos",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteArch {
    X86_64,
    Aarch64,
}

impl RemoteArch {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "aarch64",
        }
    }
}

/// Parse `uname -sm` output into a `RemotePlatform`.
///
/// The expected format is `<os> <arch>`, e.g. `Linux x86_64` or `Darwin arm64`.
/// Takes the last line to skip any shell initialization output.
pub fn parse_uname_output(
    output: &str,
) -> std::result::Result<RemotePlatform, crate::transport::Error> {
    use crate::transport::Error;

    let line = output
        .lines()
        .last()
        .ok_or_else(|| Error::Other(anyhow!("empty uname output")))
        .map(str::trim)?;

    let mut parts = line.split_whitespace();
    let os_str = parts
        .next()
        .ok_or_else(|| Error::Other(anyhow!("missing OS in uname output: {line}")))?;
    let arch_str = parts
        .next()
        .ok_or_else(|| Error::Other(anyhow!("missing arch in uname output: {line}")))?;

    let os = match os_str {
        "Linux" => RemoteOs::Linux,
        "Darwin" => RemoteOs::MacOs,
        other => {
            return Err(Error::UnsupportedOs {
                os: other.to_string(),
            });
        }
    };

    let arch = match arch_str {
        "x86_64" | "amd64" => RemoteArch::X86_64,
        "aarch64" | "arm64" => RemoteArch::Aarch64,
        other => {
            return Err(Error::UnsupportedArch {
                arch: other.to_string(),
            });
        }
    };

    Ok(RemotePlatform { os, arch })
}

/// Returns the remote Cadence worker directory.
pub fn remote_server_dir() -> String {
    "~/.cadence/remote-server".to_owned()
}

/// Returns a short, deterministic directory name for a remote-server
/// identity key, used for the daemon socket and PID file paths.
///
/// Hashes the key to 8 hex chars so the socket path stays within the
/// `sun_path` limit across all channels.
pub fn remote_server_identity_dir_name(identity_key: &str) -> String {
    use std::hash::{Hash, Hasher};

    if identity_key.is_empty() {
        return "empty".to_string();
    }

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    identity_key.hash(&mut hasher);
    format!("{:016x}", hasher.finish())[..8].to_string()
}

/// Percent-encodes an identity key for use in filesystem paths.
///
/// Keeps ASCII alphanumeric characters plus `-` and `_`; percent-encodes
/// all other bytes.  Used by [`remote_server_daemon_data_dir`] for
/// persistent data that must not collide across identities.
fn percent_encode_identity_key(identity_key: &str) -> String {
    if identity_key.is_empty() {
        return "empty".to_string();
    }

    let mut encoded = String::with_capacity(identity_key.len());
    for byte in identity_key.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Returns the identity-scoped remote directory used for the daemon socket
/// and PID file.  Uses the hashed identity dir name so the full socket
/// path fits within `sun_path`.
pub fn remote_server_daemon_dir(identity_key: &str) -> String {
    format!(
        "{}/{}",
        remote_server_dir(),
        remote_server_identity_dir_name(identity_key)
    )
}

/// Returns the identity-scoped remote directory used for daemon-owned
/// per-user data files (e.g. SQLite databases).
///
/// Uses the full percent-encoded identity key (not the hash) so that
/// persistent data is never shared between distinct identities due to
/// a hash collision.  The `sun_path` limit does not apply here because
/// this path is only used for regular file I/O, not Unix sockets.
pub fn remote_server_daemon_data_dir(identity_key: &str) -> String {
    format!(
        "{}/{}/data",
        remote_server_dir(),
        percent_encode_identity_key(identity_key)
    )
}

/// Returns a short, deterministic 8-hex-char hash of the app version string.
///
/// Used to version-discriminate daemon socket and PID files without
/// embedding the full version string in the filename, which would push
/// the Unix domain socket path over the `sun_path` limit (107 bytes on
/// Linux, 103 on macOS) for users with moderately long identity keys or
/// home directory paths.
pub fn version_hash() -> Option<String> {
    use std::hash::{Hash, Hasher};

    let version = ChannelState::app_version()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    version.hash(&mut hasher);
    Some(format!("{:016x}", hasher.finish())[..8].to_string())
}

/// Returns the daemon socket filename, versioned with a short hash when
/// a release tag is baked in.
///
/// - With `GIT_RELEASE_TAG`:    `server-{hash8}.sock`  (e.g. `server-a1b2c3d4.sock`)
/// - Without (plain cargo run): `server.sock`
pub fn daemon_socket_name() -> String {
    match version_hash() {
        Some(hash) => format!("server-{hash}.sock"),
        None => "server.sock".to_string(),
    }
}

/// Returns the daemon PID filename, versioned with a short hash when a
/// release tag is baked in.
///
/// - With `GIT_RELEASE_TAG`:    `server-{hash8}.pid`
/// - Without (plain cargo run): `server.pid`
pub fn daemon_pid_name() -> String {
    match version_hash() {
        Some(hash) => format!("server-{hash}.pid"),
        None => "server.pid".to_string(),
    }
}

/// Returns the Cadence worker executable name.
pub fn binary_name() -> &'static str {
    "cadence"
}

/// Returns the worker path, keeping tagged builds separate from untagged local builds.
pub fn remote_server_binary() -> String {
    let dir = remote_server_dir();
    let name = binary_name();
    match ChannelState::app_version() {
        Some(version) => format!("{dir}/{name}-{}", percent_encode_identity_key(version)),
        None => format!("{dir}/{name}"),
    }
}

/// Checks the installed worker's native format, architecture and CLI version.
/// Missing, incompatible or differently-versioned workers return 126 or 127.
pub fn binary_check_command() -> String {
    let script = format!(
        "{}\ncheck_cadence_worker {}",
        worker_check_script(),
        shell_path(&remote_server_binary()),
    );
    format!("bash -c {}", shell_quote(&script))
}

/// Removes only the expected Cadence worker binary, leaving daemon data and older installs intact.
pub fn remote_server_removal_command() -> String {
    format!("rm -f {}", shell_path(&remote_server_binary()))
}

/// Name of the optional local resources directory inside [`remote_server_dir`].
pub const BUNDLED_RESOURCES_DIR_NAME: &str = "bundled_resources";

/// Returns the optional resources path. Worker deployment leaves this directory untouched.
pub fn remote_server_bundled_resources_dir() -> String {
    format!("{}/{}", remote_server_dir(), BUNDLED_RESOURCES_DIR_NAME)
}

/// Maximum prefix needed for supported ELF/Mach-O headers and bounded universal tables.
pub const WORKER_HEADER_BYTES: usize = 1032;

impl RemotePlatform {
    pub fn local() -> Option<Self> {
        let os = match std::env::consts::OS {
            "linux" => RemoteOs::Linux,
            "macos" => RemoteOs::MacOs,
            _ => return None,
        };
        let arch = match std::env::consts::ARCH {
            "x86_64" => RemoteArch::X86_64,
            "aarch64" => RemoteArch::Aarch64,
            _ => return None,
        };
        Some(Self { os, arch })
    }

    /// Rejects wrappers, foreign-platform executables and mismatched CPU architectures.
    pub fn matches_executable_header(&self, header: &[u8]) -> bool {
        match self.os {
            RemoteOs::Linux => {
                let machine = match self.arch {
                    RemoteArch::X86_64 => 62u16,
                    RemoteArch::Aarch64 => 183u16,
                };
                header.len() >= 64
                    && header.starts_with(b"\x7fELF\x02\x01\x01")
                    && matches!(header[7], 0 | 3)
                    && matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
                    && u16::from_le_bytes([header[18], header[19]]) == machine
            }
            RemoteOs::MacOs => {
                let cpu = match self.arch {
                    RemoteArch::X86_64 => 0x01000007,
                    RemoteArch::Aarch64 => 0x0100000c,
                };
                let Some(magic) = header.get(..4) else {
                    return false;
                };
                let (big_endian, entry_size) = match magic {
                    [0xcf, 0xfa, 0xed, 0xfe] | [0xfe, 0xed, 0xfa, 0xcf] => {
                        let big_endian = magic[0] == 0xfe;
                        return header.len() >= 32
                            && header_u32(header, 4, big_endian) == Some(cpu)
                            && header_u32(header, 12, big_endian) == Some(2);
                    }
                    [0xca, 0xfe, 0xba, 0xbe] => (true, 20),
                    [0xbe, 0xba, 0xfe, 0xca] => (false, 20),
                    [0xca, 0xfe, 0xba, 0xbf] => (true, 32),
                    [0xbf, 0xba, 0xfe, 0xca] => (false, 32),
                    _ => return false,
                };
                let Some(count @ 1..=32) = header_u32(header, 4, big_endian) else {
                    return false;
                };
                let count = count as usize;
                header.len() >= 8 + count * entry_size
                    && (0..count).any(|index| {
                        header_u32(header, 8 + index * entry_size, big_endian) == Some(cpu)
                    })
            }
        }
    }
}

fn header_u32(header: &[u8], offset: usize, big_endian: bool) -> Option<u32> {
    let bytes = header.get(offset..offset + 4)?.try_into().ok()?;
    Some(if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    })
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn shell_path(path: &str) -> String {
    match path.strip_prefix("~/") {
        Some(relative) => format!("\"$HOME\"/{}", shell_quote(relative)),
        None => shell_quote(path),
    }
}

/// Creates an exclusive staging directory under the Cadence worker directory.
pub fn prepare_install_script(staging_directory: &str) -> String {
    format!(
        "set -eu\nmkdir -p {}\nmkdir -m 700 {}\n",
        shell_path(&remote_server_dir()),
        shell_path(staging_directory),
    )
}

/// Cleans only this upload's staging file and empty directory.
pub fn cleanup_install_script(staging_binary: &str) -> String {
    format!(
        "staging_binary={}\nrm -f \"$staging_binary\"\nrmdir \"${{staging_binary%/*}}\" 2>/dev/null || true\n",
        shell_path(staging_binary),
    )
}

/// Verifies a pre-uploaded worker before atomically replacing the expected Cadence binary.
pub fn install_script(staging_binary: &str, platform: &RemotePlatform) -> String {
    let kernel = match platform.os {
        RemoteOs::Linux => "Linux",
        RemoteOs::MacOs => "Darwin",
    };
    let architectures = match platform.arch {
        RemoteArch::X86_64 => "x86_64|amd64",
        RemoteArch::Aarch64 => "aarch64|arm64",
    };
    format!(
        "set -eu\nstaging_binary={}\n\
         cleanup() {{ rm -f \"$staging_binary\" 2>/dev/null || true; rmdir \"${{staging_binary%/*}}\" 2>/dev/null || true; }}\n\
         trap cleanup EXIT\n\
         case \"$(uname -s)\" in {kernel}) ;; *) echo 'Remote OS changed during Cadence deployment' >&2; exit 2 ;; esac\n\
         case \"$(uname -m)\" in {architectures}) ;; *) echo 'Remote architecture changed during Cadence deployment' >&2; exit 2 ;; esac\n\
         chmod 700 \"$staging_binary\"\n{}\n\
         check_cadence_worker \"$staging_binary\" || {{ code=$?; echo 'Cadence worker validation failed' >&2; exit \"$code\"; }}\n\
         mv \"$staging_binary\" {}\n",
        shell_path(staging_binary),
        worker_check_script(),
        shell_path(&remote_server_binary()),
    )
}

fn worker_check_script() -> String {
    const SCRIPT: &str = r#"check_cadence_worker() {
    local binary="$1" kernel architecture header cpu expected_cpu magic count stride index offset version
    [ -f "$binary" ] || return 127
    [ -x "$binary" ] || return 126
    kernel=$(uname -s) || return 126
    architecture=$(uname -m) || return 126
    case "$architecture" in
        x86_64|amd64) architecture=x86_64 ;;
        aarch64|arm64) architecture=aarch64 ;;
        *) echo 'Unsupported Cadence worker architecture' >&2; return 126 ;;
    esac
    header=$(od -An -tx1 -N1032 "$binary" | tr -d ' \n') || return 126
    case "$kernel" in
        Linux)
            [ "${#header}" -ge 128 ] || return 126
            case "$header" in 7f454c46020101*) ;; *) return 126 ;; esac
            case "${header:14:2}" in 00|03) ;; *) return 126 ;; esac
            case "${header:32:4}" in 0200|0300) ;; *) return 126 ;; esac
            case "$architecture:${header:36:4}" in x86_64:3e00|aarch64:b700) ;; *) return 126 ;; esac
            ;;
        Darwin)
            magic=${header:0:8}
            case "$magic" in
                cffaedfe|feedfacf)
                    [ "${#header}" -ge 64 ] || return 126
                    case "$magic:$architecture:${header:8:8}:${header:24:8}" in
                        cffaedfe:x86_64:07000001:02000000|cffaedfe:aarch64:0c000001:02000000|feedfacf:x86_64:01000007:00000002|feedfacf:aarch64:0100000c:00000002) ;;
                        *) return 126 ;;
                    esac
                    ;;
                cafebabe|cafebabf|bebafeca|bfbafeca)
                    count=${header:8:8}
                    case "$magic" in
                        cafebabe|cafebabf)
                            case "$architecture" in x86_64) expected_cpu=01000007 ;; aarch64) expected_cpu=0100000c ;; esac
                            ;;
                        *)
                            count=${count:6:2}${count:4:2}${count:2:2}${count:0:2}
                            case "$architecture" in x86_64) expected_cpu=07000001 ;; aarch64) expected_cpu=0c000001 ;; esac
                            ;;
                    esac
                    [ "${#count}" -eq 8 ] || return 126
                    count=$((16#$count))
                    [ "$count" -ge 1 ] && [ "$count" -le 32 ] || return 126
                    case "$magic" in cafebabf|bfbafeca) stride=64 ;; *) stride=40 ;; esac
                    [ "${#header}" -ge "$((16 + count * stride))" ] || return 126
                    cpu=
                    for ((index=0; index<count; index++)); do
                        offset=$((16 + index * stride))
                        if [ "${header:offset:8}" = "$expected_cpu" ]; then cpu=matched; break; fi
                    done
                    [ "$cpu" = matched ] || return 126
                    ;;
                *) return 126 ;;
            esac
            ;;
        *) echo 'Unsupported Cadence worker OS' >&2; return 126 ;;
    esac
    version=$("$binary" --version) || return 126
    case "$version" in
        __VERSION_UPPER__|__VERSION_LOWER__) ;;
        *) printf 'Cadence worker version mismatch: %s\n' "$version" >&2; return 127 ;;
    esac
    printf '%s\n' "$version"
}"#;
    let version = ChannelState::app_version().unwrap_or("<unknown>");
    SCRIPT
        .replace(
            "__VERSION_UPPER__",
            &shell_quote(&format!("Cadence {version}")),
        )
        .replace(
            "__VERSION_LOWER__",
            &shell_quote(&format!("cadence {version}")),
        )
}

/// Timeout for platform and installed-worker checks.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
/// Timeout for the remote staging verification and atomic install.
pub const INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
/// Overall timeout for local selection, SCP upload, install and final verification.
pub const SCP_INSTALL_TIMEOUT: Duration = Duration::from_secs(240);

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
