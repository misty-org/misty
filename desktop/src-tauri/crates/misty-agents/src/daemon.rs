use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use misty_core::protocol::worker::{ChannelReader, ChannelWriter, Service};

const MOST_COMMAND: usize = 64 * 1024;
const OUTPUT: u8 = 1;
const ERRORS: u8 = 2;
const EXIT: u8 = 3;
const DRAIN_WAIT: Duration = Duration::from_secs(2);

pub fn run() -> i32 {
    let output = super::worker::answers();
    misty_core::protocol::worker::serve(io::stdin(), output, |service, _, reader, writer| {
        if service == Service::Command {
            command(reader, writer);
        }
    });
    0
}

fn send(writer: &Mutex<ChannelWriter>, tag: u8, bytes: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(5 + bytes.len());
    frame.push(tag);
    frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(bytes);
    writer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .write_all(&frame)
}

fn forward(
    mut pipe: io::PipeReader,
    tag: u8,
    writer: Arc<Mutex<ChannelWriter>>,
    done: std::sync::mpsc::Sender<()>,
) {
    let _ = std::thread::Builder::new()
        .name("command output".into())
        .spawn(move || {
            let mut buffer = [0u8; 16 * 1024];
            while let Ok(read) = pipe.read(&mut buffer) {
                if read == 0 || send(&writer, tag, &buffer[..read]).is_err() {
                    break;
                }
            }
            let _ = done.send(());
        });
}

fn command(reader: ChannelReader, writer: ChannelWriter) {
    let mut text = String::new();
    if reader
        .take(MOST_COMMAND as u64 + 1)
        .read_to_string(&mut text)
        .is_err()
        || text.len() > MOST_COMMAND
    {
        return;
    }
    let Ok((out_reader, out_writer)) = io::pipe() else {
        return;
    };
    let Ok((err_reader, err_writer)) = io::pipe() else {
        return;
    };
    let writer = Arc::new(Mutex::new(writer));
    let (done, finished) = std::sync::mpsc::channel();
    forward(out_reader, OUTPUT, writer.clone(), done.clone());
    forward(err_reader, ERRORS, writer.clone(), done);
    let code = misty_core::shell::run_command(text, out_writer, err_writer);
    for _ in 0..2 {
        if finished.recv_timeout(DRAIN_WAIT).is_err() {
            break;
        }
    }
    if send(&writer, EXIT, &code.to_le_bytes()).is_ok() {
        let _ = writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .finish();
    }
}
