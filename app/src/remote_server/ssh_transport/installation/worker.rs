use std::path::{Path, PathBuf};

use futures::AsyncReadExt as _;
use remote_server::setup::{RemotePlatform, WORKER_HEADER_BYTES};

pub(super) async fn select_worker(
    current_executable: &Path,
    local_platform: Option<&RemotePlatform>,
    platform: &RemotePlatform,
) -> anyhow::Result<PathBuf> {
    let candidates = worker_candidates(current_executable, local_platform, platform);
    let mut failures = Vec::new();
    for candidate in &candidates {
        let result = async {
            let metadata = async_fs::metadata(candidate).await?;
            if !metadata.is_file() {
                anyhow::bail!("not a regular worker file");
            }
            let file = async_fs::File::open(candidate).await?;
            let mut header = Vec::new();
            file.take(WORKER_HEADER_BYTES as u64)
                .read_to_end(&mut header)
                .await?;
            if !platform.matches_executable_header(&header) {
                anyhow::bail!("worker format/architecture does not match the remote platform");
            }
            Ok::<(), anyhow::Error>(())
        }
        .await;
        match result {
            Ok(()) => return Ok(candidate.clone()),
            Err(error) => failures.push(format!("{}: {error}", candidate.display())),
        }
    }
    anyhow::bail!(
        "No local Cadence worker for {}/{}. Ordinary SSH remains available. Checked: {}",
        platform.os.as_str(),
        platform.arch.as_str(),
        failures.join("; "),
    )
}

fn worker_candidates(
    current_executable: &Path,
    local_platform: Option<&RemotePlatform>,
    platform: &RemotePlatform,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    // Universal macOS executables can also serve another advertised CPU architecture.
    if local_platform.is_some_and(|local| local.os == platform.os) {
        candidates.push(current_executable.to_path_buf());
    }
    if let Some(directory) = current_executable.parent() {
        let resources = if directory.file_name().is_some_and(|name| name == "MacOS") {
            directory
                .parent()
                .map(|contents| contents.join("Resources"))
        } else {
            Some(directory.join("resources"))
        };
        if let Some(resources) = resources {
            let target = format!("{}-{}", platform.os.as_str(), platform.arch.as_str());
            candidates.push(resources.join("workers").join(&target).join("cadence"));
            candidates.push(resources.join("remote-server").join(target).join("cadence"));
        }
    }
    candidates
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
