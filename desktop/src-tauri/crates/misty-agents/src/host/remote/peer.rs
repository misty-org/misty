use std::path::{Path, PathBuf};

use interprocess::local_socket::traits::StreamCommon as _;

use crate::host::terminal::ipc::LocalStream;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeerClass {
    App,
    Tool,
    /// The owner's own `misty-agents host` commands.
    Terminal,
    Bridge,
}

#[derive(Debug, Clone)]
pub(crate) struct Peer {
    pub class: PeerClass,
    pub pid: Option<u32>,
    pub exe: PathBuf,
}

#[derive(Debug, Clone)]
pub(crate) struct PeerPolicy {
    pub folder: PathBuf,
    pub agents_exe: PathBuf,
    pub own_exe: PathBuf,
}

impl PeerPolicy {
    pub(crate) fn for_this_program() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
        let folder = exe
            .parent()
            .ok_or("the host's program has no folder")?
            .to_path_buf();
        #[cfg(windows)]
        if let Some(source) = windows::app_folder(&folder) {
            if let Some(name) = exe.file_name() {
                return Ok(Self {
                    agents_exe: source.join(name),
                    folder: source,
                    own_exe: exe,
                });
            }
        }
        Ok(Self {
            folder,
            agents_exe: exe.clone(),
            own_exe: exe,
        })
    }

    fn is_own_program(&self, exe: &Path) -> bool {
        if exe.parent() == Some(self.folder.as_path()) {
            return true;
        }
        #[cfg(target_os = "macos")]
        if exe.extension().and_then(|ext| ext.to_str()) == Some("app") {
            if self.folder.starts_with(exe) {
                return true;
            }
            if cfg!(debug_assertions)
                && exe.parent() == Some(self.folder.join("misty-dev-apps").as_path())
            {
                return true;
            }
        }
        false
    }

    pub(crate) fn classify(
        &self,
        exe: &Path,
        argv: Option<&[String]>,
    ) -> Result<PeerClass, String> {
        let exe = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
        if !self.is_own_program(&exe) {
            return Err(format!(
                "{} is not one of Misty's own programs",
                exe.display()
            ));
        }
        if exe != self.agents_exe {
            if cfg!(target_os = "linux") && !cfg!(debug_assertions) && !is_the_app(&exe) {
                return Err(format!("{} isn't Misty's app", exe.display()));
            }
            return Ok(PeerClass::App);
        }
        let mode = argv
            .filter(|argv| argv.get(1).is_some_and(|arg| arg == "host"))
            .and_then(|argv| argv.get(2))
            .map(String::as_str);
        Ok(match mode {
            Some("bridge") => PeerClass::Bridge,
            Some("sign-out" | "status" | "remote-control" | "stop" | "ssh" | "chats") => {
                PeerClass::Terminal
            }
            _ => PeerClass::Tool,
        })
    }
}

/// Linux programs carry no signature to check, and the folder may be one like /usr/bin.
fn is_the_app(exe: &Path) -> bool {
    exe.file_name().is_some_and(|name| name == "misty-desktop")
}

/// What Misty started, such as an agent's command, gets less than the same program would from its owner.
fn narrowed(class: PeerClass, started_by_misty: bool, started_by_host: bool) -> PeerClass {
    match class {
        PeerClass::Terminal | PeerClass::Bridge if started_by_misty => PeerClass::Tool,
        PeerClass::App if cfg!(target_os = "linux") && started_by_host => PeerClass::Tool,
        class => class,
    }
}

