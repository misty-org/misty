//! What every model shares: finding its files inside its own folder by role, reading its JSON
//! configs, opening an ONNX Runtime session, and the vector arithmetic on what comes out.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use models_runtime::reason;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use serde_json::Value;

pub(crate) struct Files<'a> {
    dir: &'a Path,
    names: &'a BTreeMap<String, String>,
}

impl<'a> Files<'a> {
    pub(crate) fn new(dir: &'a Path, names: &'a BTreeMap<String, String>) -> Self {
        Self { dir, names }
    }

    pub(crate) fn optional(&self, role: &str) -> Result<Option<PathBuf>, String> {
        let Some(name) = self.names.get(role) else {
            return Ok(None);
        };
        let relative = Path::new(name);
        let inside = !name.is_empty()
            && relative
                .components()
                .all(|component| matches!(component, Component::Normal(_)));
        if !inside {
            return Err(reason("model"));
        }
        Ok(Some(self.dir.join(relative)))
    }

    pub(crate) fn required(&self, role: &str) -> Result<PathBuf, String> {
        self.optional(role)?.ok_or_else(|| reason("model"))
    }

    pub(crate) fn json(&self, role: &str) -> Result<Option<Value>, String> {
        let Some(path) = self.optional(role)? else {
            return Ok(None);
        };
        let text = std::fs::read(&path).map_err(|_| reason("model"))?;
        serde_json::from_slice(&text)
            .map(Some)
            .map_err(|_| reason("model"))
    }
}

pub(crate) fn threads() -> usize {
    let cores = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(2);
    cores.saturating_sub(1).clamp(1, 4)
}

pub(crate) fn session(path: &Path) -> Result<Session, String> {
    static RUNTIME: std::sync::Once = std::sync::Once::new();
    RUNTIME.call_once(crate::use_linked_runtime);
    let failed = |error: &dyn std::fmt::Display| {
        eprintln!("worker: {error}");
        reason("model")
    };
    Session::builder()
        .map_err(|error| failed(&error))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|error| failed(&error))?
        .with_intra_threads(threads())
        .map_err(|error| failed(&error))?
        .commit_from_file(path)
        .map_err(|error| failed(&error))
}

pub(crate) fn input_names(session: &Session) -> Vec<String> {
    session
        .inputs()
        .iter()
        .map(|input| input.name().to_string())
        .collect()
}

pub(crate) fn normalized(mut vector: Vec<f32>) -> Vec<f32> {
    let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        for value in &mut vector {
            *value /= length;
        }
    }
    vector
}

pub(crate) fn cosine(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

pub(crate) fn number(config: Option<&Value>, path: &[&str]) -> Option<f64> {
    let mut value = config?;
    for key in path {
        value = value.get(key)?;
    }
    value.as_f64()
}

pub(crate) fn text(config: Option<&Value>, key: &str) -> Option<String> {
    let value = config?.get(key)?;
    value
        .as_str()
        .or_else(|| value.get("content").and_then(Value::as_str))
        .map(str::to_string)
}
