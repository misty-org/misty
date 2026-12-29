#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
use std::path::Path;
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
use std::process::Command;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::process::Output;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use tracing::warn;

const DISABLE_SOUND_ENV: &str = "MISTY_HOST_DISABLE_SOUND";
#[cfg(any(windows, test))]
const WINDOWS_SOUND_PATH_ENV: &str = "MISTY_HOST_SOUND_PATH";

/// Which notification sound to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// Agent finished work (transitioned to Idle).
    Done,
    /// Agent needs input (transitioned to Blocked).
    Request,
}

impl From<misty_core::protocol::Sound> for Sound {
    fn from(sound: misty_core::protocol::Sound) -> Self {
        match sound {
            misty_core::protocol::Sound::Done => Self::Done,
            misty_core::protocol::Sound::Request => Self::Request,
        }
    }
}

/// Play a notification sound in a background thread.
/// Silently does nothing if sounds are off or no audio player is available.
pub fn play(sound: Sound, enabled: bool) {
    if cfg!(test) || !enabled || sound_playback_disabled_by_env() {
        return;
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let _ = sound;
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    std::thread::spawn(move || {
        let result = sound_file(sound)
            .map_err(|err| err.to_string())
            .and_then(|path| play_file(&path));
        if let Err(err) = result {
            warn!(sound = ?sound, err = %err, "sound playback failed");
        }
    });
}

fn sound_playback_disabled_by_env() -> bool {
    std::env::var_os(DISABLE_SOUND_ENV).is_some() || std::env::var_os("NEXTEST").is_some()
}

#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
fn sound_file(sound: Sound) -> std::io::Result<tempfile::TempPath> {
    use std::io::Write;

    let bytes: &[u8] = match sound {
        Sound::Done => include_bytes!("../sounds/warm_keys_falling.mp3"),
        Sound::Request => include_bytes!("../sounds/warm_keys_rising.mp3"),
    };
    let mut file = tempfile::Builder::new().suffix(".mp3").tempfile()?;
    file.write_all(bytes)?;
    Ok(file.into_temp_path())
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn play_file(path: &Path) -> Result<(), String> {
    match run_player(path) {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(playback_error(&output)),
        Err(err) => Err(err),
    }
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn playback_error(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    if stderr.is_empty() {
        format!("player exited with {}", output.status)
    } else {
        format!("player exited with {}: {stderr}", output.status)
    }
}

#[cfg(windows)]
fn run_player(path: &Path) -> Result<Output, String> {
    run_windows_player(path)
}

#[cfg(target_os = "macos")]
fn run_player(path: &Path) -> Result<Output, String> {
    Command::new("afplay")
        .arg(path)
        .output()
        .map_err(|e| format!("no audio player available: {e}"))
}

/// The first of these that is installed plays it, since Linux comes with no one player.
#[cfg(target_os = "linux")]
fn run_player(path: &Path) -> Result<Output, String> {
    const PLAYERS: [(&str, &[&str]); 5] = [
        ("paplay", &[]),
        ("pw-play", &[]),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "error"]),
        ("mpg123", &["-q"]),
        ("mpv", &["--no-video", "--really-quiet"]),
    ];
    let mut last = Err("no audio player is installed".to_owned());
    for (program, args) in PLAYERS {
        match Command::new(program).args(args).arg(path).output() {
            Ok(output) if output.status.success() => return Ok(output),
            Ok(output) => last = Ok(output),
            Err(_) => {}
        }
    }
    last
}

#[cfg(any(windows, test))]
fn windows_media_player_script() -> &'static str {
    r#"
$ErrorActionPreference = 'Stop'
$Path = [Environment]::GetEnvironmentVariable('MISTY_HOST_SOUND_PATH', 'Process')
if ([string]::IsNullOrWhiteSpace($Path)) { throw 'MISTY_HOST_SOUND_PATH is not set' }
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
$resolved = (Resolve-Path -LiteralPath $Path).ProviderPath
$script:player = [System.Windows.Media.MediaPlayer]::new()
$script:frame = [System.Windows.Threading.DispatcherFrame]::new()
$script:timer = [System.Windows.Threading.DispatcherTimer]::new()
$script:timer.Interval = [TimeSpan]::FromSeconds(15)
$script:failed = $null
$script:timedOut = $false
$script:player.add_MediaOpened({ $script:player.Play() })
$script:player.add_MediaEnded({ $script:frame.Continue = $false })
$script:player.add_MediaFailed({
    param($sender, $eventArgs)
    $script:failed = $eventArgs.ErrorException
    $script:frame.Continue = $false
})
$script:timer.add_Tick({
    $script:timedOut = $true
    $script:frame.Continue = $false
})
try {
    $script:player.Open([Uri]::new($resolved))
    $script:timer.Start()
    [System.Windows.Threading.Dispatcher]::PushFrame($script:frame)
} finally {
    $script:timer.Stop()
    $script:player.Close()
}
if ($script:failed) { throw "sound media failed: $($script:failed.Message)" }
if ($script:timedOut) { throw 'sound playback timed out' }
"#
}

