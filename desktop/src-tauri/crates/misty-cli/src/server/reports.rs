use std::{
    io::{ErrorKind, Write},
    path::PathBuf,
};

use anyhow::{bail, Result};
use clap::{Args, Subcommand, ValueEnum};

use crate::{sign_in::path_segment, workspace::Workspace};

mod api;
use api::Server;
mod download;
mod show;
#[cfg(test)]
mod tests;

const PAGE: u32 = 20;

#[derive(Debug, Args)]
pub struct Reports {
    /// The deployed server's SSH host, such as misty-vps. Leave it out for the development server.
    #[arg(long, global = true, value_name = "HOST")]
    ssh: Option<String>,
    #[command(flatten)]
    list: List,
    #[command(subcommand)]
    command: Option<ReportsCommand>,
}

#[derive(Debug, Default, PartialEq, Args)]
struct List {
    /// Which reports to list; open ones unless you say otherwise.
    #[arg(long, value_enum)]
    status: Option<Status>,
    /// Only the reports from this Space, by its ID.
    #[arg(long, value_name = "SPACE_ID")]
    space: Option<String>,
    /// Only reports older than this number, which ends each full page.
    #[arg(long, value_name = "NUMBER", value_parser = clap::value_parser!(i64).range(1..))]
    before: Option<i64>,
    /// How many to show, up to 100; 20 unless you say otherwise.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=100))]
    limit: Option<u32>,
}

#[derive(Debug, Subcommand)]
enum ReportsCommand {
    /// Record your decision on an open report. It can't be changed afterwards, and it doesn't
    /// delete the message or touch the person's account.
    Settle {
        /// The report's ID, as the list shows it.
        report: String,
        #[arg(value_enum)]
        decision: Decision,
    },
    /// Save a file from a reported message.
    Download {
        /// The report's ID, as the list shows it.
        report: String,
        /// The file's ID, as the list shows it.
        file: String,
        /// Where to save it; the current folder, under the file's own name, unless you say otherwise.
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, ValueEnum)]
enum Status {
    Open,
    Settled,
    All,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Settled => "settled",
            Self::All => "all",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, ValueEnum)]
enum Decision {
    /// You did something about it.
    Actioned,
    /// Nothing needed doing.
    Dismissed,
}

impl Decision {
    fn name(self) -> &'static str {
        match self {
            Self::Actioned => "actioned",
            Self::Dismissed => "dismissed",
        }
    }
}

pub fn run(workspace: &Workspace, options: Reports) -> Result<()> {
    if options.command.is_some() && options.list != List::default() {
        bail!("--status, --space, --before and --limit only list reports; leave them out here");
    }
    let server = Server::open(workspace, options.ssh.as_deref())?;
    match options.command {
        None => show_all(&list(&server, &options.list)?),
        Some(ReportsCommand::Settle { report, decision }) => {
            println!("{}", settle(&server, &report, decision)?);
            Ok(())
        }
        Some(ReportsCommand::Download {
            report,
            file,
            output,
        }) => {
            let (path, size) = download::save(&server, &report, &file, output.as_deref())?;
            println!("Saved {} ({}).", path.display(), show::size(size));
            println!("Someone reported this file, so take care opening it.");
            Ok(())
        }
    }
}

/// Prints a long list, which a pager may stop reading partway.
fn show_all(list: &str) -> Result<()> {
    match std::io::stdout().write_all(list.as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}

fn list(server: &Server, options: &List) -> Result<String> {
    let status = options.status.unwrap_or(Status::Open);
    let limit = options.limit.unwrap_or(PAGE);
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("status", status.name());
    query.append_pair("limit", &limit.to_string());
    if let Some(space) = &options.space {
        query.append_pair("space_id", id(space)?);
    }
    if let Some(before) = options.before {
        query.append_pair("before", &before.to_string());
    }
    let answer = server.call("GET", &format!("/reports?{}", query.finish()), None)?;
    let reports = answer["reports"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let kind = match status {
        Status::Open => "open ",
        Status::Settled => "settled ",
        Status::All => "",
    };
    if reports.is_empty() {
        return Ok(match options.before {
            Some(_) => format!("No older {kind}reports.\n"),
            None => format!("No {kind}reports.\n"),
        });
    }
    let mut out = String::new();
    for report in reports {
        out.push_str(&show::report(report, server.host()));
        out.push('\n');
    }
    let last = reports.last().and_then(|report| report["seq"].as_i64());
    match last.filter(|_| reports.len() >= limit as usize) {
        Some(last) => out.push_str(&format!(
            "Older ones: {}\n",
            next_page(server, options, last)
        )),
        None => out.push_str(&format!("No older {kind}reports.\n")),
    }
    Ok(out)
}

fn next_page(server: &Server, options: &List, last: i64) -> String {
    let mut command = show::command(server.host(), "");
    if let Some(status) = options.status {
        command.push_str(&format!(" --status {}", status.name()));
    }
    if let Some(space) = &options.space {
        command.push_str(&format!(" --space {space}"));
    }
    if let Some(limit) = options.limit {
        command.push_str(&format!(" --limit {limit}"));
    }
    format!("{command} --before {last}")
}

fn settle(server: &Server, report: &str, decision: Decision) -> Result<String> {
    let answer = server.call(
        "PATCH",
        &format!("/reports/{}", id(report)?),
        Some(&serde_json::json!({ "status": decision.name() })),
    )?;
    if answer["report"]["status"] != decision.name() {
        bail!("the server didn't say the report was settled; list it again to check");
    }
    let done = format!("Settled {report} as {}.", decision.name());
    Ok(match decision {
        Decision::Dismissed => done,
        Decision::Actioned => format!(
            "{done} That records your decision: it doesn't delete the message or touch the person's account."
        ),
    })
}

fn id(value: &str) -> Result<&str> {
    if !path_segment(value) {
        bail!("that isn't an ID; copy it from the list of reports");
    }
    Ok(value)
}
