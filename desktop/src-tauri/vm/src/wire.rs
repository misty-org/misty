//! What misty-agents asks of this program and what it answers, one JSON value on each line.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub struct Asked {
    pub id: u64,
    #[serde(flatten)]
    pub ask: Ask,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Ask {
    /// Whether this program can start machines at all.
    Hello,
    /// Stops machines that an earlier run of this program left behind.
    Sweep,
    /// Reads the image out of its file, once.
    Load {
        archive: String,
        image: String,
    },
    /// Starts a machine with its desktop, and makes it when there is none.
    Start(Start),
    Run(Run),
    /// Ends a `Run`, by the name it was given.
    Cancel {
        run: String,
    },
    Push(Sync),
    Pull(Sync),
    /// Something a Bot does on the screen.
    Screen {
        machine: String,
        act: Act,
    },
    /// The screen as it is now.
    Frame {
        machine: String,
    },
    /// Something the owner does on the screen after taking over.
    Owner {
        machine: String,
        input: OwnerInput,
    },
    Stop {
        machine: String,
    },
    /// Erases the machine with everything on its disk.
    Reset {
        machine: String,
    },
}

#[derive(Debug, Deserialize)]
pub struct Start {
    pub machine: String,
    pub image: String,
    /// The private socket that leads to Misty's door, the machine's only way out.
    pub door: String,
    pub cpus: u8,
    pub memory_mib: u32,
    pub disk_mib: u32,
}

#[derive(Debug, Deserialize)]
pub struct Run {
    pub machine: String,
    /// The name `Cancel` uses.
    pub run: String,
    pub argv: Vec<String>,
    /// The folder in the machine it starts in.
    pub dir: String,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    pub timeout_ms: u64,
}

#[derive(Debug, Deserialize)]
pub struct Sync {
    pub machine: String,
    /// The folder on this computer.
    pub root: String,
    /// The folder in the machine.
    pub to: String,
    /// Where this program keeps what both sides looked like after the last time.
    pub notes: String,
    /// Files that belong to the project although a rule in it says to ignore them.
    #[serde(default)]
    pub always: Vec<String>,
}

/// One control in a window, as the last look named it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Control {
    pub window: u64,
    pub pid: i64,
    pub role: String,
    pub name: String,
    /// Which one it is, when several have the same role and name.
    pub nth: usize,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Place {
    pub window: u64,
    pub pid: i64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Act {
    Look {
        #[serde(default)]
        place: Option<Place>,
        #[serde(default)]
        picture: bool,
    },
    Windows,
    Click {
        control: Control,
        #[serde(default)]
        double: bool,
    },
    Type {
        control: Control,
        text: String,
    },
    Key {
        place: Place,
        key: String,
        #[serde(default)]
        modifiers: Vec<String>,
    },
    Scroll {
        place: Place,
        direction: String,
        amount: u32,
    },
    Drag {
        place: Place,
        from: [f64; 2],
        to: [f64; 2],
    },
    Open {
        app: String,
        #[serde(default)]
        address: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OwnerInput {
    Click {
        x: u32,
        y: u32,
        #[serde(default)]
        double: bool,
        #[serde(default)]
        right: bool,
    },
    Drag {
        from: [u32; 2],
        to: [u32; 2],
    },
    Scroll {
        x: u32,
        y: u32,
        /// Down when positive.
        steps: i32,
    },
    Text {
        text: String,
    },
    Key {
        key: String,
    },
}

/// Why something didn't happen. misty-agents decides by the code, people read the words.
#[derive(Debug, Clone, Serialize)]
pub struct Trouble {
    pub code: &'static str,
    pub message: String,
}

impl Trouble {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Something in the machine or in Microsandbox failed.
    pub fn failed(error: impl std::fmt::Display) -> Self {
        let why = error.to_string();
        if why.contains("No space left on device") {
            // It can also be the Bot's own disk, which has a limit.
            return Self::new(
                "failed",
                "The disk is full. Free some space on this computer, about 5 GB for a Bot's computer, then try again.",
            );
        }
        Self::new("failed", why)
    }

    /// The machine isn't running any more.
    pub fn gone() -> Self {
        Self::new("gone", "This Bot's computer isn't running.")
    }

    /// It was sent, and nobody knows whether it happened. It must not be sent again without looking.
    pub fn unsure(what: &str) -> Self {
        Self::new(
            "unsure",
            format!(
                "{what} was sent, but the screen didn't confirm it. Look at the screen before trying again."
            ),
        )
    }
}

pub type Answer = Result<Value, Trouble>;

pub fn line(id: u64, answer: &Answer) -> String {
    let said = match answer {
        Ok(value) => serde_json::json!({ "id": id, "ok": value }),
        Err(trouble) => serde_json::json!({ "id": id, "error": trouble }),
    };
    said.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_is_asked_and_by_which_number() {
        let asked: Asked =
            serde_json::from_str(r#"{"id":7,"op":"cancel","run":"r1"}"#).expect("a known question");
        assert_eq!(asked.id, 7);
        assert!(matches!(asked.ask, Ask::Cancel { run } if run == "r1"));

        let asked: Asked = serde_json::from_str(
            r#"{"id":8,"op":"screen","machine":"bot-1","act":{"kind":"key","place":{"window":3,"pid":4},"key":"tab"}}"#,
        )
        .expect("a known question");
        assert!(matches!(
            asked.ask,
            Ask::Screen { act: Act::Key { place, .. }, .. } if place.window == 3
        ));
        assert!(serde_json::from_str::<Asked>(r#"{"id":9,"op":"open_shell"}"#).is_err());
    }

    #[test]
    fn an_answer_is_one_line() {
        let said = line(3, &Err(Trouble::new("gone", "two\nlines")));
        assert!(!said.contains('\n'));
        assert!(said.contains(r#""code":"gone""#));
    }

    #[test]
    fn a_full_disk_is_said_in_plain_words() {
        let full = Trouble::failed("write failed: No space left on device (os error 28)");
        assert!(full.message.starts_with("The disk is full."));
        assert_eq!(Trouble::failed("another").message, "another");
    }
}
