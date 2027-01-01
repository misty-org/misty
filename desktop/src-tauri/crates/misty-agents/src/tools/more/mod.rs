//! The commands that came after the first ones, by what they work on. Each file names its steps, says what each one
//! does and takes, and what its fields mean. `catalog()` lists them with all the others, so permits, the guide of the
//! `misty` command and the generated lists know them too.

use serde_json::Value;

use crate::tools::catalog::{
    ActionCallers, ActionExecution, ActionHome, ActionSafety, ActionSpec, FixedLimit, Permission,
    ReadSensitivity, ResultAudience, UndoKind,
};
use crate::tools::ActionId;

/// Names the steps of one group, each with its command.
macro_rules! steps {
    ($(#[$about:meta])* $group:ident { $($step:ident => ($domain:literal, $action:literal)),* $(,)? }) => {
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $group { $($step),* }

        impl $group {
            pub const fn names(self) -> (&'static str, &'static str) {
                match self { $(Self::$step => ($domain, $action)),* }
            }
        }

        impl serde::Serialize for $group {
            fn serialize<S: serde::Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
                let (domain, action) = self.names();
                out.collect_str(&format_args!("{domain}.{action}"))
            }
        }
    };
}

pub mod device;
pub mod forge;
pub mod hub;
pub mod mcp;
pub mod own;
pub mod page;
pub mod space;
pub mod window;

pub use device::DeviceStep;
pub use forge::ForgeStep;
pub use hub::HubStep;
pub use mcp::McpStep;
pub use own::OwnStep;
pub use page::PageStep;
pub use space::SpaceStep;
pub use window::WindowStep;

/// A command that changes something on this computer for its owner alone. The functions below say where one differs.
const fn row(
    id: ActionId,
    names: (&'static str, &'static str),
    title: &'static str,
    summary: &'static str,
    home: ActionHome,
    execution: ActionExecution,
) -> ActionSpec {
    ActionSpec {
        id,
        domain: names.0,
        action: names.1,
        title,
        summary,
        safety: ActionSafety::Write,
        idempotent: false,
        read_sensitivity: ReadSensitivity::Public,
        home,
        callers: ActionCallers::ChatOnly,
        execution,
        undo: UndoKind::None,
        audience: ResultAudience::OwnerOnly,
        fixed_limit: FixedLimit::None,
        allowed_fields: &[],
        required_fields: &[],
        card_covered: false,
        ask_read_only: false,
        permission: Permission::None,
        starts_more: false,
        private_rule: false,
    }
}

impl ActionSpec {
    /// It only looks. `what` is who wrote what it gives.
    const fn looks(mut self, what: ReadSensitivity) -> Self {
        self.safety = ActionSafety::Read;
        self.idempotent = true;
        self.read_sensitivity = what;
        self
    }

    /// It changes something, and gives text from outside or of the owner's own besides.
    const fn shows(mut self, what: ReadSensitivity) -> Self {
        self.read_sensitivity = what;
        self
    }

    const fn takes(
        mut self,
        allowed: &'static [&'static str],
        required: &'static [&'static str],
    ) -> Self {
        self.allowed_fields = allowed;
        self.required_fields = required;
        self
    }

    /// Doing it again changes nothing more.
    const fn repeats(mut self) -> Self {
        self.idempotent = true;
        self
    }

    /// It takes something away for good, so the owner is asked first.
    const fn loses_for_good(mut self) -> Self {
        self.safety = ActionSafety::Destructive;
        self
    }

    /// Bots may use it too.
    const fn for_bots(mut self) -> Self {
        self.callers = ActionCallers::Both;
        self
    }

    /// It stays with chats, where the rest like it is for Bots too.
    const fn chat_only(mut self) -> Self {
        self.callers = ActionCallers::ChatOnly;
        self
    }

    /// It sets off work that goes on by itself.
    const fn starts(mut self) -> Self {
        self.starts_more = true;
        self
    }

    /// Its words reach other people under the owner's name.
    const fn says_for_owner(mut self) -> Self {
        self.fixed_limit = FixedLimit::Speaks;
        self.reaches_others()
    }

    const fn reaches_others(mut self) -> Self {
        self.audience = ResultAudience::External;
        self
    }

    /// Everyone in the Space sees what comes of it, and nobody else.
    const fn in_space(mut self) -> Self {
        self.audience = ResultAudience::SpaceMembers;
        self
    }

    /// What it reads is private to the owner, whatever its page says of the rest.
    const fn by_private_rule(mut self) -> Self {
        self.private_rule = true;
        self
    }

    const fn under(mut self, permission: Permission) -> Self {
        self.permission = permission;
        self
    }
}

/// Every command of these files.
pub(super) fn all() -> impl Iterator<Item = &'static ActionSpec> {
    [
        page::SPECS,
        window::SPECS,
        hub::SPECS,
        mcp::SPECS,
        device::SPECS,
        own::SPECS,
        forge::SPECS,
        space::SPECS,
    ]
    .into_iter()
    .flatten()
}

/// The schema of a field of one of these commands, where the field's name alone doesn't say enough.
pub(super) fn field(id: ActionId, field: &str) -> Option<Value> {
    match id {
        ActionId::Page(step) => page::field(step, field),
        ActionId::WindowStep(step) => window::field(step, field),
        ActionId::Hub(step) => hub::field(step, field),
        ActionId::Mcp(step) => mcp::field(step, field),
        ActionId::DeviceStep(step) => device::field(step, field),
        ActionId::Own(step) => own::field(step, field),
        ActionId::ForgeStep(step) => forge::field(step, field),
        ActionId::SpaceStep(step) => space::field(step, field),
        _ => None,
    }
}
