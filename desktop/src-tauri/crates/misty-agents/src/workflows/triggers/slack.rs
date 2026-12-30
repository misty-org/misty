//! Slack: mentions, messages and reactions. This computer opens a connection to Slack and keeps it open, so nothing
//! listens here. Slack is told that an event arrived as soon as it is written down.

use std::collections::HashSet;
use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use rusqlite::params;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::requests::Trouble;
use super::{clip, lock, same_name, Happened, Inner, Trigger, Who};
use crate::workflows::store::{now, parsed, text, Done};

const API: &str = "https://slack.com/api";
/// A connection that says nothing for this long is gone.
const SILENT: Duration = Duration::from_secs(90);
const PING: Duration = Duration::from_secs(30);
const LONGEST_PAUSE: Duration = Duration::from_secs(5 * 60);
/// How long to wait when only the person can change something, such as a wrong token. A changed account starts anew.
const HOPELESS: Duration = Duration::from_secs(10 * 60);

type Line =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Keeps one connection open for each Slack account a live block listens with, and closes the others.
pub(super) fn keep_lines(inner: &Arc<Inner>) -> Done<()> {
    let wanted: HashSet<String> = inner
        .store
        .rows(
            "SELECT DISTINCT account FROM triggers WHERE kind = 'slack_trigger'",
            [],
            |row| row.get(0),
        )?
        .into_iter()
        .collect();
    let mut lines = lock(&inner.triggers.lines);
    lines.retain(|account, line| {
        let keeps = wanted.contains(account) && !line.is_finished();
        if !keeps {
            line.abort();
        }
        keeps
    });
    for account in wanted {
        if lines.contains_key(&account) {
            continue;
        }
        let weak = Arc::downgrade(inner);
        let task = inner.runtime.spawn(keep_line(weak, account.clone()));
        lines.insert(account, task.abort_handle());
    }
    drop(lines);
    // What couldn't be read at once, such as while Slack wanted no questions, is tried again.
    if inner.triggers.reading.try_lock().is_ok() {
        let left = inner.store.rows(
            "SELECT DISTINCT account FROM inbox WHERE came_at < ?1",
            [now() - 30_000],
            |row| row.get::<_, String>(0),
        )?;
        for account in left {
            let inner = inner.clone();
            inner
                .runtime
                .clone()
                .spawn(async move { read_inbox(&inner, &account).await });
        }
    }
    Ok(())
}

impl Inner {
    /// Its key changed, so it signs in again. Other services look at once.
    pub(crate) fn account_changed(&self, account: &str) {
        if let Some(line) = lock(&self.triggers.lines).remove(account) {
            line.abort();
        }
        lock(&self.triggers.holds).remove(account);
        lock(&self.triggers.known).retain(|(of, _), _| of != account);
        let _ = self.store.run(
            "UPDATE triggers SET next_at = 0, tries = 0, error = NULL WHERE account = ?1",
            [account],
        );
    }

    fn slack_trouble(&self, account: &str, why: Option<&str>) {
        let changed = self.store.run(
            "UPDATE triggers SET error = ?2, looked_at = CASE WHEN ?2 IS NULL THEN ?3 ELSE looked_at END
             WHERE kind = 'slack_trigger' AND account = ?1 AND (error IS NOT ?2 OR (?2 IS NULL AND looked_at IS NULL))",
            params![account, why, now()],
        );
        if changed.is_ok_and(|changed| changed > 0) {
            self.tell_changed("triggers");
        }
    }
}

enum Ended {
    /// Slack wants a new connection, or this one broke.
    Again,
    Hopeless(String),
}

async fn keep_line(inner: Weak<Inner>, account: String) {
    let mut pause = Duration::from_secs(1);
    loop {
        let Some(open) = inner.upgrade() else { return };
        // What was written down before a restart goes first.
        read_inbox(&open, &account).await;
        let began = tokio::time::Instant::now();
        let ended = match open_line(&open, &account).await {
            Ok(line) => {
                open.slack_trouble(&account, None);
                drop(open);
                follow(&inner, &account, line).await
            }
            Err(ended) => {
                drop(open);
                ended
            }
        };
        if began.elapsed() > Duration::from_secs(60) {
            pause = Duration::from_secs(1);
        }
        let wait = match ended {
            Ended::Hopeless(why) => {
                if let Some(inner) = inner.upgrade() {
                    inner.slack_trouble(&account, Some(&why));
                }
                HOPELESS
            }
            Ended::Again => {
                if let (true, Some(inner)) = (pause > Duration::from_secs(60), inner.upgrade()) {
                    inner.slack_trouble(&account, Some("Slack can't be reached right now."));
                }
                let wait = pause;
                pause = (pause * 2).min(LONGEST_PAUSE);
                wait
            }
        };
        tokio::time::sleep(wait).await;
    }
}

