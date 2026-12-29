//! One of those commands, asked from another of the owner's devices.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::project::scrub;

use super::{setup, Elsewhere, OWNER};

const INVALID: &str = "That request isn't complete.";
/// The page's side shows "Update Misty" for it.
const UNKNOWN: &str = "Update Misty on this computer to do this.";

fn camel(name: &str) -> String {
    let mut words = name.split('_');
    let mut out = words.next().unwrap_or_default().to_owned();
    for word in words {
        let (first, rest) = word.split_at(1);
        out.push_str(&first.to_ascii_uppercase());
        out.push_str(rest);
    }
    out
}

fn take<T: DeserializeOwned>(args: &mut Map<String, Value>, name: &str) -> Result<T, String> {
    let value = args.remove(&camel(name)).unwrap_or_default();
    serde_json::from_value(value).map_err(|_| INVALID.into())
}

/// The folder and the account are this computer's to say, wherever a request has them.
fn pin(args: &mut Map<String, Value>, root: &str) {
    args.insert("folder".into(), root.into());
    args.insert("account".into(), OWNER.into());
    for value in args.values_mut() {
        let Value::Object(inner) = value else {
            continue;
        };
        for (name, own) in [("folder", root), ("account", OWNER)] {
            if inner.contains_key(name) {
                inner.insert(name.into(), own.into());
            }
        }
    }
}

macro_rules! answers {
    ($($name:ident [$run:path] ($(@$who:ident)? $($arg:ident: $ty:ty),*) -> $answer:ty;)*) => {
        async fn answer(
            caller: &Elsewhere,
            command: &str,
            args: &mut Map<String, Value>,
        ) -> Result<Value, String> {
            match command {
                $(stringify!($name) => {
                    $(let $arg: $ty = take(args, stringify!($arg))?;)*
                    let answer: $answer = answers!(@run $run, caller, ($($who)?), ($($arg),*)).await?;
                    serde_json::to_value(answer).map_err(|err| err.to_string())
                })*
                _ => Err(UNKNOWN.into()),
            }
        }
    };
    (@run $run:path, $caller:ident, (caller), ($($arg:ident),*)) => { $run($caller, $($arg),*) };
    (@run $run:path, $caller:ident, (), ($($arg:ident),*)) => { $run($($arg),*) };
}
crate::forge_commands!(answers);

/// Runs a command in `root` with the sign-in this computer has. Blocks until it is done.
pub(crate) fn call(root: &Path, command: &str, args: Value) -> Result<Value, String> {
    let Value::Object(mut args) = args else {
        return Err(INVALID.into());
    };
    let folder = root.to_str().ok_or("Misty can't use that folder's name.")?;
    pin(&mut args, folder);
    let caller = Elsewhere {
        root: root.to_owned(),
    };
    // The caller may already be inside a runtime, which can't wait for another one on its thread.
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|err| err.to_string())?;
                runtime.block_on(answer(&caller, command, &mut args))
            })
            .join()
            .map_err(|_| "Misty couldn't finish that. Try again.".to_owned())?
    })
    .map(|answer| match answer {
        // What the program printed.
        Value::String(said) => scrub::words(&said).into(),
        other => other,
    })
    .map_err(|err| match err.as_str() {
        UNKNOWN | INVALID => err,
        _ => setup::missing(root).unwrap_or(err),
    })
}
