// The pinned portable-pty loader looks beside the running executable and
// rejects a partial directory. The login host runs from a versioned copy.
// Keep the same hashes as Herdr fc0f99a5 and packaging/windows/conpty.json.
#![allow(
    clippy::disallowed_methods,
    reason = "stages only the pinned app-local Windows PTY runtime"
)]
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const FILES: [(&str, &str); 3] = [
    (
        "conpty.dll",
        "39fba2713e2495117b1591ae8c32a3b904bea7aa66069cf7815e2844c76d75d8",
    ),
    (
        "x64/OpenConsole.exe",
        "b7fd936c2668b87b9ecf7b3366dc6568afc1c6f981874cba3e955a1c35cf8160",
    ),
    (
        "arm64/OpenConsole.exe",
        "ed7622fd0d3bedc9ab9f122f5e58edf0def9e7999224f52dd395ba9f54edbe09",
    ),
];

fn local(path: &Path) -> io::Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("Windows PTY reparse point"));
        }
    }
    if meta.is_symlink() {
        return Err(io::Error::other("Windows PTY symlink"));
    }
    Ok(meta)
}

pub(super) fn install(source: &Path, folder: &Path) -> io::Result<()> {
    stage(&source.join("conpty"), folder, &FILES)
}

fn stage(source: &Path, folder: &Path, expected: &[(&str, &str)]) -> io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let target = folder.join("conpty");
    if target.try_exists()? {
        // The loader checks the exact hashes and layout again before use.
        return Ok(());
    }
    for dir in [source, &source.join("x64"), &source.join("arm64")] {
        if !local(dir)?.is_dir() {
            return Err(io::Error::other("Invalid Windows PTY folder"));
        }
    }
    let temporary = folder.join(format!(
        ".conpty-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&temporary)?;
    let result = (|| {
        fs::create_dir(temporary.join("x64"))?;
        fs::create_dir(temporary.join("arm64"))?;
        for &(relative, digest) in expected.iter().chain([("herdr-conpty.json", "")].iter()) {
            let file = source.join(relative);
            let meta = local(&file)?;
            if !meta.is_file() || meta.len() == 0 || meta.len() > 32 * 1024 * 1024 {
                return Err(io::Error::other("Invalid Windows PTY resource"));
            }
            let data = fs::read(file)?;
            if !digest.is_empty() && format!("{:x}", Sha256::digest(&data)) != digest {
                return Err(io::Error::other("Windows PTY resource hash mismatch"));
            }
            fs::write(temporary.join(relative), data)?;
        }
        fs::rename(&temporary, target)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_only_a_complete_verified_runtime_beside_both_workers() {
        let root = tempfile::tempdir().unwrap();
        let bundle = root.path().join("conpty");
        let copies = root.path().join("login");
        fs::create_dir(&copies).unwrap();
        let data = b"fixture";
        let digest = format!("{:x}", Sha256::digest(data));
        let expected = FILES.map(|(relative, _)| (relative, digest.as_str()));
        for (name, _) in FILES {
            let source = bundle.join(name);
            fs::create_dir_all(source.parent().unwrap()).unwrap();
            fs::write(source, data).unwrap();
        }
        assert!(stage(&bundle, &copies, &expected).is_err());
        fs::write(bundle.join("herdr-conpty.json"), b"{}").unwrap();
        fs::write(bundle.join("unrelated.dll"), b"no").unwrap();
        assert!(install(root.path(), &copies).is_err());
        assert_eq!(fs::read_dir(&copies).unwrap().count(), 0);
        stage(&bundle, &copies, &expected).unwrap();
        let installed = copies.join("conpty");
        assert!(installed.join("herdr-conpty.json").is_file());
        for (name, _) in FILES {
            assert_eq!(fs::read(installed.join(name)).unwrap(), data);
        }
        assert!(!installed.join("unrelated.dll").exists());
    }
}
