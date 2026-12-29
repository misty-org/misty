use std::time::Instant;

use crate::host::terminal::detect::{agent_label, Agent, AgentState, ProgramStatus};

/// Which agent a terminal is running and what it's doing. A program that reports its own status
/// (OSC 7501, or `misty terminal report`) outranks what the process list and the screen suggest.
pub(crate) struct TerminalState {
    pub(crate) detected_agent: Option<Agent>,
    detected_state: AgentState,
    /// The detected agent has ended, and nothing has taken its place yet.
    agent_exited: bool,
    program: Option<ProgramStatus>,
    /// The agent that was running when the program first reported, for a report that names none.
    program_agent: Option<&'static str>,
    program_observed_at: Option<Instant>,
    pub(crate) manual_label: Option<String>,
}

impl TerminalState {
    pub(crate) fn new(manual_label: Option<String>) -> Self {
        Self {
            detected_agent: None,
            detected_state: AgentState::Unknown,
            agent_exited: false,
            program: None,
            program_agent: None,
            program_observed_at: None,
            manual_label,
        }
    }

    pub(crate) fn state(&self) -> AgentState {
        self.program
            .map_or(self.detected_state, |status| status.state)
    }

    pub(crate) fn agent_label(&self) -> Option<&'static str> {
        match self.program {
            Some(status) => status
                .agent
                .map(agent_label)
                .or(self.program_agent)
                .or(Some("agent")),
            None => self.detected_label(),
        }
    }

    fn detected_label(&self) -> Option<&'static str> {
        self.detected_agent
            .filter(|_| !self.agent_exited)
            .map(agent_label)
    }

    /// Records a program's own report, or `None` once it takes the report back. Says whether that
    /// changed anything: a repeat, or one older than the last, doesn't.
    pub(crate) fn set_program_status_at(
        &mut self,
        status: Option<ProgramStatus>,
        observed_at: Instant,
    ) -> bool {
        if self
            .program_observed_at
            .is_some_and(|last| last > observed_at)
        {
            return false;
        }
        self.program_observed_at = Some(observed_at);
        if self.program == status {
            return false;
        }
        if status.is_none() {
            self.program_agent = None;
        } else if self.program.is_none() {
            self.program_agent = self.detected_label();
            self.detected_agent = None;
            self.detected_state = AgentState::Unknown;
            self.agent_exited = false;
        }
        self.program = status;
        true
    }

    /// Records what the process list and the screen show. Says whether an agent was let go.
    pub(crate) fn set_detected_at(
        &mut self,
        agent: Option<Agent>,
        state: AgentState,
        process_exited: bool,
        now: Instant,
    ) -> bool {
        let program_exited = process_exited && self.program.is_some();
        if self.program.is_some()
            && (!process_exited || self.program_observed_at.is_some_and(|at| at > now))
        {
            return false;
        }
        let released = process_exited && self.agent_label().is_some();
        if program_exited {
            self.program = None;
            self.program_agent = None;
            self.program_observed_at = Some(now);
        }
        self.detected_agent = agent.filter(|_| !program_exited);
        self.detected_state = state;
        if agent.is_some() {
            self.agent_exited = process_exited;
        }
        released
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn detected(agent: Agent, state: AgentState) -> TerminalState {
        let mut terminal = TerminalState::new(None);
        terminal.set_detected_at(Some(agent), state, false, Instant::now());
        terminal
    }

    fn report(state: AgentState, agent: Option<Agent>) -> Option<ProgramStatus> {
        Some(ProgramStatus { state, agent })
    }

    #[test]
    fn a_programs_report_outranks_the_screen_until_it_is_taken_back() {
        let mut terminal = detected(Agent::Pi, AgentState::Working);
        let now = Instant::now();
        assert!(terminal.set_program_status_at(report(AgentState::Blocked, None), now));
        assert_eq!(terminal.agent_label(), Some("pi"));
        terminal.set_detected_at(Some(Agent::Codex), AgentState::Working, false, now);
        assert_eq!(terminal.agent_label(), Some("pi"));
        assert_eq!(terminal.state(), AgentState::Blocked);

        assert!(terminal.set_program_status_at(None, now + Duration::from_millis(1)));
        assert_eq!(terminal.agent_label(), None);
        assert_eq!(terminal.state(), AgentState::Unknown);
        terminal.set_detected_at(Some(Agent::Codex), AgentState::Working, false, now);
        assert_eq!(terminal.agent_label(), Some("codex"));
    }

    #[test]
    fn a_report_names_an_unknown_process_and_goes_when_it_exits() {
        let mut terminal = TerminalState::new(None);
        let now = Instant::now();
        let status = report(AgentState::Working, Some(Agent::Amp));
        terminal.set_program_status_at(status, now);
        assert_eq!(terminal.detected_agent, None);
        assert_eq!(terminal.agent_label(), Some("amp"));

        let exited_at = now + Duration::from_millis(1);
        assert!(terminal.set_detected_at(Some(Agent::Amp), AgentState::Idle, true, exited_at));
        assert_eq!(terminal.agent_label(), None);
        assert_eq!(terminal.state(), AgentState::Idle);

        assert!(
            !terminal.set_program_status_at(status, now),
            "an older report is ignored"
        );
        assert_eq!(terminal.agent_label(), None);
    }

    #[test]
    fn an_exit_seen_before_a_newer_report_does_not_clear_it() {
        let mut terminal = TerminalState::new(None);
        let now = Instant::now();
        let later = now + Duration::from_millis(1);
        terminal.set_program_status_at(report(AgentState::Blocked, Some(Agent::Amp)), later);
        assert!(!terminal.set_detected_at(None, AgentState::Unknown, true, now));
        assert_eq!(terminal.state(), AgentState::Blocked);
        assert!(terminal.set_detected_at(None, AgentState::Unknown, true, later));
        assert_eq!(terminal.agent_label(), None);
    }

    #[test]
    fn an_exited_agent_is_let_go_and_a_new_one_takes_its_place() {
        let mut terminal = detected(Agent::Claude, AgentState::Working);
        let now = Instant::now();
        assert!(terminal.set_detected_at(Some(Agent::Claude), AgentState::Unknown, true, now));
        assert_eq!(terminal.agent_label(), None);
        assert!(!terminal.set_detected_at(Some(Agent::Claude), AgentState::Idle, false, now));
        assert_eq!(terminal.agent_label(), Some("claude"));
    }
}
