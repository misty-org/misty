use super::{hostname, id, request};
use crate::{environment, workspace::Workspace};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Provisions the development tunnel, its DNS route and the development bucket. A server
/// provisions its own Cloudflare resources in its setup container
/// (misty-server/deploy/setup).
#[derive(Debug, clap::Args)]
pub struct Options {
    /// Apply the displayed Cloudflare resource plan.
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    hostname: Option<String>,
    /// Override the target's saved or generated tunnel name.
    #[arg(long)]
    tunnel_name: Option<String>,
}

pub fn setup(workspace: &Workspace, options: Options) -> Result<()> {
    environment::init(workspace)?;
    crate::server::initialize_development_secrets(workspace)?;
    let values = environment::settings(workspace)?;
    let token = std::env::var("CLOUDFLARE_API_TOKEN")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            values
                .get("CLOUDFLARE_API_TOKEN")
                .filter(|value| !value.is_empty())
                .cloned()
        })
        .context(
            "CLOUDFLARE_API_TOKEN is missing; use misty dev env set CLOUDFLARE_API_TOKEN (value from stdin)",
        )?;
    provision(
        workspace,
        options,
        values,
        token.clone(),
        |method, path, body| request(&token, method, path, body),
    )
}

pub(super) fn find_zone(
    request: &mut impl FnMut(&str, &str, Option<Value>) -> Result<Value>,
    host: &str,
) -> Result<(String, String, String)> {
    let labels: Vec<&str> = host.split('.').collect();
    for start in 0..labels.len().saturating_sub(1) {
        let name = labels[start..].join(".");
        let zones = request("GET", &format!("zones?name={name}"), None)?;
        let found = zones
            .as_array()
            .context("invalid zone list")?
            .iter()
            .find(|zone| zone["name"] == name.as_str());
        if let Some(zone) = found {
            let zone_id = zone["id"].as_str().context("zone has no ID")?.to_owned();
            let account = zone["account"]["id"]
                .as_str()
                .context("zone has no account")?
                .to_owned();
            id(&zone_id)?;
            id(&account)?;
            return Ok((zone_id, name, account));
        }
    }
    bail!("no Cloudflare zone this token can see holds {host}; check the hostname and the token's zone access")
}

