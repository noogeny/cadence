#![allow(clippy::disallowed_types)]

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

pub fn configure(root: &Path, embed_plist: bool) -> Result<()> {
    let out_dir = std::env::var("OUT_DIR")?;
    let mut command = Command::new("python3");
    command
        .arg(root.join("script/cadence_build_metadata.py"))
        .arg("--cargo-env")
        .arg("--out-dir")
        .arg(&out_dir);
    if embed_plist {
        command
            .arg("--plist-output")
            .arg(Path::new(&out_dir).join("Cadence-Info.plist"));
    }
    let output = command
        .output()
        .context("Generating Cadence build metadata")?;
    anyhow::ensure!(
        output.status.success(),
        "Cadence build metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    print!("{}", std::str::from_utf8(&output.stdout)?);
    Ok(())
}
