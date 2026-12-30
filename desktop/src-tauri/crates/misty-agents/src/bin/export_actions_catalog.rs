use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

    if args.iter().any(|a| a == "--stdout") {
        print!("{}", misty_agents::tools::export_actions_json());
        return ExitCode::SUCCESS;
    }

    if args.iter().any(|a| a == "--check") {
        match misty_agents::tools::check_generated_files(manifest_dir) {
            Ok(()) => {
                println!("All generated catalog files are up to date.");
                return ExitCode::SUCCESS;
            }
            Err(drifted) => {
                eprintln!("Generated action catalog files are out of date:");
                for item in drifted {
                    eprintln!("  - {item}");
                }
                eprintln!(
                    "Regenerate with: cargo run --manifest-path misty/desktop/src-tauri/Cargo.toml -p misty-agents --bin export_actions_catalog"
                );
                return ExitCode::FAILURE;
            }
        }
    }

    match misty_agents::tools::write_generated_files(manifest_dir) {
        Ok(paths) => {
            for path in paths {
                println!("wrote {}", path.display());
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
