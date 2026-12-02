use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use command::blocking::Command;
use warp_util::path::ShellFamily;

/// Name of the installed local control command.
pub const CONTROL_COMMAND_NAME: &str = "cadence-control";

/// Returns the global Cadence Control command path.
fn warpctrl_install_target_path() -> PathBuf {
    PathBuf::from("/usr/local/bin").join(CONTROL_COMMAND_NAME)
}

/// The bundled wrapper selects the separate control parser using the internal `--warpctrl` flag.
/// A direct symlink to the shared executable would select the normal Cadence parser instead.
fn warpctrl_bundle_source_path() -> Result<PathBuf> {
    let current_binary =
        std::env::current_exe().context("Failed to get current executable path")?;
    warpctrl_bundle_source_path_from(&current_binary)
}

fn warpctrl_bundle_source_path_from(current_binary: &Path) -> Result<PathBuf> {
    let executable_dir = current_binary
        .parent()
        .filter(|path| path.file_name().is_some_and(|name| name == "MacOS"))
        .ok_or_else(|| anyhow!("Current executable is not inside a bundled Cadence app"))?;
    let contents = executable_dir
        .parent()
        .filter(|path| path.file_name().is_some_and(|name| name == "Contents"))
        .ok_or_else(|| anyhow!("Current executable is not inside a bundled Cadence app"))?;
    Ok(contents.join("Resources/bin").join(CONTROL_COMMAND_NAME))
}

fn path_resolves_to(path: &Path, expected_path: &Path) -> bool {
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    let Ok(expected_path) = expected_path.canonicalize() else {
        return false;
    };
    path == expected_path
}

fn executable_wrapper(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Whether cadence-control resolves to this app bundle's wrapper.
pub fn is_warpctrl_installed() -> bool {
    let Ok(source) = warpctrl_bundle_source_path() else {
        return false;
    };
    executable_wrapper(&source)
        && warpctrl_install_target_path().is_symlink()
        && path_resolves_to(&warpctrl_install_target_path(), &source)
}

/// Create a symlink with elevated privileges using osascript
///
/// This function uses macOS's osascript to prompt for administrator privileges
/// and create a symlink
fn create_symlink_with_admin(source: &Path, target: &Path) -> Result<()> {
    let source_str = source
        .to_str()
        .ok_or_else(|| anyhow!("Source path contains invalid UTF-8: {source:?}"))?;
    let target_str = target
        .to_str()
        .ok_or_else(|| anyhow!("Target path contains invalid UTF-8: {target:?}"))?;

    let escaped_source = ShellFamily::Posix.shell_escape(source_str);
    let escaped_target = ShellFamily::Posix.shell_escape(target_str);

    // Use osascript to run the ln command with admin privileges, with a custom prompt
    let script = format!(
        "do shell script \"ln -sfn {escaped_source} {escaped_target}\" with prompt \"Cadence needs administrator privileges to install the command in /usr/local/bin.\" with administrator privileges"
    );

    log::debug!("Creating symlink with admin privileges");

    let output = Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .context("Failed to execute osascript for admin privileges")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("User canceled") || stderr.contains("cancelled") {
            return Err(anyhow!("Installation cancelled by user."));
        }
        return Err(anyhow!(
            "Failed to create symlink with admin privileges: {stderr}"
        ));
    }

    Ok(())
}

/// Remove a file with elevated privileges using osascript
///
/// This function uses macOS's osascript to prompt for administrator privileges
/// and remove a file, used for CLI uninstallation.
fn remove_file_with_admin(target: &Path) -> Result<()> {
    let target_str = target
        .to_str()
        .ok_or_else(|| anyhow!("Target path contains invalid UTF-8: {target:?}"))?;

    let escaped_target = ShellFamily::Posix.shell_escape(target_str);

    let script = format!(
        "do shell script \"rm {escaped_target}\" with prompt \"Cadence needs administrator privileges to uninstall the command from /usr/local/bin.\" with administrator privileges"
    );

    log::debug!("Removing file with admin privileges");

    let output = Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .context("Failed to execute osascript for admin privileges")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("User canceled") || stderr.contains("cancelled") {
            return Err(anyhow!("Uninstallation cancelled by user."));
        }
        return Err(anyhow!(
            "Failed to remove file with admin privileges: {stderr}"
        ));
    }

    Ok(())
}

