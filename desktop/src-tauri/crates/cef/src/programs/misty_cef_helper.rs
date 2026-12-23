//! Chromium's child processes on macOS. Enters Chromium's sandbox before the
//! framework loads, and stops the process if it can't.

/// Watches the Misty that started this process. It can be killed or crash without telling anyone,
/// and a page must not go on running, or playing sound, without it.
#[cfg(target_os = "macos")]
struct Parent {
    queue: libc::c_int,
    pid: libc::pid_t,
}

#[cfg(target_os = "macos")]
impl Parent {
    /// Call before the sandbox, which may refuse to watch another process.
    fn watch() -> Self {
        // SAFETY: plain system calls. `kevent` reads one live struct and writes nothing.
        unsafe {
            let pid = libc::getppid();
            let queue = libc::kqueue();
            let mut change: libc::kevent = std::mem::zeroed();
            change.ident = pid as libc::uintptr_t;
            change.filter = libc::EVFILT_PROC;
            change.flags = libc::EV_ADD | libc::EV_ONESHOT;
            change.fflags = libc::NOTE_EXIT;
            let watching = queue >= 0
                && libc::kevent(queue, &change, 1, std::ptr::null_mut(), 0, std::ptr::null()) == 0;
            Self {
                queue: if watching { queue } else { -1 },
                pid,
            }
        }
    }

    /// Ends this process at once when Misty is gone, whatever Chromium is doing.
    fn follow(self) {
        std::thread::spawn(move || loop {
            // SAFETY: as above, with one live struct to write the event into.
            unsafe {
                if libc::getppid() != self.pid {
                    libc::_exit(0);
                }
                let mut event: libc::kevent = std::mem::zeroed();
                if self.queue < 0
                    || libc::kevent(
                        self.queue,
                        std::ptr::null(),
                        0,
                        &mut event,
                        1,
                        std::ptr::null(),
                    ) != 1
                {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                } else if event.flags & libc::EV_ERROR == 0 {
                    libc::_exit(0);
                }
            }
        });
    }
}

#[cfg(target_os = "macos")]
fn main() {
    let parent = Parent::watch();
    let code = {
        let args = cef::args::Args::new();
        let mut sandbox = cef::sandbox::Sandbox::new();
        sandbox.initialize(args.as_main_args());
        parent.follow();

        let exe = std::env::current_exe().expect("the helper has no path");
        let loader = cef::library_loader::LibraryLoader::new(&exe, true);
        if !loader.load() {
            eprintln!("The Chromium framework could not be loaded.");
            std::process::exit(1);
        }
        let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
        cef::execute_process(
            Some(args.as_main_args()),
            None::<&mut cef::App>,
            std::ptr::null_mut(),
        )
    };
    std::process::exit(code);
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This helper is only used on macOS.");
    std::process::exit(1);
}
