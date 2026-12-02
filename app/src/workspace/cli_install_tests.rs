use std::fs;
use std::os::unix::fs::symlink;

use anyhow::Result;

use super::*;

#[test]
fn path_resolves_to_detects_matching_symlink() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let source = temp_dir.path().join("source");
    let target = temp_dir.path().join("target");

    fs::write(&source, "wrapper")?;
    assert!(!path_resolves_to(&target, &source));

    symlink(&source, &target)?;
    assert!(path_resolves_to(&target, &source));

    Ok(())
}

#[test]
fn control_wrapper_source_uses_the_cadence_bundle_name() -> Result<()> {
    assert_eq!(
        warpctrl_bundle_source_path_from(Path::new(
            "/Applications/Cadence.app/Contents/MacOS/cadence"
        ))?,
        PathBuf::from("/Applications/Cadence.app/Contents/Resources/bin/cadence-control")
    );
    assert!(warpctrl_bundle_source_path_from(Path::new("/repo/target/debug/cadence")).is_err());
    Ok(())
}

#[test]
fn control_install_and_uninstall_leave_existing_warpctrl_untouched() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("cadence-control-wrapper");
    let target = directory
        .path()
        .join(warpctrl_install_target_path().file_name().unwrap());
    let warpctrl = directory.path().join("warpctrl");
    fs::write(&source, "wrapper")?;
    fs::write(&warpctrl, "existing Warp CLI")?;

    install_symlink(&source, &target, CONTROL_COMMAND_NAME)?;

    assert_eq!(target.file_name().unwrap(), "cadence-control");
    assert!(path_resolves_to(&target, &source));
    assert_eq!(fs::read_to_string(&warpctrl)?, "existing Warp CLI");
    uninstall_symlink(&target, CONTROL_COMMAND_NAME)?;
    assert!(!target.is_symlink());
    assert_eq!(fs::read_to_string(&warpctrl)?, "existing Warp CLI");
    Ok(())
}

#[test]
fn control_install_refuses_to_replace_a_regular_file() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("wrapper");
    let target = directory.path().join("cadence-control");
    fs::write(&source, "wrapper")?;
    fs::write(&target, "user file")?;

    assert!(install_symlink(&source, &target, CONTROL_COMMAND_NAME).is_err());
    assert_eq!(fs::read_to_string(target)?, "user file");
    Ok(())
}

#[test]
fn control_install_replaces_a_writable_stale_symlink() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("wrapper");
    let target = directory.path().join("cadence-control");
    fs::write(&source, "wrapper")?;
    symlink(directory.path().join("missing-old-wrapper"), &target)?;

    install_symlink(&source, &target, CONTROL_COMMAND_NAME)?;

    assert!(path_resolves_to(&target, &source));
    Ok(())
}

#[test]
fn control_uninstall_removes_only_a_dangling_symlink() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let target = directory.path().join("cadence-control");
    symlink(directory.path().join("missing-wrapper"), &target)?;

    uninstall_symlink(&target, CONTROL_COMMAND_NAME)?;

    assert!(!target.is_symlink());
    Ok(())
}
