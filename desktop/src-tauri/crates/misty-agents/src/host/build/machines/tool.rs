//! The `machine` tools: what a chat's agent uses in place of a shell on its owner's computer.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::super::tools::ToolCall;
use super::super::{text, RemoteControl};
use super::{life, lock, store, variables, work};
use crate::host::mcp::mcp_server::HostMcpServer;
use crate::tools::ChatWorkAction as Work;

const USUAL_TIME: u64 = 300;
/// The agent gives up on a call after ten minutes, and the owner may still be asked about an address after a command.
const MOST_TIME: u64 = 480;
const WHOLE_CALL: Duration = Duration::from_secs(570);
const MOST_ASKED: usize = 4;
const HEAD: usize = 8 * 1024;
const TAIL: usize = 48 * 1024;

fn words(args: &Value, name: &str) -> Result<Vec<String>, String> {
    args[name]
        .as_array()
        .filter(|words| !words.is_empty())
        .ok_or_else(|| format!("Missing {name}."))?
        .iter()
        .map(|word| {
            word.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{name} has to be a list of words."))
        })
        .collect()
}

/// The start and the end of a long output, which is where the useful parts are.
fn shortened(output: String) -> String {
    if output.len() <= HEAD + TAIL {
        return output;
    }
    let (mut head, mut tail) = (HEAD, output.len() - TAIL);
    while !output.is_char_boundary(head) {
        head -= 1;
    }
    while !output.is_char_boundary(tail) {
        tail += 1;
    }
    format!(
        "{}\n[{} bytes left out]\n{}",
        &output[..head],
        tail - head,
        &output[tail..]
    )
}

/// Asks the owner about the addresses a command didn't reach, each in a question of its own, whatever mode the chat
/// has and whatever they said about the command. Answers what the agent should know.
async fn ask_addresses(
    control: &Arc<RemoteControl>,
    call: &ToolCall<'_>,
    closed: Vec<String>,
    began: Instant,
) -> Vec<String> {
    let conversation = call.conversation;
    let known = control.build.machines.chat(conversation);
    let open = store::repositories(control, conversation)
        .and_then(|all| life::hosts_of(control, conversation, &all))
        .unwrap_or_default();
    let mut notes = Vec::new();
    let mut asked = 0;
    for host in closed {
        if open.contains(&host) || notes.len() >= 20 {
            continue;
        }
        if let Err(why) = variables::address(&host) {
            notes.push(format!("{host} was refused: {why}"));
            continue;
        }
        if lock(&known.now).refused.contains(&host) {
            notes.push(format!("{host} stays closed."));
            continue;
        }
        let left = WHOLE_CALL.saturating_sub(began.elapsed());
        if asked >= MOST_ASKED || left < Duration::from_secs(20) {
            notes.push(format!("{host} is closed, and its owner wasn't asked yet."));
            continue;
        }
        asked += 1;
        let wait = left.min(Duration::from_secs(240));
        let answer = control
            .mcp_server
            .ask_address(call.run, &host, call.sources.labels.clone(), wait)
            .await;
        let opened = match answer {
            Ok(always) => super::open_address(control, conversation, &host, always),
            Err(why) => Err(why),
        };
        notes.push(match opened {
            Ok(()) => format!("The owner opened {host}. Run the command again."),
            Err(why) => {
                lock(&known.now).refused.insert(host.clone());
                format!("{host} stays closed: {why}.")
            }
        });
    }
    notes
}

fn label_of(args: &Value, argv: &[String]) -> String {
    args["label"]
        .as_str()
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map_or_else(|| argv.join(" "), str::to_owned)
}

pub(super) async fn answer(
    control: &Arc<RemoteControl>,
    asked: Work,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    let (conversation, args) = (call.conversation, call.args);
    let began = Instant::now();
    match asked {
        Work::MachineRun => {
            let argv = words(args, "argv")?;
            let cwd = args["cwd"].as_str();
            let label = label_of(args, &argv);
            if args["background"] == json!(true) {
                let starts = work::begin(control, conversation, &argv, cwd, &label, None);
                let run =
                    HostMcpServer::while_waiting(starts, "Getting this chat's computer ready...")
                        .await??;
                super::note_step(control, conversation, &format!("Started {label}"));
                return Ok(json!({
                    "processId": run.id,
                    "state": "running",
                    "note": "It goes on by itself. Read it with machine.output and stop it with machine.stop.",
                }));
            }
            let time = args["timeoutSecs"]
                .as_u64()
                .unwrap_or(USUAL_TIME)
                .clamp(1, MOST_TIME);
            super::note_step(control, conversation, &label);
            let runs = life::run(control, conversation, &argv, cwd, Duration::from_secs(time));
            let done =
                HostMcpServer::while_waiting(runs, "Working on this chat's computer...").await??;
            let addresses = ask_addresses(control, call, done.closed, began).await;
            Ok(json!({
                "exitCode": done.exit_code,
                "output": shortened(done.output),
                "timedOut": done.timed_out,
                "addresses": addresses,
                "note": done.notes.trim(),
            }))
        }
        Work::MachineProcesses => {
            life::here(control, conversation)?;
            let mut said = work::processes(control, conversation).await?;
            let since = super::super::now() - 120;
            let mut usage = super::record::usage(control, conversation, Some(since))?;
            let newest = usage["samples"].as_array_mut().and_then(Vec::pop);
            said["computer"] = json!({
                "on": life::is_on(control, conversation),
                "cpus": usage["cpus"], "memoryMib": usage["memory_mib"], "diskMib": usage["disk_mib"],
                "now": newest,
            });
            Ok(said)
        }
        Work::MachineOutput => {
            let process = text(args, "processId")?;
            let offset = args["offset"].as_u64().unwrap_or(0);
            let mut said = work::output(
                control,
                conversation,
                process,
                offset,
                Duration::from_secs(5),
            )
            .await?;
            let since = work::began_at(control, conversation, process)
                .and_then(|at| u64::try_from(at).ok())
                .unwrap_or(0)
                * 1000;
            let closed = life::closed_since(
                control.machines(),
                &life::owner_of(control, conversation),
                since,
            );
            said["addresses"] = json!(ask_addresses(control, call, closed, began).await);
            Ok(said)
        }
        Work::MachineStop => {
            work::stop(control, conversation, text(args, "processId")?).await?;
            work::processes(control, conversation).await
        }
        Work::MachinePreview => {
            let port = args["port"]
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .filter(|port| *port != 0)
                .ok_or("Missing port.")?;
            life::here(control, conversation)?;
            let label = args["label"].as_str().unwrap_or_default();
            work::show_port(control, conversation, port, label).await
        }
        _ => Err("This isn't something a chat's computer does.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_output_keeps_its_start_and_its_end() {
        let long = format!("begins{}ends", "é".repeat(60 * 1024));
        let short = shortened(long);
        assert!(short.starts_with("begins") && short.ends_with("ends"));
        assert!(short.len() < HEAD + TAIL + 100);
        assert_eq!(shortened("short".into()), "short");
    }
}
