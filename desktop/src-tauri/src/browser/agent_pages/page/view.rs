use super::AgentPage;
use base64::Engine;
use serde_json::{json, Value};

const RING: &str = "misty-agent-ring";

fn ring_shown(shown: bool) -> String {
    format!(
        "(() => {{ const ring = document.getElementById('{RING}'); if (ring) ring.style.visibility = '{}'; }})()",
        if shown { "" } else { "hidden" }
    )
}

impl AgentPage {
    /// A picture of part of what the page shows, in the page's own pixels.
    pub(in crate::browser) async fn capture(
        &self,
        [x, y, width, height]: [f64; 4],
        image_width: f64,
        lossless: bool,
    ) -> Result<Value, String> {
        if ![x, y, width, height, image_width]
            .iter()
            .all(|n| n.is_finite())
            || width < 1.0
            || height < 1.0
        {
            return Err("Capture region is invalid.".into());
        }
        let metrics = self.cdp("Page.getLayoutMetrics", json!({})).await?;
        let at = |key: &str| metrics["cssVisualViewport"][key].as_f64().unwrap_or(0.0);
        let scale = image_width / width;
        let format = if lossless { "png" } else { "jpeg" };
        let mut params = json!({
            "format": format,
            "fromSurface": true,
            "clip": {
                "x": at("pageX") + x, "y": at("pageY") + y,
                "width": width, "height": height, "scale": scale,
            },
        });
        if !lossless {
            params["quality"] = json!(80);
        }
        let _ = self.evaluate(ring_shown(false)).await;
        let shot = self.cdp("Page.captureScreenshot", params).await;
        self.run(ring_shown(true));
        let shot = shot?;
        let data = shot["data"].as_str().ok_or("The page gave no picture.")?;
        Ok(json!({
            "dataUrl": format!("data:image/{format};base64,{data}"),
            "width": (width * scale).round(),
            "height": (height * scale).round(),
        }))
    }

    /// A picture of everything the page shows now, `width` pixels wide or as wide as it is.
    pub(in crate::browser) async fn picture(&self, width: Option<f64>) -> Result<String, String> {
        let metrics = self.cdp("Page.getLayoutMetrics", json!({})).await?;
        let size = |key: &str| metrics["cssVisualViewport"][key].as_f64().unwrap_or(0.0);
        let (full, height) = (size("clientWidth"), size("clientHeight"));
        let shot = self
            .capture([0.0, 0.0, full, height], width.unwrap_or(full), false)
            .await?;
        shot["dataUrl"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "The page gave no picture.".into())
    }

    pub(in crate::browser) async fn pdf(&self) -> Result<Vec<u8>, String> {
        let printed = self
            .cdp(
                "Page.printToPDF",
                json!({"printBackground": true, "preferCSSPageSize": true}),
            )
            .await?;
        let data = printed["data"].as_str().ok_or("The page made no PDF.")?;
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "The page's PDF couldn't be read.".into())
    }
}
