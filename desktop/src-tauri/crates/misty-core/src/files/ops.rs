// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Misty's file operations, each defined once. An operation is a query (it reads) or an action (it
//! changes something), with a typed input and output, and says which callers may reach it: the
//! person's own windows, agents, or the person's other computers. It registers itself beside its
//! code with `register_op!`, and every surface calls it by name through `call`: the Files page
//! through one command, agent tools through the agent gate, another computer through the peer
//! protocol. The checks an operation needs (the disk gate, an agent's folder grant) live in the
//! operation and its caller, never in a second copy of the operation. One name may have a version
//! for each kind of caller (the person's Files, an agent's tool), each registered on its own; a call
//! takes the version that serves its caller.
use std::{collections::HashMap, sync::OnceLock};

use serde::{de::DeserializeOwned, Serialize};

pub use inventory;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Query,
    Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Callers {
    pub person: bool,
    pub agent: bool,
    pub peer: bool,
}

impl Callers {
    pub const PERSON: Self = Self {
        person: true,
        agent: false,
        peer: false,
    };
    pub const PERSON_AND_AGENT: Self = Self {
        person: true,
        agent: true,
        peer: false,
    };
    pub const EVERYONE: Self = Self {
        person: true,
        agent: true,
        peer: true,
    };
    pub const AGENT: Self = Self {
        person: false,
        agent: true,
        peer: false,
    };
    pub const PERSON_AND_PEER: Self = Self {
        person: true,
        agent: false,
        peer: true,
    };
    pub const PEER: Self = Self {
        person: false,
        agent: false,
        peer: true,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    Person {
        window: String,
    },
    Agent {
        run: String,
        agent: String,
    },
    /// One of the person's other devices, and the agent it asks for if it does.
    Peer {
        device: String,
        agent: Option<String>,
    },
}

impl Caller {
    /// The name the caller's own Undo list is kept under.
    pub fn window(&self) -> &str {
        match self {
            Self::Person { window } => window,
            Self::Agent { run, .. } => run,
            Self::Peer { device, .. } => device,
        }
    }

    fn allowed(&self, callers: Callers) -> bool {
        match self {
            Self::Person { .. } => callers.person,
            Self::Agent { .. } => callers.agent,
            Self::Peer { .. } => callers.peer,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpContext {
    pub caller: Caller,
    pub op_id: Option<String>,
}

impl OpContext {
    pub fn person(window: &str) -> Self {
        Self {
            caller: Caller::Person {
                window: window.to_owned(),
            },
            op_id: None,
        }
    }

    pub fn agent(run: &str, agent: &str) -> Self {
        Self {
            caller: Caller::Agent {
                run: run.to_owned(),
                agent: agent.to_owned(),
            },
            op_id: None,
        }
    }

    pub fn peer(device: &str) -> Self {
        Self {
            caller: Caller::Peer {
                device: device.to_owned(),
                agent: None,
            },
            op_id: None,
        }
    }

    /// Says which agent another device asks for.
    pub fn for_agent(mut self, id: &str) -> Self {
        if let Caller::Peer { agent, .. } = &mut self.caller {
            *agent = Some(id.to_owned());
        }
        self
    }

    /// Names the work, so its progress can be shown and it can be stopped.
    pub fn tracked(mut self, op_id: Option<String>) -> Self {
        self.op_id = op_id;
        self
    }
}

pub trait Op {
    const NAME: &'static str;
    const KIND: Kind;
    const CALLERS: Callers;
    type Input: DeserializeOwned;
    type Output: Serialize;

    fn call(input: Self::Input, cx: &OpContext) -> Result<Self::Output, String>;
}

pub type Erased = fn(serde_json::Value, &OpContext) -> Result<serde_json::Value, String>;

pub struct Registered {
    pub name: &'static str,
    pub kind: Kind,
    pub callers: Callers,
    pub call: Erased,
}

inventory::collect!(Registered);

pub fn erased<O: Op>(
    input: serde_json::Value,
    cx: &OpContext,
) -> Result<serde_json::Value, String> {
    let input = serde_json::from_value::<O::Input>(input)
        .map_err(|error| format!("{} was asked with the wrong details: {error}", O::NAME))?;
    let output = O::call(input, cx)?;
    serde_json::to_value(output).map_err(|error| error.to_string())
}

#[macro_export]
macro_rules! register_op {
    ($op:ty) => {
        $crate::files::ops::inventory::submit! {
            $crate::files::ops::Registered {
                name: <$op as $crate::files::ops::Op>::NAME,
                kind: <$op as $crate::files::ops::Op>::KIND,
                callers: <$op as $crate::files::ops::Op>::CALLERS,
                call: $crate::files::ops::erased::<$op>,
            }
        }
    };
}

fn registry() -> &'static HashMap<&'static str, Vec<&'static Registered>> {
    static REGISTRY: OnceLock<HashMap<&'static str, Vec<&'static Registered>>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut all: HashMap<&'static str, Vec<&'static Registered>> = HashMap::new();
        for op in inventory::iter::<Registered> {
            all.entry(op.name).or_default().push(op);
        }
        all
    })
}

/// Every operation, by name, for a test that holds a surface's own list to this one.
pub fn listed() -> Vec<&'static Registered> {
    let mut all: Vec<_> = registry().values().flatten().copied().collect();
    all.sort_by_key(|op| op.name);
    all
}

