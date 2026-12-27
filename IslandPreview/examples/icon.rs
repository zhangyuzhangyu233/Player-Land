//! Keep the original Cargo entry point for regenerating the release artwork.
use std::{io, process::Command};

fn main() -> io::Result<()> {
    let status = Command::new("node")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg("../tools/prism-island.mjs")
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("Icon generation failed ({status})")));
    }
    Ok(())
}
