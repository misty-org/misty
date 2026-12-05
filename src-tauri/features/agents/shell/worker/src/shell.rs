use std::ffi::OsString;

use brush_builtins::{BuiltinSet, ShellBuilderExt};
use brush_core::{ProfileLoadBehavior, RcLoadBehavior, Shell};

const USAGE_ERROR: i32 = 2;

enum Asked {
    Command {
        command: String,
        arguments: Vec<String>,
    },
    Script {
        path: String,
        arguments: Vec<String>,
    },
    Stdin,
}

fn text(arg: &OsString) -> Result<String, String> {
    arg.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "an argument isn't valid text".to_owned())
}

fn parse(args: &[OsString]) -> Result<Asked, String> {
    let rest = args.get(1..).unwrap_or_default();
    match rest.first().map(|arg| arg.to_string_lossy()) {
        None => Ok(Asked::Stdin),
        Some(first) if first == "-c" => {
            let command = rest.get(1).ok_or("-c needs a command")?;
            Ok(Asked::Command {
                command: text(command)?,
                arguments: rest.iter().skip(2).map(text).collect::<Result<_, _>>()?,
            })
        }
        Some(first) if first.starts_with('-') && first != "-" => {
            Err(format!("{first}: not an option here"))
        }
        Some(_) => Ok(Asked::Script {
            path: text(&rest[0])?,
            arguments: rest.iter().skip(1).map(text).collect::<Result<_, _>>()?,
        }),
    }
}

async fn run_asked(asked: Asked) -> Result<i32, brush_core::Error> {
    let builder = Shell::builder()
        .default_builtins(BuiltinSet::BashMode)
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .shell_name("sh".to_owned());
    let result = match asked {
        Asked::Command { command, arguments } => {
            let mut shell = builder
                .command_string_mode(true)
                .shell_args(arguments)
                .build()
                .await?;
            shell.run_dash_c_command(command).await?
        }
        Asked::Script { path, arguments } => {
            let mut shell = builder.build().await?;
            shell.run_script(path, arguments.iter()).await?
        }
        Asked::Stdin => {
            let mut source = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut source)?;
            let mut shell = builder.command_string_mode(true).build().await?;
            shell.run_dash_c_command(source).await?
        }
    };
    Ok(i32::from(u8::from(result.exit_code)))
}

pub fn run(args: &[OsString]) -> i32 {
    let asked = match parse(args) {
        Ok(asked) => asked,
        Err(message) => {
            eprintln!("sh: {message}");
            return USAGE_ERROR;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("sh: {error}");
            return 1;
        }
    };
    match runtime.block_on(run_asked(asked)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("sh: {error}");
            1
        }
    }
}

fn null_input() -> std::io::Result<std::fs::File> {
    std::fs::File::open(if cfg!(windows) { "NUL" } else { "/dev/null" })
}

async fn run_with(
    command: String,
    stdout: std::io::PipeWriter,
    stderr: std::io::PipeWriter,
) -> Result<i32, brush_core::Error> {
    let mut shell = Shell::builder()
        .default_builtins(BuiltinSet::BashMode)
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .shell_name("sh".to_owned())
        .command_string_mode(true)
        .build()
        .await?;
    let files = shell.open_files_mut();
    files.set_fd(0, null_input()?.into());
    files.set_fd(1, stdout.into());
    files.set_fd(2, stderr.into());
    let result = shell.run_dash_c_command(command).await?;
    Ok(i32::from(u8::from(result.exit_code)))
}

pub fn run_command(
    command: String,
    stdout: std::io::PipeWriter,
    stderr: std::io::PipeWriter,
) -> i32 {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return 1,
    };
    runtime
        .block_on(run_with(command, stdout, stderr))
        .unwrap_or(1)
}