pub(crate) fn same_user(stream: &LocalStream) -> Result<(), String> {
    let creds = stream
        .peer_creds()
        .map_err(|error| format!("can't tell who connected: {error}"))?;
    #[cfg(unix)]
    {
        let own = unsafe { libc::geteuid() };
        if creds.euid() != Some(own) {
            return Err(format!(
                "a process of another user ({:?}) connected",
                creds.euid()
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = creds;
    Ok(())
}

pub(crate) fn check(stream: &LocalStream, policy: &PeerPolicy) -> Result<Peer, String> {
    let creds = stream
        .peer_creds()
        .map_err(|error| format!("can't tell who connected: {error}"))?;
    #[cfg(unix)]
    {
        let own = unsafe { libc::geteuid() };
        if creds.euid() != Some(own) {
            return Err(format!(
                "a process of another user ({:?}) connected",
                creds.euid()
            ));
        }
    }
    let (pid, exe, argv) = identify(stream, &creds)?;
    let class = narrowed(
        policy.classify(&exe, argv.as_deref())?,
        crate::host::sign_in::guard::started_by_misty(pid),
        crate::host::sign_in::guard::started_by_host(pid),
    );
    Ok(Peer {
        class,
        pid: Some(pid),
        exe,
    })
}

#[cfg(target_os = "macos")]
type Identified = (u32, PathBuf, Option<Vec<String>>);

#[cfg(target_os = "macos")]
fn identify(
    stream: &LocalStream,
    _creds: &interprocess::local_socket::PeerCreds,
) -> Result<Identified, String> {
    use std::os::fd::{AsFd as _, AsRawFd as _};
    let LocalStream::UdSocket(socket) = stream;
    let guest = signed::Guest::of_socket(socket.as_fd().as_raw_fd())?;
    let argv = crate::host::terminal::platform::process_argv(guest.pid);
    guest.still_running()?;
    Ok((guest.pid, guest.path, argv))
}

#[cfg(windows)]
fn identify(
    _stream: &LocalStream,
    creds: &interprocess::local_socket::PeerCreds,
) -> Result<(u32, PathBuf, Option<Vec<String>>), String> {
    let pid = creds
        .pid()
        .and_then(|pid| u32::try_from(pid).ok())
        .ok_or("can't tell which process connected")?;
    let exe = executable_of(pid).ok_or_else(|| format!("can't find the program of pid {pid}"))?;
    windows::check_signer(&exe)?;
    Ok((pid, exe, None))
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_proc_cmdline(bytes: &[u8]) -> Option<Vec<String>> {
    let args: Vec<String> = bytes
        .split(|&byte| byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();
    (!args.is_empty()).then_some(args)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn identify(
    _stream: &LocalStream,
    creds: &interprocess::local_socket::PeerCreds,
) -> Result<(u32, PathBuf, Option<Vec<String>>), String> {
    let pid = creds
        .pid()
        .and_then(|pid| u32::try_from(pid).ok())
        .ok_or("can't tell which process connected")?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe"))
        .map_err(|_| format!("can't find the program of pid {pid}"))?;
    #[cfg(target_os = "linux")]
    let argv = std::fs::read(format!("/proc/{pid}/cmdline"))
        .ok()
        .and_then(|bytes| parse_proc_cmdline(&bytes));
    #[cfg(not(target_os = "linux"))]
    let argv = None;
    Ok((pid, exe, argv))
}

#[cfg(target_os = "macos")]
mod signed {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use core_foundation::base::{CFType, TCFType};
    use core_foundation::data::CFData;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::string::{CFString, CFStringRef};
    use security_framework::os::macos::code_signing::{
        Flags, GuestAttributes, SecCode, SecRequirement,
    };

    const SIGNING_INFORMATION: u32 = 1 << 1;
    const UNSIGNED: i32 = -67062;
    const AUDIT_TOKEN_WORDS: usize = 8;
    const AUDIT_TOKEN_PID: usize = 5;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecCodeCopySigningInformation(
            code: security_framework_sys::code_signing::SecStaticCodeRef,
            flags: u32,
            information: *mut CFDictionaryRef,
        ) -> i32;
        static kSecCodeInfoTeamIdentifier: CFStringRef;
    }

    pub(super) fn own_team() -> Option<&'static str> {
        static TEAM: OnceLock<Option<String>> = OnceLock::new();
        TEAM.get_or_init(|| {
            SecCode::for_self(Flags::NONE)
                .ok()
                .and_then(|code| team_of(&code))
        })
        .as_deref()
    }

    fn team_of(code: &SecCode) -> Option<String> {
        let mut information: CFDictionaryRef = std::ptr::null();
        // SAFETY: a SecCodeRef is accepted where a SecStaticCodeRef is asked for, and the dictionary is returned retained.
        let status = unsafe {
            SecCodeCopySigningInformation(
                code.as_concrete_TypeRef().cast(),
                SIGNING_INFORMATION,
                &mut information,
            )
        };
        if status != 0 || information.is_null() {
            return None;
        }
        // SAFETY: the dictionary was created for this call and is released when this wrapper drops.
        let information: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_create_rule(information) };
        // SAFETY: the key is a constant string owned by the Security framework.
        let key = unsafe { CFString::wrap_under_get_rule(kSecCodeInfoTeamIdentifier) };
        let team = information.find(&key)?;
        team.downcast::<CFString>().map(|team| team.to_string())
    }

    pub(super) fn requirement() -> Option<String> {
        own_team().map(requirement_for)
    }

    pub(super) fn requirement_for(team: &str) -> String {
        format!("anchor apple generic and certificate leaf[subject.OU] = \"{team}\"")
    }

    pub(super) fn still_the_same(status: i32) -> bool {
        status == 0 || status == UNSIGNED
    }

    pub(super) struct Guest {
        code: SecCode,
        pub pid: u32,
        pub path: PathBuf,
    }

    impl Guest {
        pub(super) fn of_socket(fd: std::os::fd::RawFd) -> Result<Self, String> {
            let mut token = [0_u32; AUDIT_TOKEN_WORDS];
            let mut len = std::mem::size_of_val(&token) as libc::socklen_t;
            // SAFETY: getsockopt writes at most len bytes of the peer's audit token into the live array.
            let read = unsafe {
                libc::getsockopt(
                    fd,
                    libc::SOL_LOCAL,
                    libc::LOCAL_PEERTOKEN,
                    token.as_mut_ptr().cast(),
                    &mut len,
                )
            };
            if read != 0 || len as usize != std::mem::size_of_val(&token) {
                return Err("can't read who connected".into());
            }
            let pid = token[AUDIT_TOKEN_PID];
            let bytes: Vec<u8> = token.iter().flat_map(|word| word.to_ne_bytes()).collect();
            let data = CFData::from_buffer(&bytes);
            let mut attributes = GuestAttributes::new();
            attributes.set_audit_token(data.as_concrete_TypeRef());
            let code = SecCode::copy_guest_with_attribues(None, &attributes, Flags::NONE).map_err(
                |error| format!("pid {pid} isn't running code the system knows: {error}"),
            )?;
            let guest = Self {
                path: code
                    .path(Flags::NONE)
                    .ok()
                    .and_then(|url| url.to_path())
                    .ok_or_else(|| format!("can't find the program of pid {pid}"))?,
                code,
                pid,
            };
            guest.still_running()?;
            Ok(guest)
        }

        pub(super) fn still_running(&self) -> Result<(), String> {
            match requirement() {
                Some(requirement) => {
                    let requirement: SecRequirement = requirement
                        .parse()
                        .map_err(|error| format!("Misty's signing requirement: {error}"))?;
                    self.code
                        .check_validity(Flags::NONE, &requirement)
                        .map_err(|error| {
                            format!("{} isn't signed as Misty is: {error}", self.path.display())
                        })
                }
                None => unsigned(&self.code, &self.path),
            }
        }
    }

    fn unsigned(code: &SecCode, path: &std::path::Path) -> Result<(), String> {
        // SAFETY: the code object is live, and a null requirement asks only that its signature still hold.
        let status = unsafe {
            security_framework_sys::code_signing::SecCodeCheckValidity(
                code.as_concrete_TypeRef(),
                0,
                std::ptr::null_mut(),
            )
        };
        if still_the_same(status) {
            Ok(())
        } else {
            Err(format!(
                "{} changed or ended since it connected ({status})",
                path.display()
            ))
        }
    }
}

#[cfg(windows)]
fn executable_of(pid: u32) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut path = vec![0_u16; 32_768];
    let mut len = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(process) };
    if ok == 0 {
        return None;
    }
    String::from_utf16(&path[..len as usize])
        .ok()
        .map(PathBuf::from)
}

#[cfg(windows)]
mod windows {
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Security::Cryptography::{
        CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE,
    };
    use windows_sys::Win32::Security::WinTrust::{
        WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
        WTD_UI_NONE,
    };

    pub(super) fn signer_of(exe: &Path) -> Option<String> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut file = WINTRUST_FILE_INFO {
            cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: wide.as_ptr(),
            hFile: std::ptr::null_mut(),
            pgKnownSubject: std::ptr::null_mut(),
        };
        // SAFETY: WINTRUST_DATA is plain data; every field the call reads is set below.
        let mut data: WINTRUST_DATA = unsafe { std::mem::zeroed() };
        data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous = WINTRUST_DATA_0 { pFile: &mut file };
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: data, file and the path they point at stay alive for both calls.
        let trusted = unsafe {
            WinVerifyTrust(
                -1_isize as HWND,
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            )
        } == 0;
        let mut name = None;
        if trusted {
            // SAFETY: the state data belongs to the verification above and is closed below.
            unsafe {
                let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
                let signer = if provider.is_null() {
                    std::ptr::null_mut()
                } else {
                    WTHelperGetProvSignerFromChain(provider, 0, 0, 0)
                };
                if !signer.is_null()
                    && (*signer).csCertChain > 0
                    && !(*signer).pasCertChain.is_null()
                {
                    let cert = (*(*signer).pasCertChain).pCert;
                    let mut buffer = vec![0_u16; 512];
                    let len = CertGetNameStringW(
                        cert,
                        CERT_NAME_SIMPLE_DISPLAY_TYPE,
                        0,
                        std::ptr::null(),
                        buffer.as_mut_ptr(),
                        buffer.len() as u32,
                    );
                    if len > 1 {
                        name = String::from_utf16(&buffer[..len as usize - 1]).ok();
                    }
                }
            }
        }
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: closes the state the first call opened.
        unsafe {
            WinVerifyTrust(
                -1_isize as HWND,
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            );
        }
        name
    }

    fn own_signer() -> Option<&'static str> {
        static SIGNER: OnceLock<Option<String>> = OnceLock::new();
        SIGNER
            .get_or_init(|| std::env::current_exe().ok().and_then(|exe| signer_of(&exe)))
            .as_deref()
    }

    pub(super) fn check_signer(exe: &Path) -> Result<(), String> {
        match own_signer() {
            Some(own) => match signer_of(exe) {
                Some(theirs) if theirs == own => Ok(()),
                _ => Err(format!("{} isn't signed as Misty is", exe.display())),
            },
            None => Ok(()),
        }
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "the host reads the note beside its own copy, in its own folder under LOCALAPPDATA"
    )]
    pub(super) fn app_folder(own_folder: &Path) -> Option<PathBuf> {
        let source = std::fs::read_to_string(
            own_folder.join(misty_core::protocol::login_item::APP_FOLDER_FILE),
        )
        .ok()?;
        let source = PathBuf::from(source.trim());
        let source = std::fs::canonicalize(&source).unwrap_or(source);
        match own_signer() {
            Some(own) => {
                let app = std::fs::read_dir(&source).ok()?.flatten().find(|entry| {
                    entry
                        .path()
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
                        && signer_of(&entry.path()).as_deref() == Some(own)
                });
                app.map(|_| source)
            }
            None => Some(source),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> PeerPolicy {
        PeerPolicy {
            folder: PathBuf::from("/Applications/Misty.app/Contents/MacOS"),
            agents_exe: PathBuf::from("/Applications/Misty.app/Contents/MacOS/misty-agents"),
            own_exe: PathBuf::from("/Applications/Misty.app/Contents/MacOS/misty-agents"),
        }
    }

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_build_signed_by_a_team_asks_its_peers_for_the_same_team_and_a_dev_build_for_none() {
        assert_eq!(
            signed::requirement_for("ABCDE12345"),
            "anchor apple generic and certificate leaf[subject.OU] = \"ABCDE12345\""
        );
        assert_eq!(signed::own_team(), None, "a test build carries no team");
        assert_eq!(signed::requirement(), None);
        assert!(signed::still_the_same(0));
        assert!(
            signed::still_the_same(-67062),
            "an unsigned dev build still works"
        );
        assert!(
            !signed::still_the_same(-67061),
            "a signature that no longer holds"
        );
        assert!(!signed::still_the_same(-67065), "a process that is gone");
    }

    #[test]
    fn misty_itself_is_the_app() {
        assert_eq!(
            policy().classify(
                Path::new("/Applications/Misty.app/Contents/MacOS/Misty"),
                None
            ),
            Ok(PeerClass::App)
        );
    }

    #[test]
    fn programs_from_anywhere_else_are_refused() {
        assert!(policy()
            .classify(Path::new("/usr/local/bin/claude"), None)
            .is_err());
        assert!(policy().classify(Path::new("/tmp/Misty"), None).is_err());
    }

    #[test]
    fn misty_agents_is_a_tool_unless_it_bridges() {
        let exe = Path::new("/Applications/Misty.app/Contents/MacOS/misty-agents");
        assert_eq!(
            policy().classify(exe, Some(&argv(&["misty-agents", "host"]))),
            Ok(PeerClass::Tool)
        );
        assert_eq!(policy().classify(exe, None), Ok(PeerClass::Tool));
        assert_eq!(
            policy().classify(
                exe,
                Some(&argv(&[
                    "misty-agents",
                    "host",
                    "bridge",
                    "--session",
                    "a-1"
                ]))
            ),
            Ok(PeerClass::Bridge)
        );
    }

    #[test]
    fn only_the_owners_commands_that_ask_a_running_host_count_as_a_terminal() {
        let exe = Path::new("/Applications/Misty.app/Contents/MacOS/misty-agents");
        let class = |args: &[&str]| policy().classify(exe, Some(&argv(args)));
        for mode in ["sign-out", "status", "remote-control", "stop", "chats"] {
            assert_eq!(
                class(&["misty-agents", "host", mode]),
                Ok(PeerClass::Terminal)
            );
        }
        for args in [
            &["misty-agents", "host", "sign-in"][..],
            &["misty-agents", "host", "folder", "allow"],
            &["misty-agents", "status"],
            &["misty-agents", "run", "host", "status"],
        ] {
            assert_eq!(class(args), Ok(PeerClass::Tool));
        }
    }

    #[test]
    fn what_misty_started_never_gets_the_owners_or_another_devices_access() {
        for class in [PeerClass::Terminal, PeerClass::Bridge] {
            assert_eq!(narrowed(class, true, true), PeerClass::Tool);
            assert_eq!(narrowed(class, false, false), class);
        }
        let app = if cfg!(target_os = "linux") {
            PeerClass::Tool
        } else {
            PeerClass::App
        };
        assert_eq!(narrowed(PeerClass::App, true, true), app);
        assert_eq!(narrowed(PeerClass::App, true, false), PeerClass::App);
        assert!(is_the_app(Path::new("/usr/bin/misty-desktop")));
        assert!(!is_the_app(Path::new("/usr/bin/python3")));
    }

    #[test]
    fn linux_proc_cmdline_parsing_classifies_bridge_and_tool() {
        let exe = Path::new("/Applications/Misty.app/Contents/MacOS/misty-agents");
        let bridge_argv =
            parse_proc_cmdline(b"/usr/bin/misty-agents\0host\0bridge\0--session\0s1\0").unwrap();
        assert_eq!(
            policy().classify(exe, Some(&bridge_argv)),
            Ok(PeerClass::Bridge)
        );
        let tool_argv = parse_proc_cmdline(b"/usr/bin/misty-agents\0host\0start\0").unwrap();
        assert_eq!(
            policy().classify(exe, Some(&tool_argv)),
            Ok(PeerClass::Tool)
        );
        assert_eq!(parse_proc_cmdline(b""), None);
    }
}
