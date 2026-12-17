#[cfg(panic = "abort")]
compile_error!(
    "Misty needs panics to unwind: with panic=abort, one failed agent run closes the whole browser."
);

pub(crate) mod browser_log;
pub mod engine_modes;
pub mod host_lookup;
pub mod local_runs;
pub mod local_tools;
pub(crate) mod run_ledger;
pub(crate) mod session_mcp;
pub mod run_notices;
pub(crate) mod run_steps;
pub(crate) mod run_taint;
pub(crate) mod step_pictures;
pub(crate) mod take_over;
pub(crate) mod tool_gate;
pub(crate) mod worker_target;
pub(crate) mod tool_journal;
pub(crate) mod tool_policy;
pub(crate) mod tool_question;
pub(crate) mod turn_rewind;
mod turn_snapshots;
mod untrusted;
pub(crate) mod windows;
#[cfg(desktop)]
pub(crate) mod workflow_files;

#[cfg(test)]
mod tests {
    #[test]
    fn no_build_profile_makes_panics_abort() {
        let manifest = include_str!("../../../Cargo.toml");
        assert!(manifest.contains("[profile.release]"));
        let mut section = "";
        for line in manifest.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line;
                continue;
            }
            let app_profile = [
                "[profile.dev",
                "[profile.release",
                "[profile.test",
                "[profile.bench",
            ]
            .iter()
            .any(|name| section.starts_with(name));
            assert!(
                !(app_profile && line.starts_with("panic") && line.contains('=')),
                "Cargo.toml sets {line} in {section}, and a failed run has to stay inside its task"
            );
        }
        assert!(cfg!(panic = "unwind"));
    }
}
