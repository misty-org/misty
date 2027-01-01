//! Checks the domain and the person's Cloudflare token. The token goes to Cloudflare's own API and nowhere else.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::Problem;

pub(super) const API: &str = "https://api.cloudflare.com/client/v4";
pub(super) const DNS: &str = "https://cloudflare-dns.com/dns-query";
const LIMIT: Duration = Duration::from_secs(20);
/// What Cloudflare answers while R2 isn't turned on for an account.
const STORAGE_OFF: i64 = 10_042;
const GO_ONLINE: &str = "Check this computer\u{2019}s internet connection, then try again.";

/// What the token must be allowed to do, in the words of Cloudflare's own page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Permission {
    pub(super) scope: &'static str,
    pub(super) name: &'static str,
    pub(super) level: &'static str,
    pub(super) why: &'static str,
}

pub(super) const PERMISSIONS: [Permission; 5] = [
    Permission {
        scope: "Account",
        name: "Cloudflare Tunnel",
        level: "Edit",
        why: "Puts your server online without opening a web port.",
    },
    Permission {
        scope: "Account",
        name: "Workers R2 Storage",
        level: "Edit",
        why: "Makes the storage for files and backups.",
    },
    Permission {
        scope: "Account",
        name: "Account API Tokens",
        level: "Edit",
        why: "Makes a separate key for each storage.",
    },
    Permission {
        scope: "Zone",
        name: "Zone",
        level: "Read",
        why: "Finds your domain.",
    },
    Permission {
        scope: "Zone",
        name: "DNS",
        level: "Edit",
        why: "Points your address at the server.",
    },
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DomainFacts {
    pub(super) domain: Option<String>,
    pub(super) name_servers: Vec<String>,
    pub(super) on_cloudflare: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Granted {
    pub(super) name: &'static str,
    pub(super) ok: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TokenFacts {
    pub(super) zone: Option<String>,
    pub(super) permissions: Vec<Granted>,
    pub(super) storage_on: bool,
    /// Whether Cloudflare said that the token may also change things, and not only read them.
    pub(super) write_checked: bool,
}

/// The same rule as the server's own settings checker.
pub(super) fn checked_hostname(hostname: &str) -> Result<String, Problem> {
    let host = hostname.trim().trim_end_matches('.').to_ascii_lowercase();
    let label = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    let numbers = host
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    if host.len() <= 253 && host.contains('.') && !numbers && host.split('.').all(label) {
        Ok(host)
    } else {
        Err(Problem::new(
            "That isn\u{2019}t an address people can open.",
            "Write only the name, like misty.example.com, without https:// or a path.",
        ))
    }
}

/// What could be the domain a name belongs to: `a.b.example.com`, `b.example.com`, `example.com`.
fn above(hostname: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = hostname;
    while let Some((_, parent)) = rest.split_once('.') {
        names.push(rest);
        rest = parent;
    }
    names
}

fn client() -> Result<reqwest::Client, Problem> {
    crate::config::support::http_client()
        .map_err(|error| Problem::new(format!("Misty can\u{2019}t go online: {error}"), GO_ONLINE))
}

pub(super) async fn domain(dns: &str, hostname: &str) -> (DomainFacts, Vec<Problem>) {
    match look_up(dns, hostname).await {
        Ok(facts) => {
            let problems = domain_problem(hostname, &facts).into_iter().collect();
            (facts, problems)
        }
        Err(problem) => (DomainFacts::default(), vec![problem]),
    }
}

async fn look_up(dns: &str, hostname: &str) -> Result<DomainFacts, Problem> {
    let client = client()?;
    for name in above(hostname) {
        let mut name_servers = name_servers(&client, dns, name)
            .await
            .map_err(|_| Problem::new("Misty couldn\u{2019}t look up that domain.", GO_ONLINE))?;
        if !name_servers.is_empty() {
            name_servers.sort();
            return Ok(DomainFacts {
                domain: Some(name.to_owned()),
                on_cloudflare: name_servers
                    .iter()
                    .all(|server| server.ends_with(".ns.cloudflare.com")),
                name_servers,
            });
        }
    }
    Ok(DomainFacts::default())
}

async fn name_servers(
    client: &reqwest::Client,
    dns: &str,
    name: &str,
) -> Result<Vec<String>, String> {
    let mut url = url::Url::parse(dns).map_err(|error| error.to_string())?;
    url.query_pairs_mut()
        .append_pair("name", name)
        .append_pair("type", "NS");
    let answer = client
        .get(url)
        .timeout(LIMIT)
        .header("accept", "application/dns-json")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let answer: Value = answer.json().await.map_err(|error| error.to_string())?;
    Ok(answer["Answer"]
        .as_array()
        .into_iter()
        .flatten()
        // 2 is a name server record.
        .filter(|record| record["type"] == 2)
        .filter_map(|record| record["data"].as_str())
        .map(|server| server.trim_end_matches('.').to_ascii_lowercase())
        .collect())
}

fn domain_problem(hostname: &str, facts: &DomainFacts) -> Option<Problem> {
    let Some(domain) = &facts.domain else {
        let domain = above(hostname).pop().unwrap_or(hostname).to_owned();
        return Some(Problem::new(
            format!("{domain} isn\u{2019}t registered, or it has no name servers yet."),
            "Check the spelling. If you just bought it, wait an hour and check again. Misty remembers where you were.",
        ));
    };
    (!facts.on_cloudflare).then(|| {
        Problem::new(
            format!(
                "{domain} isn\u{2019}t on Cloudflare yet. Its name servers are {}.",
                facts.name_servers.join(", ")
            ),
            "Add the domain in Cloudflare. Then, where you bought it, replace its name servers with the two Cloudflare shows. This can take a day, and Misty remembers where you were.",
        )
    })
}

/// Why Cloudflare said no.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// It doesn't know the token, or the token may not do this. Holds Cloudflare's own codes.
    Denied(Vec<i64>),
    Offline,
}

struct Api<'a> {
    client: reqwest::Client,
    base: &'a str,
    token: &'a str,
}

impl Api<'_> {
    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, Refused> {
        let mut url =
            url::Url::parse(&format!("{}/{path}", self.base)).map_err(|_| Refused::Offline)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let response = self
            .client
            .get(url)
            .timeout(LIMIT)
            .bearer_auth(self.token)
            .send()
            .await
            .map_err(|_| Refused::Offline)?;
        let fine = response.status().is_success();
        // An answer that isn't Cloudflare's own comes from something in between.
        let answer: Value = response.json().await.map_err(|_| Refused::Offline)?;
        if fine && answer["success"] == true {
            return Ok(answer["result"].clone());
        }
        let codes = answer["errors"].as_array().into_iter().flatten();
        Err(Refused::Denied(
            codes.filter_map(|error| error["code"].as_i64()).collect(),
        ))
    }

    /// What the token itself says it may do, when it may read that.
    async fn own_groups(&self, account: &str) -> Option<Vec<String>> {
        for of in [
            format!("accounts/{account}/tokens"),
            "user/tokens".to_owned(),
        ] {
            let Ok(known) = self.get(&format!("{of}/verify"), &[]).await else {
                continue;
            };
            let id = known["id"].as_str()?;
            let about = self.get(&format!("{of}/{id}"), &[]).await.ok()?;
            let groups: Vec<String> = about["policies"]
                .as_array()?
                .iter()
                .filter(|policy| policy["effect"] != "deny")
                .flat_map(|policy| policy["permission_groups"].as_array().into_iter().flatten())
                .filter_map(|group| group["name"].as_str())
                .map(str::to_ascii_lowercase)
                .collect();
            return (!groups.is_empty()).then_some(groups);
        }
        None
    }
}

