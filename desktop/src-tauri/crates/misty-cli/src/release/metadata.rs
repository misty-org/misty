use std::{fs, path::Path};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::{artifacts, process::CommandSpec, workspace::Workspace};

const TOTAL_BUDGET: u64 = 120 * 1024 * 1024;
const JAVASCRIPT_BUDGET: u64 = 45 * 1024 * 1024;
const CHUNK_BUDGET: u64 = 3 * 1024 * 1024;

#[derive(Debug, Serialize)]
struct BundleReport {
    generated_at: String,
    files: usize,
    total_bytes: u64,
    javascript_bytes: u64,
    largest_javascript: Vec<BundleFile>,
    budgets: BundleBudgets,
}

#[derive(Debug, Serialize)]
struct BundleFile {
    file: String,
    bytes: u64,
}

#[derive(Debug, Serialize)]
struct BundleBudgets {
    total_bytes: u64,
    javascript_bytes: u64,
    single_javascript_bytes: u64,
}

#[derive(Debug, Deserialize)]
struct CycloneDx {
    #[serde(default)]
    components: Vec<Component>,
}

#[derive(Debug, Deserialize)]
struct Component {
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    purl: String,
    #[serde(default)]
    licenses: Vec<LicenseEntry>,
}

#[derive(Debug, Deserialize)]
struct LicenseEntry {
    license: Option<License>,
    expression: Option<String>,
}

#[derive(Debug, Deserialize)]
struct License {
    id: Option<String>,
    name: Option<String>,
}

pub fn generate(workspace: &Workspace, output: &Path) -> Result<()> {
    fs::create_dir_all(output)?;
    bundle_report(&workspace.misty.join("dist"), output)?;
    web_sbom(workspace, output)?;
    rust_sbom(workspace, output)?;
    Ok(())
}

fn bundle_report(dist: &Path, output: &Path) -> Result<()> {
    let files = artifacts::files_under(dist)?;
    let mut javascript = files
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "js"))
        .map(|path| {
            Ok(BundleFile {
                file: path
                    .strip_prefix(dist)?
                    .to_string_lossy()
                    .replace('\\', "/"),
                bytes: fs::metadata(path)?.len(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    javascript.sort_by_key(|file| std::cmp::Reverse(file.bytes));
    let total_bytes = files
        .iter()
        .map(fs::metadata)
        .collect::<std::io::Result<Vec<_>>>()?
        .iter()
        .map(fs::Metadata::len)
        .sum();
    let javascript_bytes = javascript.iter().map(|entry| entry.bytes).sum();
    let largest = javascript.first().map_or(0, |entry| entry.bytes);
    let report = BundleReport {
        generated_at: chrono::Utc::now().to_rfc3339(),
        files: files.len(),
        total_bytes,
        javascript_bytes,
        largest_javascript: javascript.into_iter().take(20).collect(),
        budgets: BundleBudgets {
            total_bytes: TOTAL_BUDGET,
            javascript_bytes: JAVASCRIPT_BUDGET,
            single_javascript_bytes: CHUNK_BUDGET,
        },
    };
    fs::write(
        output.join("bundle-size.json"),
        format!("{}\n", serde_json::to_string_pretty(&report)?),
    )?;
    if total_bytes > TOTAL_BUDGET || javascript_bytes > JAVASCRIPT_BUDGET || largest > CHUNK_BUDGET
    {
        bail!("production bundle exceeded its release size budget");
    }
    Ok(())
}

fn web_sbom(workspace: &Workspace, output: &Path) -> Result<()> {
    let sbom = output.join("misty-web.cdx.json");
    CommandSpec::new(crate::process::npm())
        .args([
            "exec",
            "cyclonedx-npm",
            "--",
            "--package-lock-only",
            "--ignore-npm-errors",
            "--omit",
            "dev",
            "--output-reproducible",
            "--validate",
            "--output-file",
        ])
        .arg(sbom.as_os_str())
        .arg(workspace.misty.join("package.json").as_os_str())
        .run(&workspace.misty)?;
    let mut bom: CycloneDx = serde_json::from_slice(&fs::read(&sbom)?)?;
    bom.components
        .sort_by(|left, right| (&left.name, &left.version).cmp(&(&right.name, &right.version)));
    let mut notices = vec![
        "# Misty third-party software notices".to_owned(),
        String::new(),
        "| Package | Version | License | Package URL |".to_owned(),
        "| --- | --- | --- | --- |".to_owned(),
    ];
    for component in bom.components {
        let licenses = component
            .licenses
            .into_iter()
            .filter_map(|entry| {
                entry
                    .license
                    .and_then(|license| license.id.or(license.name))
                    .or(entry.expression)
            })
            .collect::<Vec<_>>();
        let license_label = if licenses.is_empty() {
            "Not declared".to_owned()
        } else {
            licenses.join(", ")
        };
        notices.push(format!(
            "| {} | {} | {} | {} |",
            escape(&component.name),
            escape(&component.version),
            escape(&license_label),
            escape(&component.purl)
        ));
    }
    fs::write(
        output.join("THIRD_PARTY_NOTICES.md"),
        format!("{}\n", notices.join("\n")),
    )?;
    Ok(())
}

fn rust_sbom(workspace: &Workspace, output: &Path) -> Result<()> {
    CommandSpec::new("cargo")
        .args([
            "cyclonedx",
            "--manifest-path",
            "desktop/src-tauri/Cargo.toml",
            "--format",
            "json",
        ])
        .run(&workspace.misty)?;
    let generated = fs::read_dir(workspace.misty.join("desktop/src-tauri"))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().contains(".cdx."))
        })
        .context("cargo cyclonedx did not create a Rust SBOM")?;
    fs::copy(&generated, output.join("misty-rust.cdx.json"))?;
    let members = walkdir::WalkDir::new(workspace.misty.join("desktop/src-tauri"))
        .into_iter()
        .filter_entry(|entry| entry.file_name() != "target" && entry.file_name() != "node_modules")
        .filter_map(Result::ok)
        .map(walkdir::DirEntry::into_path)
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".cdx.json"))
        });
    for sbom in members {
        fs::remove_file(sbom)?;
    }
    Ok(())
}

