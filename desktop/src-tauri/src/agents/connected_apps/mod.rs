pub mod direct;
pub mod policy;
pub(crate) mod text;
pub mod tools;

#[cfg(test)]
mod tests;

use crate::agents::run_control::windows::account_of_window;

pub(crate) const SIGNED_OUT: &str = "local";

pub(crate) fn window_account(label: &str) -> String {
    account_of_window(label)
        .filter(|account| !account.is_empty())
        .unwrap_or_else(|| SIGNED_OUT.to_owned())
}