/// Install a CLI symlink.
///
/// The target must either be absent or already be a symlink. Installation first
/// attempts to create the symlink without elevated privileges, then falls back
/// to prompting for administrator privileges.
fn install_symlink(source: &Path, target: &Path, command_name: &str) -> Result<()> {
    if target.exists() && !target.is_symlink() {
        return Err(anyhow!(
            "Cannot install {command_name}: {:?} exists but is not a symlink. Please remove it manually first.",
            target
        ));
    }

    if target.is_symlink() {
        // Unlink the alias itself; never follow a directory symlink during replacement.
        if fs::remove_file(target).is_err() {
            create_symlink_with_admin(source, target)
                .context("Failed to replace CLI symlink with administrator privileges")?;
            return Ok(());
        }
    }

    match symlink(source, target) {
        Ok(_) => {
            log::debug!(
                "{command_name} installed successfully without admin privileges: {:?} -> {}",
                target,
                source.display()
            );
        }
        Err(_) => {
            log::debug!("{command_name} symlink creation failed, trying with admin privileges");
            create_symlink_with_admin(source, target)
                .context("Failed to create symlink even with admin privileges")?;
            log::debug!("{command_name} installed successfully with admin privileges");
        }
    }

    Ok(())
}

/// Uninstall a CLI symlink.
///
/// The target must be a symlink so uninstalling cannot remove an unrelated
/// file. Removal first runs without elevated privileges, then falls back to
/// prompting for administrator privileges.
fn uninstall_symlink(target: &Path, command_name: &str) -> Result<()> {
    if !target.exists() && !target.is_symlink() {
        return Err(anyhow!("{command_name} is not currently installed."));
    }

    if !target.is_symlink() {
        return Err(anyhow!(
            "Cannot uninstall {command_name}: {:?} exists but is not a symlink. Please remove it manually.",
            target
        ));
    }

    match fs::remove_file(target) {
        Ok(_) => {
            log::debug!("{command_name} uninstalled successfully without admin privileges");
        }
        Err(_) => {
            log::debug!("{command_name} file removal failed, trying with admin privileges");
            remove_file_with_admin(target)
                .context("Failed to remove symlink even with admin privileges")?;
            log::debug!("{command_name} uninstalled successfully with admin privileges");
        }
    }

    Ok(())
}

/// Installs cadence-control using the bundled wrapper that injects `--warpctrl`.
pub fn install_warpctrl() -> Result<()> {
    let warpctrl_path = warpctrl_install_target_path();
    let warpctrl_source = warpctrl_bundle_source_path()?;

    if !executable_wrapper(&warpctrl_source) {
        return Err(anyhow!(
            "Cannot install cadence-control: bundled wrapper missing or not executable at {}",
            warpctrl_source.display()
        ));
    }

    install_symlink(&warpctrl_source, &warpctrl_path, CONTROL_COMMAND_NAME)?;
    if !warpctrl_path.is_symlink() || !path_resolves_to(&warpctrl_path, &warpctrl_source) {
        return Err(anyhow!(
            "cadence-control installation did not resolve to the bundled wrapper"
        ));
    }
    Ok(())
}

/// Removes only the global cadence-control symlink.
pub fn uninstall_warpctrl() -> Result<()> {
    uninstall_symlink(&warpctrl_install_target_path(), CONTROL_COMMAND_NAME)
}

#[cfg(test)]
#[path = "cli_install_tests.rs"]
mod tests;