/// Asks Slack where to connect to, and connects.
async fn open_line(inner: &Inner, account: &str) -> Result<Line, Ended> {
    let values = inner.account_values(account).map_err(Ended::Hopeless)?;
    let token = values["appToken"].as_str().unwrap_or_default().trim();
    let asked = json!({
        "url": format!("{API}/apps.connections.open"), "method": "POST",
        "headers": {
            "Authorization": format!("Bearer {token}"), "Content-Type": "application/x-www-form-urlencoded",
        },
    });
    let answer = match inner.ask_service(account, "Slack", asked).await {
        Ok(answer) => answer.body,
        Err(Trouble::Wait(until)) => {
            let left = u64::try_from(until - now()).unwrap_or(1000);
            tokio::time::sleep(Duration::from_millis(left)).await;
            return Err(Ended::Again);
        }
        Err(Trouble::Failed(_)) => return Err(Ended::Again),
    };
    let Some(url) = answer["url"].as_str().filter(|_| answer["ok"] == true) else {
        return Err(match answer["error"].as_str().unwrap_or_default() {
            "internal_error" | "service_unavailable" | "fatal_error" | "request_timeout" => {
                Ended::Again
            }
            "missing_scope" | "no_permission" => Ended::Hopeless(
                "The Slack app-level token needs the connections:write scope.".into(),
            ),
            "forbidden_for_this_app" | "link_disabled" => {
                Ended::Hopeless("Turn on Socket Mode in the settings of your Slack app.".into())
            }
            _ => Ended::Hopeless(
                "Slack didn't accept the app-level token. Change it under Accounts.".into(),
            ),
        });
    };
    connect(url).await.map_err(|why| {
        tracing::debug!(%why, "Slack's connection didn't open");
        Ended::Again
    })
}

/// Connects to an address Slack gave, over TLS, once the address is really Slack's and a public one.
async fn connect(url: &str) -> Done<Line> {
    let address = url::Url::parse(url).map_err(text)?;
    let theirs = address
        .host_str()
        .is_some_and(|host| host == "slack.com" || host.ends_with(".slack.com"));
    if address.scheme() != "wss" || !theirs {
        return Err("That isn't an address of Slack's.".into());
    }
    let (_, found) = crate::workflows::web::addresses(&address).await?;
    let work = async {
        let stream = tokio::net::TcpStream::connect(&found[..])
            .await
            .map_err(text)?;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let config =
            <rustls::ClientConfig as rustls_platform_verifier::ConfigVerifierExt>::with_platform_verifier()
                .map_err(text)?;
        let connector = tokio_tungstenite::Connector::Rustls(Arc::new(config));
        tokio_tungstenite::client_async_tls_with_config(url, stream, None, Some(connector))
            .await
            .map(|(line, _)| line)
            .map_err(text)
    };
    tokio::time::timeout(Duration::from_secs(30), work)
        .await
        .map_err(|_| "Slack didn't answer.".to_owned())?
}

/// Listens until the connection ends. When Slack announces that it closes one, the next is opened first.
async fn follow(weak: &Weak<Inner>, account: &str, mut line: Line) -> Ended {
    let mut ping = tokio::time::interval(PING);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut heard = tokio::time::Instant::now();
    loop {
        let message = tokio::select! {
            message = line.next() => message,
            _ = ping.tick() => {
                if heard.elapsed() > SILENT || line.send(Message::Ping(Vec::<u8>::new().into())).await.is_err() {
                    return Ended::Again;
                }
                continue;
            }
        };
        heard = tokio::time::Instant::now();
        let Some(Ok(message)) = message else {
            return Ended::Again;
        };
        let said = match &message {
            Message::Text(said) => parsed(said.as_str()),
            Message::Close(_) => return Ended::Again,
            _ => continue,
        };
        let Some(inner) = weak.upgrade() else {
            return Ended::Again;
        };
        if let Some(envelope) = said["envelope_id"].as_str() {
            // Slack sends what it isn't told about again. So it hears that only once the event is kept.
            if said["type"] == "events_api" && keep(&inner, account, &said["payload"]).is_err() {
                continue;
            }
            let heard = json!({ "envelope_id": envelope }).to_string();
            if line.send(Message::Text(heard.into())).await.is_err() {
                return Ended::Again;
            }
            let (inner, account) = (inner.clone(), account.to_owned());
            inner
                .runtime
                .clone()
                .spawn(async move { read_inbox(&inner, &account).await });
            continue;
        }
        if said["type"] == "disconnect" {
            if said["reason"] == "link_disabled" {
                return Ended::Hopeless(
                    "Turn on Socket Mode in the settings of your Slack app.".into(),
                );
            }
            match open_line(&inner, account).await {
                Ok(next) => {
                    let _ = line.close(None).await;
                    line = next;
                    heard = tokio::time::Instant::now();
                }
                Err(ended) => return ended,
            }
        }
    }
}

