use serde_json::Value;

use super::super::policy::{self, Kind};
use super::super::tools::{rejected, Failure};
use super::client;
use super::store::Connection;
use super::tools::{self, DirectTool};

pub const MIME_TYPE: &str = "text/html;profile=mcp-app";

pub fn visible_to(tool: &Value, who: &str) -> bool {
    match tool["_meta"]["ui"]["visibility"].as_array() {
        Some(list) => list.iter().any(|item| item.as_str() == Some(who)),
        None => true,
    }
}

async fn read_raw(account: &str, connection: &Connection, uri: &str) -> Result<Value, Failure> {
    let http = tools::http()?;
    tools::with_token(account, connection, |token| {
        let (http, url, uri) = (http.clone(), connection.url.clone(), uri.to_owned());
        async move { client::read_resource(&http, &url, &token, &uri).await }
    })
    .await
}

async fn connection_of(account: &str, id: &str) -> Result<Connection, Failure> {
    tools::connections(account)
        .await?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| rejected("not_found", "That app isn't connected anymore."))
}

fn kind_of(connection: &Connection, tool: &DirectTool) -> Kind {
    let mut tags = Vec::new();
    if tool.read_only {
        tags.push("readOnlyHint".to_owned());
    }
    if tool.destructive {
        tags.push("destructiveHint".to_owned());
    }
    let slug = format!(
        "{}_{}",
        tools::upper(&connection.app),
        tools::upper(&tool.name)
    );
    policy::classify(&slug, &tags)
}

pub async fn call(
    account: &str,
    connection_id: &str,
    name: &str,
    arguments: &Value,
) -> Result<Value, Failure> {
    let connection = connection_of(account, connection_id).await?;
    let tool = tools::tools_of(account, &connection)
        .await?
        .into_iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| {
            rejected(
                "not_found",
                format!("{name} isn't one of this app's tools."),
            )
        })?;
    if !tool.for_app {
        return Err(rejected(
            "not_allowed",
            format!("{name} isn't open to the app's view."),
        ));
    }
    if matches!(
        kind_of(&connection, &tool),
        Kind::Consequential | Kind::Destructive
    ) {
        return Err(rejected(
            "apps_view_needs_approval",
            "Misty asks before anything is sent, shared or deleted, so this can't run from the app's view. Ask the agent to do it.",
        ));
    }
    let http = tools::http()?;
    tools::with_token(account, &connection, |token| {
        let (http, url, name) = (http.clone(), connection.url.clone(), tool.name.clone());
        let arguments = arguments.clone();
        async move { client::call(&http, &url, &token, &name, &arguments).await }
    })
    .await
}

pub async fn read(account: &str, connection_id: &str, uri: &str) -> Result<Value, Failure> {
    let connection = connection_of(account, connection_id).await?;
    read_raw(account, &connection, uri).await
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
