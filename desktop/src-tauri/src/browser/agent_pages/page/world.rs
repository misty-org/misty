use super::AgentPage;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

const WORLD: &str = "misty-agent-page";

type Worlds = HashMap<String, (String, i64)>;

fn worlds() -> &'static Mutex<Worlds> {
    static WORLDS: OnceLock<Mutex<Worlds>> = OnceLock::new();
    WORLDS.get_or_init(Mutex::default)
}

impl AgentPage {
    /// Runs the body of an async function beside the page: it shares the page's content with its
    /// scripts, but they can neither see nor change it. `frame` is one from `frames`.
    pub(in crate::browser) async fn beside(
        &self,
        frame: Option<u64>,
        body: String,
    ) -> Result<String, String> {
        let expression = format!("(async () => {{\n{body}\n}})()");
        let answer = match frame {
            None => {
                let context = self.main_world().await?;
                let first = self
                    .evaluate_in(None, Some(context), expression.clone())
                    .await;
                match first {
                    Ok(value) => Ok(value),
                    // The page moved on, and took its world with it.
                    Err(_) => {
                        self.forget_world();
                        let context = self.main_world().await?;
                        self.evaluate_in(None, Some(context), expression).await
                    }
                }
            }
            Some(id) => {
                let target = super::frames::target(self.id(), id).ok_or("The frame is gone.")?;
                let session = target.session.as_deref();
                let answer = async {
                    let context = self.new_world(session, &target.frame).await?;
                    self.evaluate_in(session, Some(context), expression).await
                }
                .await;
                if answer.is_err() {
                    super::frames::forget(self.id(), id);
                }
                answer
            }
        };
        match answer? {
            Value::String(value) => Ok(value),
            Value::Null => Ok("null".to_owned()),
            _ => Err("The page returned an invalid answer.".to_owned()),
        }
    }

    fn forget_world(&self) {
        if let Ok(mut worlds) = worlds().lock() {
            worlds.remove(self.id());
        }
    }

    async fn new_world(&self, session: Option<&str>, frame: &str) -> Result<i64, String> {
        self.cdp_in(
            session,
            "Page.createIsolatedWorld",
            json!({"frameId": frame, "worldName": WORLD, "grantUniveralAccess": false}),
        )
        .await?["executionContextId"]
            .as_i64()
            .ok_or_else(|| "The page has no document yet.".to_owned())
    }

    pub(super) async fn main_world(&self) -> Result<i64, String> {
        let tree = self.cdp("Page.getFrameTree", json!({})).await?;
        let frame = &tree["frameTree"]["frame"];
        let (Some(frame), Some(document)) = (frame["id"].as_str(), frame["loaderId"].as_str())
        else {
            return Err("The page has no document yet.".to_owned());
        };
        let known = worlds()
            .lock()
            .ok()
            .and_then(|worlds| worlds.get(self.id()).cloned())
            .filter(|(known, _)| known == document);
        if let Some((_, context)) = known {
            return Ok(context);
        }
        let context = self.new_world(None, frame).await?;
        if let Ok(mut worlds) = worlds().lock() {
            worlds.insert(self.id().to_owned(), (document.to_owned(), context));
        }
        Ok(context)
    }
}

pub(in crate::browser) fn forget(id: &str) {
    if let Ok(mut worlds) = worlds().lock() {
        worlds.remove(id);
    }
}
