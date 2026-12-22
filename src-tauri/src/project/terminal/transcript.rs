// The words of one running workspace agent, read from the CLI's own saved session.
// Misty names that session after the PTY when it starts the CLI, so the file is never
// searched for or chosen by the renderer. Read-only, and only its newest part.
#![allow(
    clippy::disallowed_methods,
    reason = "reads one session file of the CLI that Misty itself started"
)]






#[cfg(test)]
mod tests {
    

}
