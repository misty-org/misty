//! Build script for `misty-agents`.
//!
//! Only runs when the `daemon` feature is enabled:
//! 1. Embeds `Info.plist` into the `misty-agents` binary on macOS so the OS keychain trusts
//!    `misty-agents` under Misty's bundle identifier.
//! 2. Builds `libghostty-vt` from Ghostty's pinned commit using Zig 0.16.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPOSITORY: &str = "https://github.com/ghostty-org/ghostty";
const COMMIT: &str = "44f2a44df7e8c4a0c6df3f7d872ef3d7ead88e51";
const VERSION: &str = "1.3.2-HEAD-+44f2a44df";
const PATCHES: [&str; 2] = ["hosted-allocator.patch", "cursor-hyperlink.patch"];

fn zig_target(target: &str) -> &str {
    match target {
        "x86_64-unknown-linux-gnu" => "x86_64-linux-gnu",
        "aarch64-unknown-linux-gnu" => "aarch64-linux-gnu",
        "x86_64-apple-darwin" => "x86_64-macos",
        "aarch64-apple-darwin" => "aarch64-macos",
        "x86_64-pc-windows-msvc" => "x86_64-windows-msvc",
        "aarch64-pc-windows-msvc" => "aarch64-windows-msvc",
        other => panic!("libghostty-vt isn't built for {other}"),
    }
}

fn run(command: &mut Command, need: &str) {
    match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => panic!("{command:?} failed: {status}. {need}"),
        Err(error) => panic!("couldn't start {command:?}: {error}. {need}"),
    }
}

fn source(out: &Path, patches: &Path) -> PathBuf {
    let ready = out.join("ghostty");
    if ready.is_dir() {
        return ready;
    }
    let work = out.join("ghostty-fetch");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("create Ghostty's source folder");
    let need = "Building Misty's terminal needs git and a connection to GitHub.";
    let git = |args: &[&str]| {
        run(Command::new("git").current_dir(&work).args(args), need);
    };
    git(&["init", "--quiet"]);
    git(&["config", "core.autocrlf", "false"]);
    git(&["fetch", "--quiet", "--depth", "1", REPOSITORY, COMMIT]);
    git(&["checkout", "--quiet", "FETCH_HEAD"]);
    for patch in PATCHES {
        let patch = patches.join(patch);
        git(&["apply", patch.to_str().expect("a UTF-8 path")]);
    }
    fs::rename(&work, &ready).expect("move Ghostty's source into place");
    ready
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var_os("CARGO_FEATURE_DAEMON").is_none() {
        return;
    }

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=Info.plist");
    println!("cargo:rerun-if-changed=patches");
    for name in ["ZIG", "LIBGHOSTTY_VT_SIMD", "LIBGHOSTTY_VT_WINDOWS_LIBC"] {
        println!("cargo:rerun-if-env-changed={name}");
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let plist = manifest.join("Info.plist");
        println!(
            "cargo:rustc-link-arg-bin=misty-agents=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        );
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let target = env::var("TARGET").expect("TARGET");

    let source = source(&out, &manifest.join("patches"));
    let prefix = out.join("zig-out");
    let simd = env::var("LIBGHOSTTY_VT_SIMD").unwrap_or_else(|_| "true".into());
    let mut zig = Command::new(env::var_os("ZIG").unwrap_or_else(|| "zig".into()));
    zig.current_dir(source)
        .args(["build", "-Demit-lib-vt", "-Demit-xcframework=false"])
        .args(["-Doptimize=ReleaseFast", &format!("-Dsimd={simd}")])
        .arg(format!("-Dtarget={}", zig_target(&target)))
        .arg(format!("-Dversion-string={VERSION}"))
        .arg("--prefix")
        .arg(&prefix);
    let windows = target.ends_with("windows-msvc");
    if let Some(libc) = env::var_os("LIBGHOSTTY_VT_WINDOWS_LIBC").filter(|_| windows) {
        zig.arg("--libc").arg(libc);
    }
    run(
        &mut zig,
        "Building Misty's terminal needs Zig 0.16. Set ZIG to its path if it isn't on PATH.",
    );

    let (archive, library) = if windows {
        ("ghostty-vt-static.lib", "ghostty-vt-static")
    } else {
        ("libghostty-vt.a", "ghostty-vt")
    };
    let link = out.join("link");
    fs::create_dir_all(&link).expect("create the link folder");
    fs::copy(prefix.join("lib").join(archive), link.join(archive))
        .expect("copy the built terminal engine");
    println!("cargo:rustc-link-search=native={}", link.display());
    println!("cargo:rustc-link-lib=static={library}");
}
