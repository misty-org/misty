use std::io::{self, Read, Write};

use agents_link::{ChannelReader, ChannelWriter, Priority, Service};

const MOST_DOCUMENT_REQUEST: usize = 8 * 1024;
const MOST_DOCUMENT_BYTES: usize = 50 * 1024 * 1024;
const MOST_TEXT_FILE: usize = 40 * 1024 * 1024;
const MOST_NAME: usize = 1024;

pub fn run() -> i32 {
    let output = answers();
    agents_link::serve(io::stdin(), output, |service, priority, reader, writer| {
        take_priority(priority);
        match service {
            Service::Models => models_helper::serve(reader, writer),
            Service::Hearing => speech_helper::serve(reader, writer),
            Service::ReadPage => read_page(reader, writer),
            Service::ReadDocument => read_document(reader, writer),
            Service::DocumentText => document_text(reader, writer),
            Service::Command => {}
        }
    });
    0
}

fn take_all(reader: &mut ChannelReader, most: usize) -> Option<Vec<u8>> {
    let mut input = Vec::new();
    reader.take(most as u64 + 1).read_to_end(&mut input).ok()?;
    (input.len() <= most).then_some(input)
}

fn answer(mut writer: ChannelWriter, bytes: &[u8]) {
    if writer.write_all(bytes).is_ok() {
        let _ = writer.finish();
    }
}

fn read_page(mut reader: ChannelReader, writer: ChannelWriter) {
    let Some(input) = take_all(&mut reader, page_text::protocol::MAX_INPUT_BYTES) else {
        return;
    };
    #[cfg(debug_assertions)]
    if let Some(reply) = readers::probe::run(&input) {
        return answer(writer, reply.as_bytes());
    }
    answer(writer, &readers::read_page(&input));
}

fn read_document(mut reader: ChannelReader, writer: ChannelWriter) {
    let Some(input) = take_all(&mut reader, 4 + MOST_DOCUMENT_REQUEST + MOST_DOCUMENT_BYTES) else {
        return;
    };
    let Some(length) = input
        .get(..4)
        .map(|head| u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize)
        .filter(|length| *length <= MOST_DOCUMENT_REQUEST && 4 + length <= input.len())
    else {
        return;
    };
    if let Some(json) = readers::read_document_json(&input[4..4 + length], &input[4 + length..]) {
        answer(writer, &json);
    }
}

fn document_text(mut reader: ChannelReader, writer: ChannelWriter) {
    let Some(input) = take_all(&mut reader, 2 + MOST_NAME + MOST_TEXT_FILE) else {
        return;
    };
    let Some(length) = input
        .get(..2)
        .map(|head| u16::from_le_bytes([head[0], head[1]]) as usize)
        .filter(|length| *length <= MOST_NAME && 2 + length <= input.len())
    else {
        return;
    };
    let Ok(name) = std::str::from_utf8(&input[2..2 + length]) else {
        return;
    };
    let text = readers::text::extract(name, &input[2 + length..]).unwrap_or_default();
    answer(writer, text.as_bytes());
}

#[cfg(target_os = "macos")]
fn take_priority(priority: Priority) {
    let class = match priority {
        Priority::Interactive => libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE,
        Priority::Normal => libc::qos_class_t::QOS_CLASS_USER_INITIATED,
        Priority::Background => libc::qos_class_t::QOS_CLASS_BACKGROUND,
    };
    // SAFETY: sets the calling thread's own scheduling class; touches no memory.
    unsafe {
        libc::pthread_set_qos_class_self_np(class, 0);
    }
}

#[cfg(windows)]
fn take_priority(priority: Priority) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_PRIORITY_HIGHEST,
        THREAD_PRIORITY_NORMAL,
    };
    let level = match priority {
        Priority::Interactive => THREAD_PRIORITY_HIGHEST,
        Priority::Normal => THREAD_PRIORITY_NORMAL,
        Priority::Background => THREAD_MODE_BACKGROUND_BEGIN,
    };
    // SAFETY: GetCurrentThread is a pseudo-handle to the calling thread, valid for this call.
    unsafe {
        SetThreadPriority(GetCurrentThread(), level);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn take_priority(_priority: Priority) {}

#[cfg(unix)]
pub(crate) fn answers() -> Box<dyn Write + Send> {
    use std::os::fd::FromRawFd;
    // SAFETY: fcntl only copies the process's own stdout descriptor, closed on exec so no command inherits it.
    let kept = unsafe { libc::fcntl(libc::STDOUT_FILENO, libc::F_DUPFD_CLOEXEC, 3) };
    // SAFETY: dup2 points the stdout descriptor at stderr; both are the process's own descriptors.
    if kept < 0 || unsafe { libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) } < 0 {
        return Box::new(io::stdout());
    }
    // SAFETY: `kept` is a fresh descriptor from dup that nothing else owns or closes.
    Box::new(unsafe { std::fs::File::from_raw_fd(kept) })
}

#[cfg(windows)]
pub(crate) fn answers() -> Box<dyn Write + Send> {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::System::Console::{
        GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    // SAFETY: reads and swaps the process's own standard handles; the kept handle is owned here
    // from now on, since stdout no longer points at it.
    unsafe {
        let kept = GetStdHandle(STD_OUTPUT_HANDLE);
        if kept.is_null() || SetStdHandle(STD_OUTPUT_HANDLE, GetStdHandle(STD_ERROR_HANDLE)) == 0 {
            return Box::new(io::stdout());
        }
        Box::new(std::fs::File::from_raw_handle(kept))
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn answers() -> Box<dyn Write + Send> {
    Box::new(io::stdout())
}