fn keep(inner: &Inner, account: &str, payload: &Value) -> Done<()> {
    let event = &payload["event"];
    if !matches!(
        event["type"].as_str(),
        Some("app_mention" | "message" | "reaction_added")
    ) {
        return Ok(());
    }
    let key = payload["event_id"].as_str().ok_or("It has no ID.")?;
    inner
        .store
        .run(
            "INSERT OR IGNORE INTO inbox (account, key, body, came_at) VALUES (?1, ?2, ?3, ?4)",
            params![account, key, payload.to_string(), now()],
        )
        .map(drop)
}

/// Goes through what Slack sent, one after the other. What can't be read now stays for the next time.
async fn read_inbox(inner: &Arc<Inner>, account: &str) {
    let _one = inner.triggers.reading.lock().await;
    let waiting = inner.store.rows(
        "SELECT key, body FROM inbox WHERE account = ?1 ORDER BY came_at LIMIT 500",
        [account],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    );
    for (key, body) in waiting.unwrap_or_default() {
        let payload = parsed(&body);
        if let Err(why) = read(inner, account, &payload["event"]).await {
            tracing::debug!(%why, "something from Slack has to wait");
            let came = payload["event_time"].as_i64().unwrap_or(0) * 1000;
            // After a day it doesn't wait any longer.
            if now() - came < 24 * 60 * 60_000 {
                return;
            }
        }
        let _ = inner.store.run(
            "DELETE FROM inbox WHERE account = ?1 AND key = ?2",
            params![account, key],
        );
    }
}

/// One question to Slack's API. An answer without `ok` is an error with its name.
async fn call(
    inner: &Inner,
    account: &str,
    method: &str,
    input: &[(&str, &str)],
) -> Result<Value, Trouble> {
    let values = inner.account_values(account).map_err(Trouble::Failed)?;
    let token = values["accessToken"].as_str().unwrap_or_default().trim();
    let body: String = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(input)
        .finish();
    let asked = json!({
        "url": format!("{API}/{method}"), "method": "POST", "body": body,
        "headers": {
            "Authorization": format!("Bearer {token}"),
            "Content-Type": "application/x-www-form-urlencoded; charset=utf-8",
        },
    });
    let answer = inner.ask_service(account, "Slack", asked).await?;
    if answer.body["ok"] == true {
        return Ok(answer.body);
    }
    let error = answer.body["error"].as_str().unwrap_or("no answer");
    Err(Trouble::Failed(format!("Slack said {error}.")))
}

/// The same, remembered while the program runs. What the token may not see is an empty answer.
async fn known(
    inner: &Inner,
    account: &str,
    method: &str,
    input: &[(&str, &str)],
) -> Result<Value, Trouble> {
    let place = (account.to_owned(), format!("{method} {input:?}"));
    if let Some(found) = lock(&inner.triggers.known).get(&place) {
        return Ok(found.clone());
    }
    let found = match call(inner, account, method, input).await {
        Ok(found) => found,
        Err(Trouble::Failed(why)) if why.starts_with("Slack said") && method != "auth.test" => {
            Value::Null
        }
        Err(trouble) => return Err(trouble),
    };
    let mut all = lock(&inner.triggers.known);
    if all.len() > 5000 {
        all.clear();
    }
    all.insert(place, found.clone());
    Ok(found)
}

/// Slack writes three signs in its own way.
fn plain(text: &str, me: &str) -> String {
    let text = text.replace(&format!("<@{me}>"), "");
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    clip(text.trim(), 12_000)
}

fn ms(ts: &str) -> i64 {
    ts.parse::<f64>()
        .map_or(0, |seconds| (seconds * 1000.0) as i64)
}