fn escape(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::tests::app;

    #[test]
    fn metadata_reports_the_bundle_and_both_sboms() {
        let app = app("1.2.3");
        app.fake.write("dist/assets/big.js", &"a".repeat(30));
        app.fake.write("dist/assets/small.js", "b");
        app.fake.write("dist/index.html", "<html>");
        let output = app.fake.path("out");
        app.fake.write(
            "out/misty-web.cdx.json",
            r#"{"components":[
                {"name":"zod","version":"3.0.0","purl":"pkg:npm/zod@3.0.0","licenses":[{"expression":"MIT OR Apache-2.0"}]},
                {"name":"a|b","version":"1.0.0","licenses":[{"license":{"name":"Custom\nLicense"}}]},
                {"name":"react","version":"18.0.0","purl":"pkg:npm/react@18.0.0","licenses":[{"license":{"id":"MIT"}},{"license":{}}]},
                {"name":"bare"}
            ]}"#,
        );
        app.fake.write(
            "desktop/src-tauri/misty-desktop.cdx.json",
            "{\"rust\":true}",
        );
        app.fake.write(
            "desktop/src-tauri/features/jobs/jobs.cdx.json",
            "{\"member\":true}",
        );

        generate(&app.workspace, &output).unwrap();

        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(output.join("bundle-size.json")).unwrap()).unwrap();
        assert_eq!(report["files"], 3);
        assert_eq!(report["javascript_bytes"], 31);
        assert_eq!(report["largest_javascript"][0]["file"], "assets/big.js");
        assert_eq!(report["budgets"]["single_javascript_bytes"], CHUNK_BUDGET);
        let notices = fs::read_to_string(output.join("THIRD_PARTY_NOTICES.md")).unwrap();
        let rows = notices.lines().skip(4).collect::<Vec<_>>();
        assert_eq!(
            rows,
            [
                "| a\\|b | 1.0.0 | Custom License |  |",
                "| bare |  | Not declared |  |",
                "| react | 18.0.0 | MIT | pkg:npm/react@18.0.0 |",
                "| zod | 3.0.0 | MIT OR Apache-2.0 | pkg:npm/zod@3.0.0 |",
            ]
        );
        assert_eq!(
            fs::read_to_string(output.join("misty-rust.cdx.json")).unwrap(),
            "{\"rust\":true}"
        );
        assert!(!app
            .fake
            .path("desktop/src-tauri/misty-desktop.cdx.json")
            .exists());
        assert!(!app
            .fake
            .path("desktop/src-tauri/features/jobs/jobs.cdx.json")
            .exists());
        assert!(app
            .fake
            .called("npm exec cyclonedx-npm -- --package-lock-only"));
        assert!(app
            .fake
            .called("cargo cyclonedx --manifest-path desktop/src-tauri/Cargo.toml --format json"));
    }

    #[test]
    fn a_rust_sbom_must_be_produced() {
        let app = app("1.2.3");
        let error = rust_sbom(&app.workspace, &app.fake.path("out")).unwrap_err();
        assert!(error.to_string().contains("did not create a Rust SBOM"));
    }

    #[test]
    fn an_oversized_bundle_is_refused_after_its_report() {
        let directory = tempfile::tempdir().unwrap();
        let dist = directory.path().join("dist");
        fs::create_dir_all(&dist).unwrap();
        let chunk = fs::File::create(dist.join("huge.js")).unwrap();
        chunk.set_len(CHUNK_BUDGET + 1).unwrap();
        let output = directory.path().join("out");
        fs::create_dir_all(&output).unwrap();
        assert!(bundle_report(&dist, &output)
            .unwrap_err()
            .to_string()
            .contains("size budget"));
        assert!(output.join("bundle-size.json").is_file());
    }
}