fn provision(
    workspace: &Workspace,
    options: Options,
    values: BTreeMap<String, String>,
    token: String,
    mut request: impl FnMut(&str, &str, Option<Value>) -> Result<Value>,
) -> Result<()> {
    let host = selected_hostname(&options, &values)?;
    let service = service();
    hostname(&host)?;
    let (zone, zone_name, account) = find_zone(&mut request, &host)?;
    let name = options
        .tunnel_name
        .clone()
        .unwrap_or_else(|| format!("misty-{}", host.replace('.', "-")));
    if name.trim().is_empty() || name.contains(['\n', '\r', '\0', '\'']) {
        bail!("invalid tunnel name");
    }
    let bucket = values
        .get("R2_BUCKET")
        .filter(|v| !v.is_empty())
        .cloned()
        .unwrap_or_else(|| development_bucket(&host));
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("name", &name)
        .append_pair("is_deleted", "false");
    let tunnels = request(
        "GET",
        &format!("accounts/{account}/cfd_tunnel?{}", query.finish()),
        None,
    )?;
    let matches: Vec<&Value> = tunnels
        .as_array()
        .context("invalid tunnel list")?
        .iter()
        .filter(|v| v["name"] == name)
        .collect();
    if matches.len() > 1 {
        bail!("multiple tunnels have this name; choose a unique tunnel name");
    }
    let existing_id = matches.first().and_then(|v| v["id"].as_str());
    let records = tunnel_dns(&mut request, &zone, &host, existing_id)?;
    let mut current = if let Some(tid) = existing_id {
        if matches[0]["config_src"] == "local" {
            bail!("existing tunnel is locally managed; choose another tunnel name");
        }
        request(
            "GET",
            &format!("accounts/{account}/cfd_tunnel/{tid}/configurations"),
            None,
        )?
    } else {
        json!({})
    };
    if let Some(config) = current.get_mut("config").and_then(Value::as_object_mut) {
        drop_retired_routes(config, &host);
    }
    let config = merge_ingress(&current, &host, &service)?;
    println!("Cloudflare server plan: account {account}, zone {zone_name}\nTunnel: {name}\nRoute: https://{host} → {service}\nDNS: proxied CNAMEs to the tunnel\nBucket: {bucket}, with a key that reaches only it");
    if !options.apply {
        println!(
            "No remote changes made. Repeat with --apply to provision and save configuration."
        );
        return Ok(());
    }
    let tunnel = if let Some(tid) = existing_id {
        tid.to_owned()
    } else {
        request(
            "POST",
            &format!("accounts/{account}/cfd_tunnel"),
            Some(json!({"name":name,"config_src":"cloudflare"})),
        )?["id"]
            .as_str()
            .context("created tunnel has no ID")?
            .to_owned()
    };
    let path = format!("accounts/{account}/cfd_tunnel/{tunnel}/configurations");
    request("PUT", &path, Some(json!({"config":config})))?;
    route_dns(&mut request, &zone, &host, &tunnel, &records)?;
    let tunnel_token = request(
        "GET",
        &format!("accounts/{account}/cfd_tunnel/{tunnel}/token"),
        None,
    )?
    .as_str()
    .context("missing tunnel token")?
    .to_owned();
    let (access, secret) = development_storage(&mut request, &account, &bucket, &values)?;
    for (key, val) in [
        ("CLOUDFLARE_API_TOKEN", token),
        ("CLOUDFLARE_TUNNEL_TOKEN", tunnel_token),
        ("R2_ACCESS_KEY", access),
        ("R2_SECRET_KEY", secret),
    ] {
        environment::set(workspace, key, &val)?;
    }
    for (key, val) in [
        (
            "R2_ENDPOINT",
            format!("https://{account}.r2.cloudflarestorage.com"),
        ),
        ("R2_BUCKET", bucket),
    ] {
        environment::set(workspace, key, &val)?;
    }
    environment::set_policy(workspace, "MISTY_URL", &host)?;
    println!(
        "Cloudflare configured. Next: misty dev setup server; misty dev server up; misty dev doctor cloudflare"
    );
    Ok(())
}
mod ingress;
use ingress::*;
mod storage;
use storage::*;
#[cfg(test)]
mod tests;

/// The DNS records already at `host`, refusing one that points anywhere but this tunnel.
fn tunnel_dns(
    request: &mut impl FnMut(&str, &str, Option<Value>) -> Result<Value>,
    zone: &str,
    host: &str,
    tunnel: Option<&str>,
) -> Result<Vec<Value>> {
    let dns = request(
        "GET",
        &format!("zones/{zone}/dns_records?name={host}"),
        None,
    )?;
    let records = dns.as_array().context("invalid DNS response")?.clone();
    if records.len() > 1 {
        bail!("multiple DNS records exist for {host}; resolve the conflict first");
    }
    if let Some(record) = records.first() {
        if tunnel.is_none_or(|tid| {
            record["type"] != "CNAME" || record["content"] != format!("{tid}.cfargotunnel.com")
        }) {
            bail!("DNS hostname {host} is already used by another resource; no changes made");
        }
    }
    Ok(records)
}

/// Points `host` at the tunnel, proxied, unless it already is.
fn route_dns(
    request: &mut impl FnMut(&str, &str, Option<Value>) -> Result<Value>,
    zone: &str,
    host: &str,
    tunnel: &str,
    records: &[Value],
) -> Result<()> {
    if records.is_empty() {
        request(
            "POST",
            &format!("zones/{zone}/dns_records"),
            Some(
                json!({"type":"CNAME","name":host,"content":format!("{tunnel}.cfargotunnel.com"),"proxied":true}),
            ),
        )?;
    }
    if let Some(record) = records.first().filter(|r| r["proxied"] != true) {
        let record_id = record["id"].as_str().context("DNS record has no ID")?;
        request(
            "PATCH",
            &format!("zones/{zone}/dns_records/{record_id}"),
            Some(json!({"proxied":true})),
        )?;
    }
    Ok(())
}
