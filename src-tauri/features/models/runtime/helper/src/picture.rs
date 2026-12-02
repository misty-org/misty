//! Pictures into vectors, as the model's recipe says: the picture turned upright, made RGB, resized
//! to the model's square, scaled and normalized by the recipe's (or the preprocessor's) mean and
//! spread, run through the recipe's model file, and its output pooled, with unit length.

use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader};
use models_runtime::{reason, PictureRecipe, Pooling};
use ort::session::Session;
use ort::value::Tensor;
use serde_json::Value;

use crate::model::{self, Files};
use crate::text;

pub(crate) struct PictureModel {
    session: Session,
    input: String,
    output: String,
    pooling: Pooling,
    scaling: Scaling,
}

pub(crate) struct Scaling {
    pub(crate) side: u32,
    scale: f32,
    mean: [f32; 3],
    spread: [f32; 3],
}

fn three(config: Option<&Value>, key: &str, fallback: f32) -> [f32; 3] {
    let values = config
        .and_then(|config| config.get(key))
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_f64)
                .map(|value| value as f32)
                .collect::<Vec<_>>()
        });
    match values.as_deref() {
        Some([red, green, blue]) => [*red, *green, *blue],
        Some([one]) => [*one; 3],
        _ => [fallback; 3],
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| reason("picture"))?;
    let mut decoder = reader.into_decoder().map_err(|_| reason("picture"))?;
    let orientation = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| reason("picture"))?;
    if let Some(orientation) = orientation {
        picture.apply_orientation(orientation);
    }
    Ok(picture)
}

impl Scaling {
    pub(crate) fn read(
        files: &Files,
        size: Option<u32>,
        mean: Option<[f32; 3]>,
        std: Option<[f32; 3]>,
    ) -> Result<Self, String> {
        let config = files.json("preprocessor")?;
        let config = config.as_ref();
        let side = size
            .map(f64::from)
            .or_else(|| model::number(config, &["size", "height"]))
            .or_else(|| model::number(config, &["size", "shortest_edge"]))
            .or_else(|| model::number(config, &["size"]))
            .filter(|side| (16.0..=1024.0).contains(side))
            .unwrap_or(224.0) as u32;
        let scale = model::number(config, &["rescale_factor"])
            .filter(|scale| *scale > 0.0)
            .unwrap_or(1.0 / 255.0) as f32;
        let spread = std.unwrap_or_else(|| three(config, "image_std", 0.5));
        if spread.iter().any(|value| *value <= 0.0) {
            return Err(reason("model"));
        }
        Ok(Self {
            side,
            scale,
            mean: mean.unwrap_or_else(|| three(config, "image_mean", 0.5)),
            spread,
        })
    }

    pub(crate) fn pixels(&self, bytes: &[u8]) -> Result<Vec<f32>, String> {
        let mut picture = decode(bytes)?;
        if picture.width() == 0 || picture.height() == 0 {
            return Err(reason("picture"));
        }
        let side = self.side;
        if picture.width() > side * 4 || picture.height() > side * 4 {
            picture = picture.thumbnail_exact(side * 2, side * 2);
        }
        let picture = picture
            .resize_exact(side, side, FilterType::CatmullRom)
            .to_rgb8();
        let area = (side * side) as usize;
        let mut pixels = vec![0f32; area * 3];
        for (place, pixel) in picture.pixels().enumerate() {
            for channel in 0..3 {
                let value = f32::from(pixel.0[channel]) * self.scale;
                pixels[channel * area + place] =
                    (value - self.mean[channel]) / self.spread[channel];
            }
        }
        Ok(pixels)
    }
}

impl PictureModel {
    pub(crate) fn open(files: &Files, recipe: &PictureRecipe) -> Result<Self, String> {
        let session = model::session(&files.required(&recipe.model)?)?;
        Ok(Self {
            session,
            input: recipe.input.clone(),
            output: recipe.output.clone(),
            pooling: recipe.pooling,
            scaling: Scaling::read(files, recipe.size, recipe.mean, recipe.std)?,
        })
    }

    pub(crate) fn embed(&mut self, bytes: &[u8]) -> Result<Vec<f32>, String> {
        let pixels = self.scaling.pixels(bytes)?;
        let side = self.scaling.side as usize;
        let tensor =
            Tensor::from_array(([1, 3, side, side], pixels)).map_err(|_| reason("failed"))?;
        let outputs = self
            .session
            .run(ort::inputs![self.input.as_str() => tensor])
            .map_err(|error| {
                eprintln!("misty-models: {error}");
                reason("failed")
            })?;
        let value = outputs
            .get(self.output.as_str())
            .ok_or_else(|| reason("model"))?;
        let (dims, data) = value
            .try_extract_tensor::<f32>()
            .map_err(|_| reason("model"))?;
        let pooled = match self.pooling {
            Pooling::Pooled => text::pooled(dims, data, 1)?,
            Pooling::First => text::first(dims, data, 1)?,
            Pooling::Mean => text::averaged(dims, data, 1)?,
        };
        pooled.into_iter().next().ok_or_else(|| reason("model"))
    }
}
