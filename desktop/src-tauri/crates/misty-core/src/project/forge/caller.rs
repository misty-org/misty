//! Who asks for something on GitHub or GitLab, and which folders are theirs.

use std::future::Future;
use std::path::PathBuf;

/// Asked at the start and again right before anything is sent, so that work stops when the person
/// leaves the account or takes the folder back in between.
pub trait Caller: Sync {
    /// The real folder of a project the account may use.
    fn folder(
        &self,
        account: &str,
        folder: &str,
    ) -> impl Future<Output = Result<PathBuf, String>> + Send;

    /// Refuses anything but a window a person works in.
    fn window(&self) -> Result<(), String>;

    /// The account that asks.
    fn account(&self) -> Option<String>;

    /// Whether the profile, window and Space are still the ones the person saw.
    fn at(&self, profile: &str, window: &str, space: Option<&str>) -> bool;
}

/// The owner on another device. The project was already checked when it was opened, and it is the
/// only folder this may use, whatever the request says.
pub(crate) struct Elsewhere {
    pub root: PathBuf,
}

/// Stands in for the account, which is not sent.
pub(crate) const OWNER: &str = "owner";

impl Caller for Elsewhere {
    async fn folder(&self, _: &str, _: &str) -> Result<PathBuf, String> {
        Ok(self.root.clone())
    }

    fn window(&self) -> Result<(), String> {
        Ok(())
    }

    fn account(&self) -> Option<String> {
        Some(OWNER.into())
    }

    fn at(&self, _: &str, _: &str, _: Option<&str>) -> bool {
        true
    }
}

/// A window with an account and the folders linked to it.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct TestWindow {
    account: std::sync::Mutex<String>,
    linked: std::sync::Mutex<Vec<(String, PathBuf)>>,
    place: std::sync::Mutex<(String, String, Option<String>)>,
}

#[cfg(test)]
impl TestWindow {
    pub(crate) fn note(&self, account: &str) {
        *self.account.lock().unwrap() = account.into();
    }

    pub(crate) fn link(&self, account: &str, folder: &str) {
        let folder = PathBuf::from(folder).canonicalize().unwrap();
        self.linked.lock().unwrap().push((account.into(), folder));
    }

    pub(crate) fn go(&self, profile: &str, window: &str, space: Option<&str>) {
        *self.place.lock().unwrap() = (profile.into(), window.into(), space.map(str::to_owned));
    }
}

#[cfg(test)]
impl Caller for TestWindow {
    async fn folder(&self, account: &str, folder: &str) -> Result<PathBuf, String> {
        let real = PathBuf::from(folder)
            .canonicalize()
            .map_err(|_| "gone".to_owned())?;
        let asked = (account.to_owned(), real);
        let linked = self.linked.lock().unwrap().contains(&asked);
        if account.is_empty() || self.account().as_deref() != Some(account) || !linked {
            return Err("That workspace is no longer linked to this window.".into());
        }
        Ok(asked.1)
    }

    fn window(&self) -> Result<(), String> {
        Ok(())
    }

    fn account(&self) -> Option<String> {
        Some(self.account.lock().unwrap().clone())
    }

    fn at(&self, profile: &str, window: &str, space: Option<&str>) -> bool {
        let place = self.place.lock().unwrap();
        (place.0.as_str(), place.1.as_str(), place.2.as_deref()) == (profile, window, space)
    }
}
