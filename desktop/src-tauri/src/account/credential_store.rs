use std::io;

pub fn load(service: &str, account: &str) -> io::Result<Option<String>> {
    misty_core::storage::keychain::load(service, account)
}

pub fn store(service: &str, account: &str, value: &str) -> io::Result<()> {
    misty_core::storage::keychain::store(service, account, value)
}

pub fn delete(service: &str, account: &str) -> io::Result<()> {
    misty_core::storage::keychain::delete(service, account)
}
