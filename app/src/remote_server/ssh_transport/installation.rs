#[path = "installation/worker.rs"]
mod worker;

use std::path::Path;
use std::time::Duration;

use remote_server::setup::{
    CHECK_TIMEOUT, INSTALL_TIMEOUT, RemotePlatform, SCP_INSTALL_TIMEOUT, binary_check_command,
    cleanup_install_script, install_script, prepare_install_script, remote_server_binary,
    remote_server_dir,
};
use remote_server::transport::{Error, InstallOutcome, InstallSource};
use warpui::r#async::FutureExt as _;

/// Deploys a matching local Cadence worker over the existing SSH ControlMaster connection.
pub(super) async fn install_binary(socket_path: &Path) -> InstallOutcome {
    let result = install_offline(socket_path)
        .with_timeout(SCP_INSTALL_TIMEOUT)
        .await
        .unwrap_or(Err(Error::TimedOut));
    InstallOutcome {
        source: Some(InstallSource::Client),
        result,
    }
}

async fn install_offline(socket_path: &Path) -> Result<(), Error> {
    let platform = super::detect_remote_platform(socket_path).await?;
    let executable = std::env::current_exe().map_err(|error| Error::Other(error.into()))?;
    let local_platform = RemotePlatform::local();
    let worker = worker::select_worker(&executable, local_platform.as_ref(), &platform)
        .await
        .map_err(Error::Other)?;
    let staging_directory = format!("{}/.install-{}", remote_server_dir(), uuid::Uuid::new_v4());
    let staging_binary = format!("{staging_directory}/cadence");

    run_install_script(
        socket_path,
        &prepare_install_script(&staging_directory),
        CHECK_TIMEOUT,
    )
    .await?;
    let result = async {
        log::info!(
            "Uploading local Cadence worker {} to {staging_binary}",
            worker.display()
        );
        remote_server::ssh::scp_upload(
            socket_path,
            &worker,
            staging_binary.strip_prefix("~/").unwrap_or(&staging_binary),
            SCP_INSTALL_TIMEOUT,
        )
        .await
        .map_err(Error::Other)?;

        run_install_script(
            socket_path,
            &install_script(&staging_binary, &platform),
            INSTALL_TIMEOUT,
        )
        .await?;
        let output = remote_server::ssh::run_ssh_command(
            socket_path,
            &binary_check_command(),
            CHECK_TIMEOUT,
        )
        .await
        .map_err(Error::from)?;
        if !output.status.success() {
            return Err(Error::ScriptFailed {
                exit_code: output.status.code().unwrap_or(-1),
                stderr: format!(
                    "Post-install Cadence worker verification failed at {}: {}",
                    remote_server_binary(),
                    String::from_utf8_lossy(&output.stderr).trim(),
                ),
            });
        }
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = run_install_script(
            socket_path,
            &cleanup_install_script(&staging_binary),
            CHECK_TIMEOUT,
        )
        .await;
    }
    result
}

async fn run_install_script(
    socket_path: &Path,
    script: &str,
    timeout: Duration,
) -> Result<(), Error> {
    let output = remote_server::ssh::run_ssh_script(socket_path, script, timeout)
        .await
        .map_err(Error::from)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(Error::ScriptFailed {
            exit_code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        })
    }
}