/// Builds the same player script with a shorter timer for tests. Production
/// keeps the fixed 15 second bound in `windows_media_player_script`.
#[cfg(test)]
fn windows_media_player_script_with_timeout(timeout_seconds: u64) -> String {
    windows_media_player_script().replace(
        "FromSeconds(15)",
        &format!("FromSeconds({timeout_seconds})"),
    )
}

#[cfg(any(windows, test))]
fn windows_player_command(path: &Path, script: &str) -> Command {
    let mut command = crate::host::terminal::noninteractive_process::command("powershell.exe");
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .env(WINDOWS_SOUND_PATH_ENV, path);
    command
}

#[cfg(windows)]
fn run_windows_player(path: &Path) -> Result<Output, String> {
    windows_player_command(path, windows_media_player_script())
        .output()
        .map_err(|e| format!("Windows MediaPlayer playback failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_keys_falls_on_completion_and_rises_when_input_is_needed() {
        let rising: &[u8] = include_bytes!("../sounds/warm_keys_rising.mp3");
        let falling: &[u8] = include_bytes!("../sounds/warm_keys_falling.mp3");
        assert_ne!(rising, falling);
        for (event, expected) in [
            (misty_core::protocol::Sound::Done, falling),
            (misty_core::protocol::Sound::Request, rising),
        ] {
            let file = sound_file(event.into()).unwrap();
            let path = file.to_path_buf();
            assert_eq!(path.extension().unwrap(), "mp3");
            assert_eq!(std::fs::read(&path).unwrap(), expected);
            drop(file);
            assert!(!path.exists());
        }
    }

    #[test]
    fn windows_media_player_uses_process_environment_and_dispatcher() {
        let script = windows_media_player_script();
        let path = Path::new(r"C:\sound dir\döne.mp3");
        let command = windows_player_command(path, script);
        let env_path = command.get_envs().find_map(|(key, value)| {
            (key == std::ffi::OsStr::new(WINDOWS_SOUND_PATH_ENV))
                .then_some(value)
                .flatten()
        });

        assert!(script.contains("GetEnvironmentVariable('MISTY_HOST_SOUND_PATH', 'Process')"));
        assert!(!script.contains("param([string]$Path)"));
        assert!(script.contains("Resolve-Path -LiteralPath $Path"));
        assert!(script.contains("Dispatcher]::PushFrame"));
        assert!(script.contains("add_MediaEnded"));
        assert!(script.contains("add_MediaFailed"));
        assert!(script.contains("FromSeconds(15)"));
        assert!(windows_media_player_script_with_timeout(2).contains("FromSeconds(2)"));
        assert_eq!(env_path, Some(path.as_os_str()));
        assert!(!command.get_args().any(|arg| arg == path.as_os_str()));
    }

    #[cfg(windows)]
    #[test]
    fn windows_media_player_reports_invalid_media() {
        let path =
            std::env::temp_dir().join(format!("misty-host-sound-{}.mp3", std::process::id()));
        std::fs::write(&path, b"not an mp3").unwrap();
        let script = windows_media_player_script_with_timeout(2);
        // Whether the host media stack raises MediaFailed before the playback
        // timeout is environment-dependent, so use a short test-only timer and
        // accept either terminal error instead of the production 15 second wait.
        let output = windows_player_command(&path, &script).output().unwrap();
        let _ = std::fs::remove_file(path);

        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("sound media failed") || stderr.contains("sound playback timed out"),
            "stderr should report why playback stopped: {stderr}"
        );
    }
}
