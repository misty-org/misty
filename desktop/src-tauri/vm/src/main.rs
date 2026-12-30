//! `misty-vm`: runs the small Linux computers that Bots and Build chats work in.
//!
//! misty-agents starts this program and talks to it in JSON lines ([`wire`]). It holds no rules of its own about what a
//! Bot may do: misty-agents decides that and asks only for what was allowed. Its machines never outlive it. When
//! misty-agents goes away, the input closes, and every machine is stopped.
//!
//!     misty-vm --msb PATH --krunfw PATH      with MSB_HOME naming the folder everything is kept in

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "this program is outside the workspace, and copies only the folders that misty-agents names"
)]

#[cfg(unix)]
mod desktop;
#[cfg(unix)]
mod files;
#[cfg(unix)]
mod machines;
#[cfg(unix)]
mod notes;
#[cfg(unix)]
mod wire;
#[cfg(unix)]
mod work;

#[cfg(not(unix))]
fn main() {
    eprintln!("misty-vm doesn't run on this system.");
    std::process::exit(2);
}

#[cfg(unix)]
fn main() {
    let mut given = std::env::args().skip(1);
    let (mut msb, mut krunfw) = (None, None);
    while let Some(name) = given.next() {
        match name.as_str() {
            "--msb" => msb = given.next(),
            "--krunfw" => krunfw = given.next(),
            _ => {}
        }
    }
    let (Some(msb), Some(krunfw)) = (msb, krunfw) else {
        eprintln!("misty-vm is started by Misty, with --msb and --krunfw.");
        std::process::exit(2);
    };
    // Without it Microsandbox would use its folder in the owner's home, and machines that aren't Misty's.
    if std::env::var_os("MSB_HOME").is_none_or(|home| home.is_empty()) {
        eprintln!("MSB_HOME has to name Misty's own folder.");
        std::process::exit(2);
    }
    microsandbox::config::set_sdk_msb_path(msb);
    microsandbox::set_libkrunfw_path(krunfw);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build();
    match runtime {
        Ok(runtime) => {
            runtime.block_on(serve());
            // A blocking read of the input may still be waiting.
            runtime.shutdown_background();
        }
        Err(error) => {
            eprintln!("misty-vm couldn't start: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(unix)]
async fn serve() {
    use std::sync::Arc;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::signal::unix::{SignalKind, signal};

    let machines = Arc::new(machines::Machines::default());
    let (say, mut said) = tokio::sync::mpsc::unbounded_channel::<String>();
    let writes = tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        while let Some(mut line) = said.recv().await {
            line.push('\n');
            if out.write_all(line.as_bytes()).await.is_err() || out.flush().await.is_err() {
                break;
            }
        }
    });

    let (Ok(mut ended), Ok(mut interrupted)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        eprintln!("misty-vm can't listen for the signal to stop.");
        return;
    };
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    loop {
        let line = tokio::select! {
            line = lines.next_line() => line,
            _ = ended.recv() => break,
            _ = interrupted.recv() => break,
        };
        let Ok(Some(line)) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let asked: wire::Asked = match serde_json::from_str(&line) {
            Ok(asked) => asked,
            Err(error) => {
                // Without a number nobody could match an answer to it.
                let id = serde_json::from_str::<serde_json::Value>(&line)
                    .ok()
                    .and_then(|value| value["id"].as_u64());
                if let Some(id) = id {
                    let trouble = wire::Trouble::new("unknown", error.to_string());
                    let _ = say.send(wire::line(id, &Err(trouble)));
                }
                continue;
            }
        };
        let (machines, say) = (Arc::clone(&machines), say.clone());
        tokio::spawn(async move {
            let answer = machines.answer(asked.ask).await;
            let _ = say.send(wire::line(asked.id, &answer));
        });
    }
    machines.close().await;
    drop(say);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), writes).await;
}