fn token_refused() -> Problem {
    Problem::new(
        "Cloudflare doesn\u{2019}t accept that token.",
        "Copy the whole token again. Cloudflare shows it only once, so make a new one if you no longer have it.",
    )
}

/// A token as Cloudflare writes it: one word without anything a settings file would trip over.
pub(super) fn checked_token(token: &str) -> Result<&str, Problem> {
    let token = token.trim();
    let fine = (20..=512).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    fine.then_some(token).ok_or_else(token_refused)
}

/// Whether the token may change this, as far as its own list says. None when the list doesn't name it, since
/// Cloudflare doesn't always call it the same there as on its page.
fn may_write(groups: &[String], name: &str) -> Option<bool> {
    let name = format!("{} ", name.to_ascii_lowercase());
    let mut found = groups
        .iter()
        .filter_map(|group| group.strip_prefix(name.as_str()))
        .filter(|level| matches!(*level, "read" | "write" | "edit"))
        .peekable();
    found.peek()?;
    Some(found.any(|level| matches!(level, "write" | "edit")))
}

pub(super) async fn token(base: &str, hostname: &str, token: &str) -> (TokenFacts, Vec<Problem>) {
    let mut facts = TokenFacts::default();
    let problems = match test(base, hostname, token, &mut facts).await {
        Ok(problems) => problems,
        Err(problem) => vec![problem],
    };
    (facts, problems)
}

fn offline() -> Problem {
    Problem::new("Misty couldn\u{2019}t reach Cloudflare.", GO_ONLINE)
}