pub fn find(name: &str) -> Option<&'static Registered> {
    registry().get(name).and_then(|ops| ops.first().copied())
}

fn find_for(name: &str, caller: &Caller) -> Option<&'static Registered> {
    registry()
        .get(name)?
        .iter()
        .copied()
        .find(|op| caller.allowed(op.callers))
}

/// Whether the person's other devices may ask for an operation at all.
pub fn serves_peers(name: &str) -> bool {
    registry()
        .get(name)
        .is_some_and(|ops| ops.iter().any(|op| op.callers.peer))
}

pub fn call(
    name: &str,
    input: serde_json::Value,
    cx: &OpContext,
) -> Result<serde_json::Value, String> {
    if !registry().contains_key(name) {
        return Err(format!("Misty has no file operation called {name}."));
    }
    let op =
        find_for(name, &cx.caller).ok_or_else(|| format!("{name} can't be asked from here."))?;
    (op.call)(input, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;

    impl Op for Echo {
        const NAME: &'static str = "test.echo";
        const KIND: Kind = Kind::Query;
        const CALLERS: Callers = Callers::PERSON;
        type Input = String;
        type Output = String;

        fn call(input: String, _: &OpContext) -> Result<String, String> {
            Ok(input)
        }
    }

    register_op!(Echo);

    struct AgentEcho;

    impl Op for AgentEcho {
        const NAME: &'static str = "test.echo";
        const KIND: Kind = Kind::Query;
        const CALLERS: Callers = Callers::AGENT;
        type Input = String;
        type Output = String;

        fn call(input: String, _: &OpContext) -> Result<String, String> {
            Ok(format!("agent {input}"))
        }
    }

    register_op!(AgentEcho);

    #[test]
    fn each_caller_gets_its_own_version_of_a_name() {
        let person = call(
            "test.echo",
            serde_json::json!("hi"),
            &OpContext::person("main"),
        )
        .unwrap();
        let agent = call(
            "test.echo",
            serde_json::json!("hi"),
            &OpContext::agent("r", "a"),
        )
        .unwrap();
        assert_eq!(person, serde_json::json!("hi"));
        assert_eq!(agent, serde_json::json!("agent hi"));
    }

    #[test]
    fn an_operation_is_called_by_its_name() {
        let out = call(
            "test.echo",
            serde_json::json!("hi"),
            &OpContext::person("main"),
        )
        .unwrap();
        assert_eq!(out, serde_json::json!("hi"));
    }

    #[test]
    fn a_caller_it_doesnt_serve_is_refused() {
        let cx = OpContext::peer("dev_1");
        assert!(!serves_peers("test.echo"));
        assert!(call("test.echo", serde_json::json!("hi"), &cx).is_err());
    }

    #[test]
    fn unknown_and_misshapen_calls_say_so() {
        let cx = OpContext::person("main");
        assert!(call("test.nothing", serde_json::Value::Null, &cx).is_err());
        assert!(call("test.echo", serde_json::json!(3), &cx).is_err());
    }
}
