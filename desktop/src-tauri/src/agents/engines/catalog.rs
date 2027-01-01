//! What an engine offers the composer's `/` and `$` menus: its slash commands and its skills, read
//! from the files the engine itself reads (`~/.claude/commands`, a project's `.claude/skills`,
//! `~/.codex/prompts`, Codex plugin skills and the like). Only names, one-line descriptions and
//! argument hints are returned; the engine reads the files itself when the command or skill is used.

pub(crate) use misty_agents::starts::catalog::*;

use std::path::Path;

/// What the engine offers, and the commands Misty answers itself.
pub fn catalog_for(engine: &str, home: &Path, project: Option<&Path>) -> Catalog {
    let mut catalog = misty_agents::starts::catalog::catalog_for(engine, home, project);
    with_ports(&mut catalog, engine);
    catalog
}

fn with_ports(catalog: &mut Catalog, engine: &str) {
    for command in super::slash::commands(engine) {
        if catalog
            .commands
            .iter()
            .any(|item| item.name.eq_ignore_ascii_case(command.name))
        {
            continue;
        }
        catalog.commands.push(CatalogItem {
            name: command.name.into(),
            description: command.description.into(),
            source: "builtin",
            insert: format!("/{} ", command.name),
            argument_hint: command.argument_hint.map(Into::into),
            path: None,
        });
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