/// Whether a message was written by a person. What an app posts, also under a person's name, starts nothing.
fn typed(event: &Value) -> bool {
    let kind = event["subtype"].as_str().unwrap_or_default();
    event["bot_id"].is_null()
        && event["app_id"].is_null()
        && matches!(kind, "" | "file_share" | "thread_broadcast")
}

async fn read(inner: &Arc<Inner>, account: &str, event: &Value) -> Done<()> {
    let words = |trouble: Trouble| trouble.words();
    let reaction = event["type"] == "reaction_added";
    let user = event["user"].as_str().unwrap_or_default();
    if user.is_empty() || (!reaction && !typed(event)) {
        return Ok(());
    }
    let own = known(inner, account, "auth.test", &[])
        .await
        .map_err(words)?;
    let me = own["user_id"].as_str().unwrap_or_default();
    // A bot's token never belongs to a person. Under a person's own one, only what they typed is theirs.
    if user == me && (!own["bot_id"].is_null() || (!reaction && event["client_msg_id"].is_null())) {
        return Ok(());
    }
    let place = if reaction { &event["item"] } else { event };
    let (Some(channel), Some(ts)) = (place["channel"].as_str(), place["ts"].as_str()) else {
        return Ok(());
    };
    let thread = event["thread_ts"].as_str().unwrap_or(ts);
    let person = known(inner, account, "users.info", &[("user", user)])
        .await
        .map_err(words)?;
    let mut names = vec![user.to_owned()];
    names.extend(
        person["user"]["profile"]["email"]
            .as_str()
            .map(str::to_owned),
    );
    let who = || {
        if user == me {
            Who::Owner
        } else {
            Who::Person(names.clone())
        }
    };
    let name = [
        &person["user"]["profile"]["display_name"],
        &person["user"]["real_name"],
    ]
    .into_iter()
    .filter_map(Value::as_str)
    .find(|name| !name.is_empty())
    .unwrap_or("Someone")
    .to_owned();
    let direct = event["channel_type"] == "im";
    let info = known(
        inner,
        account,
        "conversations.info",
        &[("channel", channel)],
    )
    .await
    .map_err(words)?;
    let channel_name = match info["channel"]["name"].as_str() {
        _ if direct => format!("a message from {name}"),
        Some(name) => format!("#{name}"),
        None => channel.to_owned(),
    };
    let raw = event["text"].as_str().unwrap_or_default();
    let mentions = event["type"] == "app_mention" || direct || raw.contains(&format!("<@{me}>"));
    let message = plain(raw, me);

    let triggers = inner
        .store
        .triggers("kind = 'slack_trigger' AND account = ?1", [account])?;
    let mut answered = HashSet::new();
    for trigger in triggers.iter().filter(|_| !reaction) {
        if !trigger.allows(&who()) {
            continue;
        }
        let spot = format!("{channel}:{thread}");
        if inner.pick_folder(trigger, &spot, &message)? {
            answered.insert(trigger.workflow.clone());
            continue;
        }
        let Some((chat, about)) = inner.chat_in(trigger, &spot)? else {
            continue;
        };
        answered.insert(trigger.workflow.clone());
        let event = Happened {
            // A mention in a thread comes twice, as a message and as a mention.
            key: format!("slack:reply:{channel}:{ts}"),
            at: ms(ts),
            title: format!("{name} wrote in {channel_name}"),
            who: who(),
            output: json!({ "author": name, "text": message }),
            about,
            chat: Some(chat),
        };
        inner.happened(trigger, vec![event])?;
    }

    for trigger in triggers {
        if answered.contains(&trigger.workflow)
            || !matches(&trigger, event, mentions, channel, &channel_name)
        {
            continue;
        }
        let (said, author) = if reaction {
            reacted_to(inner, account, channel, ts, me)
                .await
                .map_err(words)?
        } else {
            (message.clone(), name.clone())
        };
        let link = known(
            inner,
            account,
            "chat.getPermalink",
            &[("channel", channel), ("message_ts", ts)],
        )
        .await
        .map_err(words)?;
        let words = match trigger.event() {
            "reaction" => format!("{name} reacted in {channel_name}"),
            "mention" => format!("{name} asked in {channel_name}"),
            _ => format!("{name} wrote in {channel_name}"),
        };
        let emoji = event["reaction"].as_str().unwrap_or_default();
        let mark = if reaction {
            format!(":{user}:{emoji}")
        } else {
            String::new()
        };
        let at = if reaction {
            event["event_ts"].as_str().unwrap_or(ts)
        } else {
            ts
        };
        let happened = Happened {
            key: format!("slack:{}:{channel}:{ts}{mark}", trigger.event()),
            at: ms(at),
            title: format!("{words}: {}", clip(&said, 120)),
            who: who(),
            output: json!({
                "event": trigger.event(), "text": said, "author": author, "by": name, "byId": user,
                "channel": channel, "channelName": channel_name.trim_start_matches('#'), "ts": ts,
                "thread": thread, "reaction": emoji, "url": link["permalink"],
            }),
            about: json!({
                "place": channel, "placeName": channel_name, "channel": channel, "thread": format!("{channel}:{thread}"),
                "url": link["permalink"], "title": channel_name,
            }),
            chat: None,
        };
        inner.happened(&trigger, vec![happened])?;
    }
    Ok(())
}

