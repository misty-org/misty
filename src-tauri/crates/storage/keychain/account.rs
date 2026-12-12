//! Misty account JWT persistence. Account logins live in the same `~/.misty/.auth`
//! files as every other credential on every platform; nothing here talks to an
//! operating-system keychain.
//! Blocking: call from a native worker, never the UI thread.
use std::io;

const SERVICE: &str = "com.mistysys.desktop";

fn entry(account: &str) -> String {
    format!("auth/{account}")
}

pub fn load(account: &str) -> io::Result<Option<String>> {
    super::load(SERVICE, &entry(account))
}

pub fn store(account: &str, value: &str) -> io::Result<()> {
    super::store(SERVICE, &entry(account), value)
}

pub fn delete(account: &str) -> io::Result<()> {
    super::delete(SERVICE, &entry(account))
}
