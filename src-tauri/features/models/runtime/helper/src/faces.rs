//! Faces in a picture, as the recipe says: a YuNet detector (OpenCV Zoo's export, with its
//! `cls`, `obj`, `bbox` and `kps` outputs for each stride) finds them on a letterboxed copy of the
//! upright picture, overlapping finds are dropped, and each face left is turned upright and scaled
//! onto the recognizer's square by the similarity that best lays its five landmarks on the
//! reference ones, then run through an SFace recognizer for a unit-length vector. Places come back
//! as fractions of the upright picture's width and height.

use image::imageops::FilterType;
use image::RgbImage;
use models_runtime::{reason, Face, FacesRecipe};
use ort::session::Session;
use ort::value::Tensor;

use crate::model::{self, Files};
use crate::picture;

const STRIDES: [usize; 3] = [8, 16, 32];
const MOST_FACES: usize = 30;
const MOST_FOUND: usize = 1000;
const LEAST_SIDE: f32 = 24.0;
const WORKING_SIDE: u32 = 1600;
const ALIGNED_SIDE: f32 = 112.0;
const REFERENCE: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

pub(crate) struct FaceModels {
    detector: Session,
    detector_input: String,
    width: usize,
    height: usize,
    recognizer: Session,
    recognizer_input: String,
    recognizer_output: String,
    aligned_width: usize,
    aligned_height: usize,
    score: f32,
    nms: f32,
}

#[derive(Clone, Copy)]
struct Found {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    score: f32,
    marks: [[f32; 2]; 5],
}

fn square(session: &Session, fallback: usize) -> Result<(String, usize, usize), String> {
    let [input] = session.inputs() else {
        return Err(reason("model"));
    };
    let shape = input.dtype().tensor_shape().map(|shape| shape.to_vec());
    let (height, width) = match shape.as_deref() {
        Some([_, 3, height, width]) if *height > 0 && *width > 0 => {
            (*height as usize, *width as usize)
        }
        Some([_, 3, _, _]) => (fallback, fallback),
        _ => return Err(reason("model")),
    };
    if !(32..=2048).contains(&height) || !(32..=2048).contains(&width) {
        return Err(reason("model"));
    }
    Ok((input.name().to_string(), height, width))
}

fn has_output(session: &Session, name: &str) -> bool {
    session.outputs().iter().any(|output| output.name() == name)
}

fn overlap(left: &Found, right: &Found) -> f32 {
    let width = (left.left + left.width).min(right.left + right.width) - left.left.max(right.left);
    let height = (left.top + left.height).min(right.top + right.height) - left.top.max(right.top);
    if width <= 0.0 || height <= 0.0 {
        return 0.0;
    }
    let shared = width * height;
    let union = left.width * left.height + right.width * right.height - shared;
    if union <= 0.0 {
        0.0
    } else {
        shared / union
    }
}

fn similarity(from: &[[f32; 2]; 5], to: &[[f32; 2]; 5]) -> Option<[f32; 4]> {
    let count = from.len() as f32;
    let mean = |points: &[[f32; 2]; 5]| {
        let (x, y) = points
            .iter()
            .fold((0.0, 0.0), |(x, y), point| (x + point[0], y + point[1]));
        [x / count, y / count]
    };
    let (from_mean, to_mean) = (mean(from), mean(to));
    let (mut along, mut across, mut spread) = (0f32, 0f32, 0f32);
    for (source, target) in from.iter().zip(to) {
        let (px, py) = (source[0] - from_mean[0], source[1] - from_mean[1]);
        let (qx, qy) = (target[0] - to_mean[0], target[1] - to_mean[1]);
        along += px * qx + py * qy;
        across += px * qy - py * qx;
        spread += px * px + py * py;
    }
    if !spread.is_finite() || spread <= f32::EPSILON {
        return None;
    }
    let (a, b) = (along / spread, across / spread);
    let shift_x = to_mean[0] - (a * from_mean[0] - b * from_mean[1]);
    let shift_y = to_mean[1] - (b * from_mean[0] + a * from_mean[1]);
    let all = [a, b, shift_x, shift_y];
    (all.iter().all(|value| value.is_finite()) && a * a + b * b > f32::EPSILON).then_some(all)
}

