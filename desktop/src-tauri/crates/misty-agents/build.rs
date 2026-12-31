//! Build script for `misty-agents`.
//!
//! Only runs when the `daemon` feature is enabled:
//! Embeds `Info.plist` into the `misty-agents` binary on macOS so the OS keychain trusts
//! `misty-agents` under Misty's bundle identifier.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var_os("CARGO_FEATURE_DAEMON").is_none() {
        return;
    }

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=Info.plist");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let plist = manifest.join("Info.plist");
        println!(
            "cargo:rustc-link-arg-bin=misty-agents=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        );
    }
}