fn matches(trigger: &Trigger, event: &Value, mentions: bool, channel: &str, name: &str) -> bool {
    let kind = match trigger.event() {
        "reaction" => {
            let wanted = trigger.text("reaction").trim_matches(':').to_owned();
            event["type"] == "reaction_added"
                && (wanted.is_empty() || event["reaction"] == wanted.as_str())
        }
        "mention" => event["type"] != "reaction_added" && mentions,
        // What people answer in a thread belongs to the message that started it.
        _ => {
            event["type"] == "message"
                && (event["thread_ts"].is_null() || event["thread_ts"] == event["ts"])
        }
    };
    let channels = trigger.lines("channel");
    kind && (channels.is_empty()
        || channels
            .iter()
            .any(|each| each == channel || same_name(each, name)))
}

/// The message someone reacted to, and who wrote it.
async fn reacted_to(
    inner: &Inner,
    account: &str,
    channel: &str,
    ts: &str,
    me: &str,
) -> Result<(String, String), Trouble> {
    let input = [
        ("channel", channel),
        ("ts", ts),
        ("latest", ts),
        ("inclusive", "true"),
        ("limit", "1"),
    ];
    let found = known(inner, account, "conversations.replies", &input).await?;
    let message = &found["messages"][0];
    let author = message["user"].as_str().unwrap_or_default().to_owned();
    Ok((
        plain(message["text"].as_str().unwrap_or_default(), me),
        author,
    ))
}

/// Writes in a thread. A name for everyone in the text calls nobody.
pub(super) async fn write(
    inner: &Inner,
    account: &str,
    thread: &str,
    text: &str,
) -> Result<(), Trouble> {
    let (channel, ts) = thread
        .split_once(':')
        .ok_or_else(|| Trouble::Failed("Misty doesn't know that thread.".into()))?;
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let input = [
        ("channel", channel),
        ("thread_ts", ts),
        ("text", &text),
        ("unfurl_links", "false"),
    ];
    call(inner, account, "chat.postMessage", &input)
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(event: &str, channel: &str) -> Trigger {
        Trigger {
            workflow: "w".into(),
            block: "b".into(),
            kind: "slack_trigger".into(),
            account: "a".into(),
            values: json!({ "event": event, "channel": channel, "reaction": ":eyes:" }),
            cursor: Value::Null,
        }
    }

    #[test]
    fn what_an_app_posts_starts_nothing() {
        assert!(typed(&json!({ "user": "U1", "client_msg_id": "x" })));
        assert!(!typed(&json!({ "user": "U1", "bot_id": "B1" })));
        assert!(!typed(
            &json!({ "user": "U1", "subtype": "message_changed" })
        ));
    }

    #[test]
    fn a_block_hears_only_its_own_events() {
        let message = json!({ "type": "message", "ts": "1.2" });
        let answer = json!({ "type": "message", "ts": "1.3", "thread_ts": "1.2" });
        assert!(matches(
            &trigger("message", "#dev"),
            &message,
            false,
            "C1",
            "#dev"
        ));
        assert!(!matches(
            &trigger("message", "#dev"),
            &message,
            false,
            "C2",
            "#ops"
        ));
        assert!(!matches(
            &trigger("message", ""),
            &answer,
            false,
            "C1",
            "#dev"
        ));
        assert!(!matches(
            &trigger("mention", ""),
            &message,
            false,
            "C1",
            "#dev"
        ));
        assert!(matches(
            &trigger("mention", ""),
            &message,
            true,
            "C1",
            "#dev"
        ));
        let eyes = json!({ "type": "reaction_added", "reaction": "eyes" });
        assert!(matches(
            &trigger("reaction", ""),
            &eyes,
            false,
            "C1",
            "#dev"
        ));
        assert_eq!(plain("<@U9> do &lt;this&gt;", "U9"), "do <this>");
    }
}