fn sample(picture: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let mut color = [0f32; 3];
    if !x.is_finite() || !y.is_finite() {
        return color;
    }
    let (left, top) = (x.floor(), y.floor());
    let (along, down) = (x - left, y - top);
    let (width, height) = (i64::from(picture.width()), i64::from(picture.height()));
    for (step_x, step_y, weight) in [
        (0, 0, (1.0 - along) * (1.0 - down)),
        (1, 0, along * (1.0 - down)),
        (0, 1, (1.0 - along) * down),
        (1, 1, along * down),
    ] {
        let (column, row) = (left as i64 + step_x, top as i64 + step_y);
        if weight <= 0.0 || column < 0 || row < 0 || column >= width || row >= height {
            continue;
        }
        let pixel = picture.get_pixel(column as u32, row as u32);
        for (total, value) in color.iter_mut().zip(pixel.0) {
            *total += weight * f32::from(value);
        }
    }
    color
}

impl FaceModels {
    pub(crate) fn open(files: &Files, recipe: &FacesRecipe) -> Result<Self, String> {
        let detector = model::session(&files.required(&recipe.detector)?)?;
        let fallback = recipe.input as usize;
        let (detector_input, height, width) = square(&detector, fallback)?;
        if height % 32 != 0 || width % 32 != 0 {
            return Err(reason("model"));
        }
        for stride in STRIDES {
            for head in ["cls", "obj", "bbox", "kps"] {
                if !has_output(&detector, &format!("{head}_{stride}")) {
                    return Err(reason("model"));
                }
            }
        }
        let recognizer = model::session(&files.required(&recipe.recognizer)?)?;
        let (recognizer_input, aligned_height, aligned_width) =
            square(&recognizer, ALIGNED_SIDE as usize)?;
        let recognizer_output = recognizer
            .outputs()
            .first()
            .map(|output| output.name().to_string())
            .ok_or_else(|| reason("model"))?;
        Ok(Self {
            detector,
            detector_input,
            width,
            height,
            recognizer,
            recognizer_input,
            recognizer_output,
            aligned_width,
            aligned_height,
            score: recipe.score,
            nms: recipe.nms,
        })
    }

    pub(crate) fn faces(&mut self, bytes: &[u8]) -> Result<Vec<Face>, String> {
        let picture = picture::decode(bytes)?;
        let (width, height) = (picture.width(), picture.height());
        if width == 0 || height == 0 {
            return Err(reason("picture"));
        }
        let working = if width.max(height) > WORKING_SIDE {
            picture.thumbnail(WORKING_SIDE, WORKING_SIDE)
        } else {
            picture
        }
        .to_rgb8();
        let shrink = working.width() as f32 / width as f32;
        let found = self.detect(&working)?;
        let (working_width, working_height) = (working.width() as f32, working.height() as f32);
        let mut faces = Vec::new();
        for face in found {
            if face.width / shrink < LEAST_SIDE || face.height / shrink < LEAST_SIDE {
                continue;
            }
            let left = face.left.clamp(0.0, working_width);
            let top = face.top.clamp(0.0, working_height);
            let right = (face.left + face.width).clamp(0.0, working_width);
            let bottom = (face.top + face.height).clamp(0.0, working_height);
            if right <= left || bottom <= top {
                continue;
            }
            let Some(vector) = self.recognize(&working, &face.marks)? else {
                continue;
            };
            faces.push(Face {
                x: left / working_width,
                y: top / working_height,
                w: (right - left) / working_width,
                h: (bottom - top) / working_height,
                score: face.score,
                vector,
            });
            if faces.len() == MOST_FACES {
                break;
            }
        }
        Ok(faces)
    }