/// The one zone the address is in, among those the token can see.
async fn zone(api: &Api<'_>, hostname: &str) -> Result<Value, Problem> {
    let domain = above(hostname).pop().unwrap_or(hostname);
    for name in above(hostname) {
        let found = match api.get("zones", &[("name", name)]).await {
            Ok(Value::Array(found)) => found,
            Ok(_) => Vec::new(),
            Err(Refused::Offline) => return Err(offline()),
            Err(Refused::Denied(_)) => return Err(token_refused()),
        };
        match found.as_slice() {
            [] => {}
            [zone] => return Ok(zone.clone()),
            _ => {
                return Err(Problem::new(
                    format!("The token can see {domain} in more than one Cloudflare account."),
                    "Limit the token to the one account your domain is active in.",
                ))
            }
        }
    }
    Err(Problem::new(
        format!("The token can\u{2019}t see {domain}."),
        "Edit the token in Cloudflare. Give it Zone: Read, and choose your domain under Zone Resources.",
    ))
}

async fn test(
    base: &str,
    hostname: &str,
    token: &str,
    facts: &mut TokenFacts,
) -> Result<Vec<Problem>, Problem> {
    let api = Api {
        client: client()?,
        base,
        token: checked_token(token)?,
    };
    let zone = zone(&api, hostname).await?;
    let (Some(id), Some(account), Some(name)) = (
        zone["id"].as_str(),
        zone["account"]["id"].as_str(),
        zone["name"].as_str(),
    ) else {
        return Err(offline());
    };
    facts.zone = Some(name.to_owned());
    let mut problems = Vec::new();
    if zone["status"] != "active" {
        problems.push(Problem::new(
            format!("{name} isn\u{2019}t active on Cloudflare yet."),
            "Wait until Cloudflare says Active next to the domain. This can take a day after you changed its name servers.",
        ));
    }

    let tunnels = format!("accounts/{account}/cfd_tunnel");
    let tunnels = api.get(&tunnels, &[("per_page", "1")]).await;
    let storage = api
        .get(&format!("accounts/{account}/r2/buckets"), &[])
        .await;
    let tokens = format!("accounts/{account}/tokens");
    let tokens = api.get(&tokens, &[("per_page", "5")]).await;
    let records = format!("zones/{id}/dns_records");
    let records = api.get(&records, &[("name", hostname)]).await;
    if [&tunnels, &storage, &tokens, &records]
        .into_iter()
        .any(|answer| matches!(answer, Err(Refused::Offline)))
    {
        return Err(offline());
    }
    let storage_off =
        matches!(&storage, Err(Refused::Denied(codes)) if codes.contains(&STORAGE_OFF));
    facts.storage_on = storage.is_ok();
    let groups = api.own_groups(account).await;
    facts.write_checked = groups.is_some();
    // In the order of `PERMISSIONS`. The zone was read to get here.
    let reads = [
        tunnels.is_ok(),
        storage.is_ok() || storage_off,
        tokens.is_ok(),
        true,
        records.is_ok(),
    ];
    for (permission, reads) in PERMISSIONS.into_iter().zip(reads) {
        let writes = groups
            .as_deref()
            .filter(|_| permission.level == "Edit")
            .and_then(|groups| may_write(groups, permission.name));
        let ok = reads && writes != Some(false);
        facts.permissions.push(Granted {
            name: permission.name,
            ok,
        });
        if !ok {
            problems.push(Problem::new(
                if reads {
                    format!("The token can read {}, but not change it.", permission.name)
                } else {
                    format!("The token has no access to {}.", permission.name)
                },
                format!(
                    "Edit the token in Cloudflare and give it {}, {}: {}.",
                    permission.scope, permission.name, permission.level
                ),
            ));
        }
    }
    if storage_off {
        problems.push(Problem::new(
            "Storage isn\u{2019}t turned on in your Cloudflare account.",
            "Open R2 Object Storage in Cloudflare and turn it on. It asks for a payment method, even for the free allowance.",
        ));
    }
    let taken = records
        .ok()
        .and_then(|records| records.as_array().cloned())
        .is_some_and(|records| !records.iter().all(is_tunnel));
    if taken {
        problems.push(Problem::new(
            format!("{hostname} already points somewhere else."),
            "Choose another address, or delete its record under DNS in Cloudflare.",
        ));
    }
    Ok(problems)
}

/// A record Misty's own setup made before, or one that it can take over.
fn is_tunnel(record: &Value) -> bool {
    record["type"] == "CNAME"
        && record["content"]
            .as_str()
            .is_some_and(|to| to.trim_end_matches('.').ends_with(".cfargotunnel.com"))
}

#[cfg(test)]
#[path = "cloudflare_tests.rs"]
pub(super) mod tests;
