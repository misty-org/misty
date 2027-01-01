//! The socket `misty` reaches the running Misty through. An agent's command comes with the token of its run and goes
//! through the same tools, permits and checks as every other call. A command without one is the person's, and only when
//! the system shows that they typed it in a terminal of their own (`command::person`). Nothing else is here.

use std::io::{BufRead, BufReader, Read as _, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use interprocess::TryClone as _;
use serde_json::{json, Value};

use crate::host::command::{outside, person, terminal, Commands, Typed};
use crate::host::runs::run_table::{Runs, Scope};
use crate::host::terminal::ipc::{self, LocalStream};

/// Enough for a page of text or a small file given to a command.
const MOST_LINE: usize = 4 * 1024 * 1024;
pub(crate) const SOCKET_ENV: &str = "MISTY_HOST_API";
pub(crate) const TOKEN_ENV: &str = "MISTY_HOST_TOKEN";

pub(crate) struct Api {
    runs: Arc<Runs>,
    commands: OnceLock<Arc<Commands>>,
}

#[derive(Debug)]
struct Failure {
    code: &'static str,
    message: String,
}

fn failure(code: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

impl Api {
    pub(crate) fn new(runs: Arc<Runs>) -> Arc<Self> {
        Arc::new(Self {
            runs,
            commands: OnceLock::new(),
        })
    }

    /// The socket answers before Misty's tools are there, so they come after it.
    pub(crate) fn attach_commands(&self, commands: Arc<Commands>) {
        let _ = self.commands.set(commands);
    }

    pub(crate) fn bind(self: &Arc<Self>, socket: &Path) -> std::io::Result<()> {
        crate::host::terminal::socket_paths::prepare_socket_path(socket)?;
        let listener = ipc::bind_private_local_listener(socket)?;
        crate::host::terminal::socket_paths::restrict_socket_permissions(socket)?;
        let api = self.clone();
        crate::host::terminal::thread_spawn::spawn_named("misty-host-api", move || {
            for stream in crate::host::terminal::ipc::incoming(&listener) {
                let Ok(stream) = stream else { continue };
                let api = api.clone();
                let _ = crate::host::terminal::thread_spawn::spawn_named(
                    "misty-host-api-client",
                    move || api.serve(stream),
                );
            }
        })?;
        Ok(())
    }

    fn serve(&self, stream: LocalStream) {
        if let Err(reason) = crate::host::remote::peer::same_user(&stream) {
            tracing::warn!(event = "host.api.refused", %reason, "refused an API connection");
            return;
        }
        let Ok(mut writer) = stream.try_clone() else {
            return;
        };
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            match (&mut reader)
                .take(MOST_LINE as u64 + 1)
                .read_line(&mut line)
            {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if line.len() > MOST_LINE {
                let _ = answer(
                    &mut writer,
                    Value::Null,
                    Err(failure("too_long", "that request is too long")),
                );
                return;
            }
            let request: Value = match serde_json::from_str(line.trim()) {
                Ok(value) => value,
                Err(error) => {
                    let _ = answer(
                        &mut writer,
                        Value::Null,
                        Err(failure("bad_request", error.to_string())),
                    );
                    continue;
                }
            };
            let id = request.get("id").cloned().unwrap_or(Value::Null);
            let method = request["method"].as_str().unwrap_or("").to_owned();
            let params = request.get("params").cloned().unwrap_or(Value::Null);
            if method == "person" && request["token"].is_null() {
                // Looked at anew for every command: what runs in the terminal changes.
                let result = match person::check(reader.get_ref()) {
                    Ok(person) => self.person(&mut writer, person, &params),
                    Err(why) => match outside::check(reader.get_ref()) {
                        Some(agent) => self.outside(&mut writer, &agent, &params),
                        None => Err(failure("not_allowed", why)),
                    },
                };
                if answer(&mut writer, id, result).is_err() {
                    return;
                }
                continue;
            }
            let scope = request["token"]
                .as_str()
                .and_then(|token| self.runs.scope_of(token));
            let Some(scope) = scope else {
                let _ = answer(
                    &mut writer,
                    id,
                    Err(failure(
                        "not_allowed",
                        "that token isn't a run's of this device",
                    )),
                );
                continue;
            };
            let result = match method.as_str() {
                "command" => self.command(&mut writer, &scope, &params),
                "" => Err(failure("bad_request", "say which method")),
                other => Err(failure("unknown_method", format!("there is no {other}"))),
            };
            if answer(&mut writer, id, result).is_err() {
                return;
            }
        }
    }

    fn commands(&self) -> Result<&Arc<Commands>, Failure> {
        self.commands.get().ok_or_else(|| {
            failure(
                "too_soon",
                "Misty is still starting. Try again in a moment.",
            )
        })
    }

    fn command(
        &self,
        writer: &mut LocalStream,
        scope: &Scope,
        params: &Value,
    ) -> Result<Value, Failure> {
        let typed = Typed {
            // Nobody says yes for the person in an agent's run.
            yes: None,
            ..terminal::read(params)
        };
        let said = self
            .commands()?
            .run(&scope.tools, typed, || still_there(writer));
        Ok(said.wire())
    }

    fn person(
        &self,
        writer: &mut LocalStream,
        person: person::Person,
        params: &Value,
    ) -> Result<Value, Failure> {
        let typed = terminal::read(params);
        let said = self
            .commands()?
            .run_for_person(person, typed, || still_there(writer));
        Ok(said.wire())
    }

    fn outside(
        &self,
        writer: &mut LocalStream,
        agent: &outside::Agent,
        params: &Value,
    ) -> Result<Value, Failure> {
        let typed = Typed {
            yes: None,
            ..terminal::read(params)
        };
        let said = self
            .commands()?
            .run_for_outside(agent, typed, || still_there(writer));
        Ok(said.wire())
    }
}

/// Whether whoever asked still waits for the answer.
fn still_there(writer: &mut LocalStream) -> bool {
    writeln!(writer, "{}", json!({ "waiting": true }))
        .and_then(|()| writer.flush())
        .is_ok()
}

fn answer(
    writer: &mut LocalStream,
    id: Value,
    result: Result<Value, Failure>,
) -> std::io::Result<()> {
    let line = match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(failure) => json!({
            "id": id,
            "error": { "code": failure.code, "message": failure.message }
        }),
    };
    writeln!(writer, "{line}")?;
    writer.flush()
}

#[cfg(test)]
#[path = "api_tests.rs"]
mod tests;