    fn detect(&mut self, working: &RgbImage) -> Result<Vec<Found>, String> {
        let (width, height) = (self.width, self.height);
        let fit = (width as f32 / working.width() as f32).min(height as f32 / working.height() as f32);
        let fitted_width = ((working.width() as f32 * fit).round() as u32).clamp(1, width as u32);
        let fitted_height = ((working.height() as f32 * fit).round() as u32).clamp(1, height as u32);
        let fitted = image::imageops::resize(
            working,
            fitted_width,
            fitted_height,
            FilterType::Triangle,
        );
        let scale_x = fitted_width as f32 / working.width() as f32;
        let scale_y = fitted_height as f32 / working.height() as f32;
        let plane = width * height;
        let mut pixels = vec![0f32; plane * 3];
        for (column, row, pixel) in fitted.enumerate_pixels() {
            let place = row as usize * width + column as usize;
            let [red, green, blue] = pixel.0;
            pixels[place] = f32::from(blue);
            pixels[plane + place] = f32::from(green);
            pixels[2 * plane + place] = f32::from(red);
        }
        drop(fitted);
        let tensor =
            Tensor::from_array(([1, 3, height, width], pixels)).map_err(|_| reason("failed"))?;
        let outputs = self
            .detector
            .run(ort::inputs![self.detector_input.as_str() => tensor])
            .map_err(|error| {
                eprintln!("misty-models: {error}");
                reason("failed")
            })?;
        let mut found = Vec::new();
        for stride in STRIDES {
            let (rows, columns) = (height / stride, width / stride);
            let cells = rows * columns;
            let head = |name: &str, each: usize| -> Result<&[f32], String> {
                let value = outputs
                    .get(format!("{name}_{stride}"))
                    .ok_or_else(|| reason("model"))?;
                let (_, data) = value
                    .try_extract_tensor::<f32>()
                    .map_err(|_| reason("model"))?;
                if data.len() == cells * each {
                    Ok(data)
                } else {
                    Err(reason("model"))
                }
            };
            let (sure, object, boxes, marks) =
                (head("cls", 1)?, head("obj", 1)?, head("bbox", 4)?, head("kps", 10)?);
            let step = stride as f32;
            for cell in 0..cells {
                let score =
                    (sure[cell].clamp(0.0, 1.0) * object[cell].clamp(0.0, 1.0)).sqrt();
                if !score.is_finite() || score < self.score {
                    continue;
                }
                let (row, column) = ((cell / columns) as f32, (cell % columns) as f32);
                let at = &boxes[cell * 4..cell * 4 + 4];
                let centre_x = (column + at[0]) * step;
                let centre_y = (row + at[1]) * step;
                let box_width = at[2].min(20.0).exp() * step;
                let box_height = at[3].min(20.0).exp() * step;
                let points = &marks[cell * 10..cell * 10 + 10];
                let mut landmarks = [[0f32; 2]; 5];
                for (mark, point) in landmarks.iter_mut().zip(points.chunks_exact(2)) {
                    *mark = [
                        (column + point[0]) * step / scale_x,
                        (row + point[1]) * step / scale_y,
                    ];
                }
                found.push(Found {
                    left: (centre_x - box_width / 2.0) / scale_x,
                    top: (centre_y - box_height / 2.0) / scale_y,
                    width: box_width / scale_x,
                    height: box_height / scale_y,
                    score,
                    marks: landmarks,
                });
            }
        }
        found.sort_by(|left, right| right.score.total_cmp(&left.score));
        found.truncate(MOST_FOUND);
        let mut kept: Vec<Found> = Vec::new();
        for face in found {
            if kept.iter().all(|other| overlap(other, &face) <= self.nms) {
                kept.push(face);
            }
        }
        Ok(kept)
    }

    fn recognize(
        &mut self,
        working: &RgbImage,
        marks: &[[f32; 2]; 5],
    ) -> Result<Option<Vec<f32>>, String> {
        let (width, height) = (self.aligned_width, self.aligned_height);
        let (stretch_x, stretch_y) = (width as f32 / ALIGNED_SIDE, height as f32 / ALIGNED_SIDE);
        let reference = REFERENCE.map(|[x, y]| [x * stretch_x, y * stretch_y]);
        let Some([a, b, shift_x, shift_y]) = similarity(marks, &reference) else {
            return Ok(None);
        };
        let length = a * a + b * b;
        let plane = width * height;
        let mut pixels = vec![0f32; plane * 3];
        for row in 0..height {
            for column in 0..width {
                let (x, y) = (column as f32 - shift_x, row as f32 - shift_y);
                let source_x = (a * x + b * y) / length;
                let source_y = (a * y - b * x) / length;
                let place = row * width + column;
                let [red, green, blue] = sample(working, source_x, source_y);
                pixels[place] = red;
                pixels[plane + place] = green;
                pixels[2 * plane + place] = blue;
            }
        }
        let tensor =
            Tensor::from_array(([1, 3, height, width], pixels)).map_err(|_| reason("failed"))?;
        let outputs = self
            .recognizer
            .run(ort::inputs![self.recognizer_input.as_str() => tensor])
            .map_err(|error| {
                eprintln!("misty-models: {error}");
                reason("failed")
            })?;
        let value = outputs
            .get(self.recognizer_output.as_str())
            .ok_or_else(|| reason("model"))?;
        let (_, data) = value
            .try_extract_tensor::<f32>()
            .map_err(|_| reason("model"))?;
        if data.is_empty() || data.iter().any(|value| !value.is_finite()) {
            return Err(reason("model"));
        }
        Ok(Some(model::normalized(data.to_vec())))
    }
}
