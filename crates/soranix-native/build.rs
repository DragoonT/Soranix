//! Gives the Windows program its icon: the taskbar and Explorer read it from the file itself.
use std::{env, fs, path::PathBuf, process::Command};

/// In all sizes up to 256: around a smaller one Windows draws a frame where it needs a big one, and
/// docks show that.
const ICON: &str = "assets/icons/soranix.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-env-changed=SORANIX_SPOTIFY_CLIENT_ID");
    if let Ok(raw) = env::var("SORANIX_SPOTIFY_CLIENT_ID") {
        let valid = raw.len() == 32 && raw.bytes().all(|b| b.is_ascii_hexdigit());
        if !raw.is_empty() && !valid {
            println!("cargo:warning=SORANIX_SPOTIFY_CLIENT_ID is ignored: expected 32 hex characters.");
        }
    }
    let is = |var: &str, want: &str| env::var(var).is_ok_and(|v| v == want);
    if !is("CARGO_CFG_TARGET_OS", "windows") || !is("CARGO_CFG_TARGET_ENV", "gnu") {
        return;
    }
    // (a skin's scripts call each other: the first thread gets as much room as on Linux)
    println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
    if let Err(e) = add_icon() {
        println!("cargo:warning=The program gets no icon: {e}");
    }
}

fn add_icon() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(env::var("OUT_DIR")?);
    fs::copy(ICON, out.join("soranix.ico"))?;
    fs::write(out.join("soranix.rc"), "1 ICON \"soranix.ico\"\n")?;
    let run = |tool: &str| {
        Command::new(tool)
            .current_dir(&out)
            .args(["soranix.rc", "-O", "coff", "-o", "soranix-icon.o"])
            .status()
    };
    // (the second name is the one for building on Linux)
    let done = run("windres").or_else(|_| run("x86_64-w64-mingw32-windres"))?;
    if !done.success() {
        return Err("windres failed".into());
    }
    println!(
        "cargo:rustc-link-arg-bins={}",
        out.join("soranix-icon.o").display()
    );
    Ok(())
}
