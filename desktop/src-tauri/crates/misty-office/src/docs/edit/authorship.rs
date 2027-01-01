// SPDX-License-Identifier: Apache-2.0

#[must_use]
pub fn derive_initials(name: &str) -> String {
    name.split_whitespace()
        .filter(|part| !part.is_empty())
        .take(2)
        .filter_map(|part| part.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
#[path = "authorship_tests.rs"]
mod tests;
