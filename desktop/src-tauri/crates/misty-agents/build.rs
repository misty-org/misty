//! Build script for `misty-agents`.
//!
//! Only runs when the `daemon` feature is enabled:
//! Embeds `Info.plist` into the `misty-agents` binary on macOS so the OS keychain trusts
//! `misty-agents` under Misty's bundle identifier.
//! Packs nah, the guard's program, into the binary. `scripts/nahFetch.ts` gets it.

use std::env;
use std::path::{Path, PathBuf};

fn pack_nah(manifest: &Path) {
    println!("cargo:rustc-check-cfg=cfg(nah)");
    let target = env::var("TARGET").expect("TARGET");
    let folder = manifest.join("../../target/nah").join(&target);
    let (program, sum) = (folder.join("nah.gz"), folder.join("nah.sha256"));
    println!("cargo:rerun-if-changed={}", sum.display());
    if let (true, Ok(sum)) = (program.is_file(), std::fs::read_to_string(&sum)) {
        println!("cargo:rustc-cfg=nah");
        println!("cargo:rustc-env=NAH_PACKED={}", program.display());
        println!("cargo:rustc-env=NAH_SHA256={}", sum.trim());
        return;
    }
    let how = format!("The guard's program is missing. Run: node scripts/nahFetch.ts {target}");
    // Without it every command of an agent waits for the person.
    assert!(env::var("PROFILE").as_deref() != Ok("release"), "{how}");
    println!("cargo:warning={how}");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var_os("CARGO_FEATURE_DAEMON").is_none() {
        println!("cargo:rustc-check-cfg=cfg(nah)");
        return;
    }

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    pack_nah(&manifest);
    println!("cargo:rerun-if-changed=Info.plist");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let plist = manifest.join("Info.plist");
        println!(
            "cargo:rustc-link-arg-bin=misty-agents=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        );
    }
}
