use anyhow::Result;

#[path = "../../script/cadence_build_metadata.rs"]
mod cadence_build_metadata;

fn main() -> Result<()> {
    cadence_build_metadata::configure(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
        false,
    )?;
    let target_family = std::env::var("CARGO_CFG_TARGET_FAMILY")?;

    if target_family != "wasm" {
        println!("cargo:rustc-cfg=feature=\"local_fs\"");
    }

    Ok(())
}
