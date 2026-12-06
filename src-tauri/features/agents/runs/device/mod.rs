mod device_routing;
mod failure;
pub(crate) mod model_calls;
mod models;
mod screen_calls;
mod text_calls;
pub(crate) mod zod;

use std::sync::Arc;

use serde_json::Value;

pub use failure::{model_call_failure, CallError, DeviceCallFailure};
pub use model_calls::{embed_call, EmbedCall, EmbedImage};
pub use models::{DeviceModels, DeviceRole};

use super::js_json::JsValue;
use crate::model_calls::{ModelError, ModelRoute};
use failure::answered;

pub const MAX_DEVICE_BODY_BYTES: usize = 40 << 20;

pub const DEVICE_CALL_NAMES: [&str; 5] = [
    "screen-model",
    "refine-point",
    "extract",
    "embed",
    "follow-up",
];

fn read_body(body: &str) -> Result<JsValue, CallError> {
    if body.len() > MAX_DEVICE_BODY_BYTES {
        return Err(CallError::call(
            413,
            "body_too_large",
            "This model call is too large.",
        ));
    }
    if body.is_empty() {
        return Ok(JsValue::Object(Vec::new()));
    }
    JsValue::parse(body)
        .filter(|value| value.is_object() || value.as_array().is_some())
        .ok_or_else(CallError::invalid)
}

pub struct DeviceCalls {
    pub(crate) models: Arc<dyn DeviceModels>,
    pub(crate) client: reqwest::Client,
}

impl DeviceCalls {
    pub fn new(models: Arc<dyn DeviceModels>, client: reqwest::Client) -> Self {
        Self { models, client }
    }

    pub(crate) fn on_device(&self, role: DeviceRole) -> Result<(String, ModelRoute), ModelError> {
        let model = self
            .models
            .model_id(role)
            .ok_or_else(|| ModelError::Setup {
                code: "model_key_needed",
                detail: "Choose a model in Settings → Models.".to_owned(),
            })?;
        let route = self.models.route(&model)?;
        Ok((model, route))
    }

    pub async fn device_call(&self, name: &str, body: &str) -> Result<Value, DeviceCallFailure> {
        match name {
            "screen-model" => self.screen_model(body).await,
            "refine-point" => self.refine_point(body).await,
            "extract" => self.extract(body).await,
            "embed" => self.embed(body).await,
            "follow-up" => self.follow_up(body).await,
            _ => Err(DeviceCallFailure {
                status: 404,
                body: serde_json::json!({ "code": "not_found" }),
            }),
        }
    }

    pub async fn screen_model(&self, body: &str) -> Result<Value, DeviceCallFailure> {
        let result = match read_body(body) {
            Ok(body) => screen_calls::screen_model_call(self, &body).await,
            Err(error) => Err(error),
        };
        answered("screen-model", result)
    }

    pub async fn refine_point(&self, body: &str) -> Result<Value, DeviceCallFailure> {
        let result = match read_body(body) {
            Ok(body) => screen_calls::refine_point_call(self, &body).await,
            Err(error) => Err(error),
        };
        answered("refine-point", result)
    }

    pub async fn extract(&self, body: &str) -> Result<Value, DeviceCallFailure> {
        let result = match read_body(body) {
            Ok(body) => text_calls::extract_call(self, &body).await,
            Err(error) => Err(error),
        };
        answered("extract", result)
    }

    pub async fn embed(&self, body: &str) -> Result<Value, DeviceCallFailure> {
        let result = match read_body(body) {
            Ok(body) => self.embed_body(&body).await,
            Err(error) => Err(error),
        };
        answered("embed", result)
    }

    async fn embed_body(&self, body: &JsValue) -> Result<Value, CallError> {
        use zod::{array, checked, integer, object, string};
        let (values, dimensions) = checked(|| {
            let request = object(body)?;
            let values = array(request.get("values"), 1, 64)?
                .iter()
                .map(|value| string(Some(value), 256 << 10).map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            Some((
                values,
                integer(request.get("dimensions"), 1.0, 4096.0)? as u32,
            ))
        })?;
        let (model, route) = self.on_device(DeviceRole::Embedding)?;
        let call = EmbedCall {
            route: &route,
            model: &model,
            values: &values,
            dimensions: Some(dimensions),
            images: None,
        };
        let embeddings = embed_call(&self.client, call).await?;
        if embeddings
            .iter()
            .any(|vector| vector.len() != dimensions as usize)
        {
            return Err(CallError::Call {
                status: 422,
                code: "embedding_dimensions",
                message: format!("The embedding model must give {dimensions}-number vectors."),
            });
        }
        Ok(serde_json::json!({ "model": model, "embeddings": embeddings }))
    }

    pub async fn follow_up(&self, body: &str) -> Result<Value, DeviceCallFailure> {
        let result = match read_body(body) {
            Ok(body) => device_routing::follow_up_call(self, &body).await,
            Err(error) => Err(error),
        };
        answered("follow-up", result)
    }
}
