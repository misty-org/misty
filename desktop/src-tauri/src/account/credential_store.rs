use std::io;

pub fn load(service: &str, account: &str) -> io::Result<Option<String>> {
    storage::keychain::load(service, account)
}

pub fn store(service: &str, account: &str, value: &str) -> io::Result<()> {
    storage::keychain::store(service, account, value)
}

pub fn delete(service: &str, account: &str) -> io::Result<()> {
    storage::keychain::delete(service, account)
}
