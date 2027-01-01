use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::{process::CommandSpec, workspace::Workspace};

pub(super) fn configured() -> bool {
    std::env::var("WINDOWS_CERTIFICATE_THUMBPRINT").is_ok_and(|value| !value.trim().is_empty())
}

pub(super) fn signtool() -> Result<PathBuf> {
    let root = std::env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"))
        .join(r"Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default();
    versions.sort();
    versions
        .iter()
        .rev()
        .map(|version| version.join(r"x64\signtool.exe"))
        .find(|path| path.is_file())
        .context("signtool.exe was not found. Install the Windows SDK signing tools.")
}

pub(super) fn check_certificate(workspace: &Workspace, thumbprint: &str) -> Result<()> {
    let installed = |machine: bool| {
        let mut command = CommandSpec::new("certutil");
        if !machine {
            command = command.arg("-user");
        }
        command
            .args(["-store", "My", thumbprint])
            .capture(&workspace.misty)
            .is_ok()
    };
    if !installed(false) && !installed(true) {
        bail!("WINDOWS_CERTIFICATE_THUMBPRINT must match a code signing certificate installed in the personal certificate store");
    }
    Ok(())
}

pub(super) fn verify(workspace: &Workspace, output: &Path) -> Result<()> {
    let signtool = signtool()?;
    let nsis_dir = output.join("bundle/nsis");
    let nsis: Vec<PathBuf> = if nsis_dir.exists() {
        crate::artifacts::files_under(&nsis_dir)?
            .into_iter()
            .filter(|path| path.extension().is_some_and(|extension| extension == "exe"))
            .collect()
    } else {
        Vec::new()
    };
    if nsis.is_empty() {
        bail!("the Windows NSIS installer (.exe) was not produced");
    }
    let msi_dir = output.join("bundle/msi");
    let msi: Vec<PathBuf> = if msi_dir.exists() {
        crate::artifacts::files_under(&msi_dir)?
            .into_iter()
            .filter(|path| path.extension().is_some_and(|extension| extension == "msi"))
            .collect()
    } else {
        Vec::new()
    };
    if msi.is_empty() {
        bail!("the Windows MSI installer (.msi) was not produced");
    }
    let mut executables = vec![output.join("misty-desktop.exe")];
    executables.extend(nsis);
    executables.extend(msi);
    for executable in executables {
        CommandSpec::new(signtool.as_os_str())
            .args(["verify", "/pa", "/all", "/tw"])
            .arg(executable.as_os_str())
            .run(&workspace.misty)
            .with_context(|| format!("{} is not validly signed", executable.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::tests::{app, locked};

    fn signtool_in(root: &Path, body: &str) -> PathBuf {
        let version = root.join(r"Windows Kits\10\bin").join("10.0.22621.0");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::create_dir_all(root.join(r"Windows Kits\10\bin").join("10.0.1.0")).unwrap();
        let tool = version.join(r"x64\signtool.exe");
        std::fs::write(&tool, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        tool
    }

    #[test]
    fn signing_is_configured_by_a_thumbprint() {
        let _guard = locked();
        std::env::remove_var("WINDOWS_CERTIFICATE_THUMBPRINT");
        assert!(!configured());
        std::env::set_var("WINDOWS_CERTIFICATE_THUMBPRINT", " ");
        assert!(!configured());
        std::env::set_var("WINDOWS_CERTIFICATE_THUMBPRINT", "abc");
        assert!(configured());
        std::env::remove_var("WINDOWS_CERTIFICATE_THUMBPRINT");
    }

    #[cfg(unix)]
    #[test]
    fn signtool_comes_from_the_newest_windows_kit() {
        let directory = tempfile::tempdir().unwrap();
        let _guard = locked();
        std::env::set_var("ProgramFiles(x86)", directory.path());
        assert!(signtool()
            .unwrap_err()
            .to_string()
            .contains("signtool.exe was not found"));
        let tool = signtool_in(directory.path(), "exit 0");
        let found = signtool();
        std::env::remove_var("ProgramFiles(x86)");
        assert_eq!(found.unwrap(), tool);
    }

    #[test]
    fn the_certificate_must_be_in_a_personal_store() {
        let app = app("1.2.3");
        check_certificate(&app.workspace, "ABC").unwrap();
        assert!(app.fake.called("certutil -user -store My ABC"));
        app.fake.fail("certutil--user", 1);
        check_certificate(&app.workspace, "ABC").unwrap();
        assert!(app.fake.called("certutil -store My ABC"));
        app.fake.fail("certutil", 1);
        assert!(check_certificate(&app.workspace, "ABC")
            .unwrap_err()
            .to_string()
            .contains("personal certificate store"));
    }

    #[cfg(unix)]
    #[test]
    fn every_windows_executable_must_verify() {
        let app = app("1.2.3");
        let directory = tempfile::tempdir().unwrap();
        let output = app.fake.path("release");
        std::fs::create_dir_all(output.join("bundle/nsis")).unwrap();
        std::fs::create_dir_all(output.join("bundle/msi")).unwrap();
        let _guard = locked();
        std::env::set_var("ProgramFiles(x86)", directory.path());
        signtool_in(directory.path(), "exit 0");
        let missing_nsis = verify(&app.workspace, &output);
        std::fs::write(output.join("bundle/nsis/Misty-setup.exe"), "exe").unwrap();
        let missing_msi = verify(&app.workspace, &output);
        std::fs::write(output.join("bundle/msi/Misty.msi"), "msi").unwrap();
        let verified = verify(&app.workspace, &output);
        signtool_in(directory.path(), "exit 1");
        let refused = verify(&app.workspace, &output);
        std::env::remove_var("ProgramFiles(x86)");
        assert!(missing_nsis
            .unwrap_err()
            .to_string()
            .contains("NSIS installer (.exe) was not produced"));
        assert!(missing_msi
            .unwrap_err()
            .to_string()
            .contains("MSI installer (.msi) was not produced"));
        verified.unwrap();
        assert!(refused
            .unwrap_err()
            .to_string()
            .contains("misty-desktop.exe is not validly signed"));
    }
}
