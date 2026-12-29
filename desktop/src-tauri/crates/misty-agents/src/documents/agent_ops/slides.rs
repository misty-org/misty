//! Steps for a presentation. A step that doesn't say which slide or shape it is for means the one made last in the same
//! call, so that a slide can be made and filled without a look at its IDs in between.

use misty_office::slides;
use serde_json::{json, Value};

use super::fields::{as_words, color, must_be, picture, picture_kind, whole_number, Op, Wrong};
use super::{Done, Engine};

const BASIC_SHAPES: [&str; 5] = ["textbox", "rectangle", "oval", "line", "arrow"];
const CHART_KINDS: [&str; 4] = ["column", "bar", "line", "pie"];
/// In the order of the engine's own numbers for them.
const TRANSITIONS: [&str; 10] = [
    "none", "cut", "fade", "push", "wipe", "split", "cover", "uncover", "zoom", "reveal",
];
/// A point. Anything smaller was not meant in EMU.
const SMALLEST: i64 = 12_700;
const ROTATION_PER_DEGREE: f64 = 60_000.0;

/// Where a shape is and how big, in EMU.
#[derive(Clone, Copy)]
struct Place {
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
}

impl Place {
    fn payload(self, kind: &str, slide: usize) -> Value {
        json!({ "type": kind, "slide": slide, "x": self.x, "y": self.y, "cx": self.cx, "cy": self.cy })
    }
}

pub(super) struct Editor {
    session: String,
    /// The presentation as the engine last showed it.
    seen: Value,
    made_slide: Option<usize>,
    made_shape: Option<(usize, u32)>,
}

/// The shapes of a slide, with those in a group behind it and `group` saying which one they are in.
pub(crate) fn shapes_of(session: &str, slide: usize) -> Result<Vec<Value>, String> {
    let index = u32::try_from(slide).map_err(|_| "there is no such slide.".to_owned())?;
    let mut read = slides::read(session.to_owned(), Some(index))?;
    let part = read["slides"][0]["part"].clone();
    let Value::Array(shapes) = read["slides"][0]["shapes"].take() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(shapes.len());
    for shape in shapes {
        let group = shape["node"].clone();
        let is_group = shape["kind"] == "group";
        out.push(shape);
        if is_group {
            add_group(session, slide, &part, &group, &mut out)?;
        }
    }
    Ok(out)
}

fn add_group(
    session: &str,
    slide: usize,
    part: &Value,
    group: &Value,
    out: &mut Vec<Value>,
) -> Result<(), String> {
    let act = |action: Value| slides::action(session.to_owned(), action);
    let inside = act(json!({ "type": "group_children", "slide": slide, "group": group }))?;
    let inside = inside["result"]["shapes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for mut shape in inside {
        let node = shape["node"].clone();
        let text = act(json!({ "type": "text_slice", "part": part, "node": node }));
        shape["group"] = group.clone();
        shape["part"] = part.clone();
        shape["kind"] = json!("shape");
        shape["text"] = text.map_or(Value::Null, |text| text["result"]["text"].clone());
        out.push(shape);
    }
    Ok(())
}

impl Editor {
    pub fn new(session: &str) -> Self {
        Self {
            session: session.to_owned(),
            seen: Value::Null,
            made_slide: None,
            made_shape: None,
        }
    }

    fn file(&self) -> Result<Vec<u8>, String> {
        slides::export(self.session.clone(), "pptx".to_owned(), None, None)
    }

    /// The file, with what `done` says was made called as it is there: the engine counts the shapes anew in every file
    /// it opens, and a slide may have moved since.
    pub fn finish(&mut self, done: &mut Done) -> Result<Vec<u8>, String> {
        let file = self.file()?;
        let made = std::mem::take(&mut done.made);
        if made.is_empty() {
            return Ok(file);
        }
        let parts: Vec<Value> = self.see()?["slides"]
            .as_array()
            .map(|list| list.iter().map(|slide| slide["part"].clone()).collect())
            .unwrap_or_default();
        let opened = slides::open(Some(file.clone()), None, None)?;
        let saved = opened["sessionId"].as_str().unwrap_or_default().to_owned();
        let result = made
            .iter()
            .map(|made| self.as_saved(made, &parts, &saved))
            .collect::<Result<Vec<_>, _>>();
        slides::close(saved)?;
        done.made = result?.into_iter().flatten().collect();
        Ok(file)
    }

    /// None for what a later step took away again.
    fn as_saved(
        &self,
        made: &Value,
        parts: &[Value],
        saved: &str,
    ) -> Result<Option<Value>, String> {
        let Some(slide) = parts.iter().position(|part| *part == made["part"]) else {
            return Ok(None);
        };
        let mut out = json!({ "slide": slide });
        if !made["commentId"].is_null() {
            out["commentId"] = made["commentId"].clone();
        }
        let Some(nodes) = made["nodes"].as_array() else {
            return Ok(Some(out));
        };
        let (now, then) = (shapes_of(&self.session, slide)?, shapes_of(saved, slide)?);
        let ids: Vec<Value> = nodes
            .iter()
            .filter_map(|node| now.iter().position(|shape| shape["node"] == *node))
            .filter_map(|at| then.get(at).map(|shape| shape["node"].clone()))
            .collect();
        match ids.as_slice() {
            [] => return Ok(None),
            [id] => out["shapeId"] = id.clone(),
            ids => out["shapeIds"] = json!(ids),
        }
        Ok(Some(out))
    }

    /// Notes something new for the answer, by what the engine calls it until the file is saved.
    fn note(&mut self, slide: usize, mut made: Value, done: &mut Done) -> Result<(), String> {
        made["part"] = self.about(slide)?["part"].clone();
        done.made.push(made);
        Ok(())
    }

    fn act(&mut self, action: Value) -> Result<Value, String> {
        let mut result = slides::action(self.session.clone(), action)?;
        self.seen = result["snapshot"].take();
        Ok(result)
    }

    /// An action that belongs to a step, counted with it.
    fn does(&mut self, action: Value, done: &mut Done) -> Result<Value, String> {
        let result = self.act(action)?;
        done.add(&result);
        Ok(result)
    }

    fn see(&mut self) -> Result<&Value, String> {
        if self.seen.is_null() {
            self.seen = slides::snapshot(self.session.clone(), None)?;
        }
        Ok(&self.seen)
    }

    fn slide_count(&mut self) -> Result<usize, String> {
        Ok(self.see()?["slideCount"].as_u64().unwrap_or(0) as usize)
    }

    fn known_slide(&mut self, key: &str, index: usize) -> Result<usize, Wrong> {
        let count = self.slide_count()?;
        if index < count {
            return Ok(index);
        }
        Err(Wrong::Failed(format!(
            "there is no slide {index} for `{key}`. There are {count}, counted from 0."
        )))
    }

    fn named_slide(&mut self, op: &Op) -> Result<Option<usize>, Wrong> {
        for key in ["slide", "slideIndex"] {
            if let Some(index) = op.whole(key)? {
                return self.known_slide(key, index as usize).map(Some);
            }
        }
        Ok(None)
    }

    fn slide(&mut self, op: &Op) -> Result<usize, Wrong> {
        let slide = match self.named_slide(op)? {
            Some(slide) => slide,
            None => self.made_slide.unwrap_or(0),
        };
        self.known_slide("slide", slide)
    }

    /// What the engine shows of one slide: its place in the file, and which shapes are its title and its body.
    fn about(&mut self, slide: usize) -> Result<Value, String> {
        Ok(self.see()?["slides"][slide].clone())
    }

    /// A shape by its ID, by `title` or `body`, or by a name only it has.
    fn shape_named(&mut self, slide: usize, key: &str, value: &Value) -> Result<Value, Wrong> {
        let shapes = shapes_of(&self.session, slide)?;
        let by_id = |id: &Value| shapes.iter().find(|shape| shape["node"] == *id).cloned();
        let found = if let Some(id) = whole_number(value) {
            by_id(&json!(id))
        } else if let Some(name) = value.as_str() {
            let outline = self.about(slide)?["outline"].take();
            let lower = name.trim().to_lowercase();
            let node = match lower.as_str() {
                "title" => &outline["titleNode"],
                "body" => &outline["bodyNode"],
                _ => &Value::Null,
            };
            let named: Vec<&Value> = shapes
                .iter()
                .filter(|shape| {
                    shape["name"]
                        .as_str()
                        .is_some_and(|name| name.to_lowercase() == lower)
                })
                .collect();
            let digits = lower.parse::<u32>().ok();
            by_id(node)
                .or_else(|| digits.and_then(|id| by_id(&json!(id))))
                .or_else(|| (named.len() == 1).then(|| named[0].clone()))
        } else {
            return Err(must_be(key, "a shape's ID", value));
        };
        found.ok_or_else(|| {
            let there: Vec<String> = shapes
                .iter()
                .map(|shape| match shape["name"].as_str() {
                    Some(name) => format!("{} ({name})", shape["node"]),
                    None => shape["node"].to_string(),
                })
                .collect();
            Wrong::Failed(format!(
                "there is no shape {value} on slide {slide}. {}",
                if there.is_empty() {
                    "It has none.".to_owned()
                } else {
                    format!("It has: {}.", there.join(", "))
                }
            ))
        })
    }

    /// The slide and the shape a step is for.
    fn shape(&mut self, op: &Op) -> Result<(usize, Value), Wrong> {
        if let Some(value) = op.get("shapeId") {
            let slide = self.slide(op)?;
            return Ok((slide, self.shape_named(slide, "shapeId", value)?));
        }
        let named = self.named_slide(op)?;
        match self.made_shape {
            Some((slide, node)) if named.is_none_or(|named| named == slide) => {
                Ok((slide, self.shape_named(slide, "shapeId", &json!(node))?))
            }
            _ => Err(op.missing("shapeId")),
        }
    }

    fn shapes(&mut self, op: &Op) -> Result<(usize, Vec<u32>), Wrong> {
        let values = match op.get("shapeIds") {
            Some(Value::Array(list)) if !list.is_empty() => list.clone(),
            Some(Value::Array(_)) => return Err(Wrong::Shape("`shapeIds` is empty.".to_owned())),
            Some(one) => vec![one.clone()],
            None => {
                let (slide, shape) = self.shape(op)?;
                return Ok((slide, vec![node_of(&shape)]));
            }
        };
        let slide = self.slide(op)?;
        let mut nodes = Vec::with_capacity(values.len());
        for value in &values {
            nodes.push(node_of(&self.shape_named(slide, "shapeIds", value)?));
        }
        Ok((slide, nodes))
    }

    /// A place for something new. What isn't given is as in `usual`.
    fn place(&self, op: &Op, usual: Place, line: bool) -> Result<Place, Wrong> {
        let part = |key: &str, usual: i64| -> Result<i64, Wrong> {
            Ok(op
                .number(key)?
                .map_or(usual, |number| number.round() as i64))
        };
        let place = Place {
            x: part("x", usual.x)?,
            y: part("y", usual.y)?,
            cx: part("width", usual.cx)?,
            cy: part("height", usual.cy)?,
        };
        let small = if line {
            place.cx.max(place.cy)
        } else {
            place.cx.min(place.cy)
        };
        if small < SMALLEST || place.cx < 0 || place.cy < 0 {
            return Err(Wrong::Shape(
                "`x`, `y`, `width` and `height` are in EMU, 914400 to an inch, and that is too small to see."
                    .to_owned(),
            ));
        }
        Ok(place)
    }

    fn made(&mut self, slide: usize, result: &Value, done: &mut Done) -> Result<Value, String> {
        let node = result["result"]["node"].clone();
        self.made_shape = Some((slide, node_of(&result["result"])));
        self.note(slide, json!({ "nodes": [node] }), done)?;
        Ok(node)
    }

    /// New text for a shape, with a paragraph for each line. A line that is indented goes a level down.
    fn write(
        &mut self,
        slide: usize,
        node: &Value,
        text: &str,
        levels: bool,
        done: &mut Done,
    ) -> Result<(), String> {
        let part = self.about(slide)?["part"].clone();
        let level = |from: usize, to: usize, way: &str| {
            json!({
                "type": "text_set_paragraphs", "slide": slide, "part": part, "node": node,
                "start": from, "end": to, "what": 3, "value": way,
            })
        };
        // The new lines are as far down as the first one was, so that goes all the way up before.
        while levels && self.act(level(0, 0, "down"))?["changed"] == json!(true) {}
        let lines: Vec<(usize, &str)> = text
            .lines()
            .map(|line| if levels { bullet(line) } else { (0, line) })
            .collect();
        let whole: Vec<&str> = lines.iter().map(|(_, line)| *line).collect();
        let whole = whole.join("\n");
        self.does(
            json!({ "type": "text_replace_all", "slide": slide, "part": part, "node": node, "text": whole }),
            done,
        )?;
        let mut at = 0;
        for (levels, line) in lines {
            let end = at + line.chars().count();
            for _ in 0..levels {
                self.act(level(at, end, "up"))?;
            }
            at = end + 1;
        }
        Ok(())
    }

    fn layout(&mut self, op: &Op) -> Result<Option<Value>, Wrong> {
        let Some(value) = op.get("layout") else {
            return Ok(None);
        };
        let layouts = self.see()?["layouts"].clone();
        named(&layouts, "ordinal", "layout", value).map(Some)
    }

    fn slide_add(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let count = self.slide_count()?;
        let at = op.whole("at")?.map_or(count, |at| at as usize);
        if at > count {
            return Err(Wrong::Failed(format!("`at` is 0 to {count} here.")));
        }
        let layout = self.layout(op)?;
        let result = self.does(
            json!({ "type": "new_slide", "at": at, "layout": layout }),
            done,
        )?;
        let slide = result["result"]["slide"].as_u64().unwrap_or(at as u64) as usize;
        self.made_slide = Some(slide);
        self.made_shape = None;
        for key in ["title", "body"] {
            let Some(text) = op.text(key)?.filter(|text| !text.trim().is_empty()) else {
                continue;
            };
            let outline = self.about(slide)?["outline"].take();
            let node = outline[format!("{key}Node")].clone();
            if node.is_null() {
                return Err(Wrong::Failed(format!(
                    "that layout has no place for `{key}`. Take another `layout`, or add a textbox."
                )));
            }
            self.write(slide, &node, text, key == "body", done)?;
        }
        if let Some(notes) = op.text("notes")? {
            self.does(
                json!({ "type": "set_notes", "slide": slide, "text": notes }),
                done,
            )?;
        }
        self.note(slide, json!({}), done)?;
        Ok(())
    }

    fn slide_move(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let slide = self.slide(op)?;
        let to = op.whole("to")?.ok_or_else(|| op.missing("to"))? as usize;
        let to = self.known_slide("to", to)?;
        self.does(
            json!({ "type": "move_slide", "from": slide, "to": to }),
            done,
        )?;
        let moved = |at: usize| match at {
            at if at == slide => to,
            at if slide < at && at <= to => at - 1,
            at if to <= at && at < slide => at + 1,
            at => at,
        };
        self.made_slide = self.made_slide.map(moved);
        self.made_shape = self.made_shape.map(|(slide, node)| (moved(slide), node));
        Ok(())
    }

    fn slide_delete(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let slide = self.slide(op)?;
        self.does(json!({ "type": "delete_slide", "slide": slide }), done)?;
        let left = |at: usize| match at.cmp(&slide) {
            std::cmp::Ordering::Less => Some(at),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(at - 1),
        };
        self.made_slide = self.made_slide.and_then(left);
        self.made_shape = self
            .made_shape
            .and_then(|(slide, node)| Some((left(slide)?, node)));
        Ok(())
    }

    fn shape_add(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let slide = self.slide(op)?;
        let kind = op.text("kind")?.unwrap_or("textbox").trim();
        let basic = BASIC_SHAPES
            .iter()
            .find(|name| name.eq_ignore_ascii_case(kind))
            .copied();
        let line = matches!(basic, Some("line" | "arrow"));
        let usual = Place {
            x: 1_828_800,
            y: 1_371_600,
            cx: 3_657_600,
            cy: 914_400,
        };
        let place = self.place(op, usual, line)?;
        let action = if let Some(basic) = basic {
            let mut action = place.payload("insert_shape", slide);
            action["kind"] = json!(basic);
            action
        } else {
            let presets = self.see()?["presetNames"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let preset = presets
                .iter()
                .filter_map(Value::as_str)
                .find(|name| name.eq_ignore_ascii_case(kind))
                .ok_or_else(|| {
                    let known: Vec<&str> = presets.iter().filter_map(Value::as_str).collect();
                    Wrong::Shape(format!(
                        "There is no `kind` `{kind}`. There are: {}, {}.",
                        BASIC_SHAPES.join(", "),
                        known.join(", ")
                    ))
                })?;
            let mut action = place.payload("insert_preset", slide);
            action["preset"] = json!(preset);
            action
        };
        let result = self.does(action, done)?;
        let node = self.made(slide, &result, done)?;
        if let Some(text) = op.text("text")?.filter(|text| !text.is_empty()) {
            if line {
                return Err(Wrong::Shape(format!("A {kind} has no `text`.")));
            }
            self.write(slide, &node, text, false, done)?;
        }
        Ok(())
    }

    fn shape_update(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (slide, shape) = self.shape(op)?;
        let node = shape["node"].clone();
        let mut did = false;
        if ["x", "y", "width", "height", "rotation"]
            .iter()
            .any(|key| op.get(key).is_some())
        {
            let now = |key: &str| shape[key].as_i64().unwrap_or(0);
            let usual = Place {
                x: now("x"),
                y: now("y"),
                cx: now("cx"),
                cy: now("cy"),
            };
            // A line is as thin as it is already.
            let line = usual.cx.min(usual.cy) < SMALLEST;
            let place = self.place(op, usual, line)?;
            let rotation = match op.number("rotation")? {
                Some(degrees) => (degrees.rem_euclid(360.0) * ROTATION_PER_DEGREE).round() as i64,
                None => now("rotation"),
            };
            let mut action = place.payload("set_transform", slide);
            action["node"] = node.clone();
            action["rotation"] = json!(rotation);
            self.does(action, done)?;
            did = true;
        }
        let paint = |key: &str| -> Result<Option<String>, Wrong> {
            Ok(match op.text(key)? {
                None => None,
                Some(text) if text.trim().eq_ignore_ascii_case("none") => Some("none".to_owned()),
                Some(text) => Some(format!("srgb {}", color(key, text)?)),
            })
        };
        let (fill, outline) = (paint("fill")?, paint("outline")?);
        let mut also: Vec<Value> = Vec::new();
        if let Some(spec) = fill {
            also.push(json!({ "type": "set_shape_fill", "spec": spec }));
        }
        if let Some(spec) = outline {
            also.push(json!({ "type": "set_shape_outline", "what": 0, "value": spec }));
        }
        if let Some(link) = op.text("link")? {
            also.push(json!({ "type": "set_shape_link", "url": link }));
        }
        if let Some(text) = op.text("altText")? {
            also.push(json!({ "type": "set_shape_alt_text", "text": text }));
        }
        for mut action in also {
            action["slide"] = json!(slide);
            action["node"] = node.clone();
            self.does(action, done)?;
            did = true;
        }
        if !did {
            return Err(Wrong::Shape("It says nothing to change.".to_owned()));
        }
        Ok(())
    }

    fn shape_arrange(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let how = op.how(&["group", "ungroup", "front", "back", "flip_h", "flip_v"])?;
        let how = how.ok_or_else(|| op.missing("action"))?;
        let (slide, nodes) = self.shapes(op)?;
        if how == "group" {
            if nodes.len() < 2 {
                return Err(Wrong::Shape(
                    "A group needs two `shapeIds` or more.".to_owned(),
                ));
            }
            let result = self.does(
                json!({ "type": "group_shapes", "slide": slide, "nodes": nodes }),
                done,
            )?;
            self.made(slide, &result, done)?;
            // The engine saves no group with a shape in it that the file it opened didn't have.
            if self.file().is_err() {
                return Err(Wrong::Failed(
                    "shapes made in this call can't be in a group yet. Make them in one call and group them in the next."
                        .to_owned(),
                ));
            }
            return Ok(());
        }
        // The first one named ends up behind the others, on either way.
        let nodes: Vec<u32> = if how == "back" {
            nodes.into_iter().rev().collect()
        } else {
            nodes
        };
        for node in nodes {
            let action = match how {
                "ungroup" => json!({ "type": "ungroup_shape", "slide": slide, "node": node }),
                "front" => {
                    json!({ "type": "arrange_order", "slide": slide, "node": node, "order": 0 })
                }
                "back" => {
                    json!({ "type": "arrange_order", "slide": slide, "node": node, "order": 3 })
                }
                _ => {
                    json!({ "type": "arrange_flip", "slide": slide, "node": node, "horizontal": how == "flip_h" })
                }
            };
            let result = self.does(action, done)?;
            if how == "ungroup" {
                self.note(slide, json!({ "nodes": result["result"]["nodes"] }), done)?;
                self.made_shape = None;
            }
        }
        Ok(())
    }

    fn text_format(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (slide, shape) = self.shape(op)?;
        let (part, node) = (shape["part"].clone(), shape["node"].clone());
        let length = shape["text"]
            .as_str()
            .map_or(0, |text| text.chars().count());
        if length == 0 {
            return Err(Wrong::Failed("that shape has no text.".to_owned()));
        }
        let (font, size) = (op.text("font")?, op.number("size")?);
        let paint = op
            .text("color")?
            .map(|text| color("color", text))
            .transpose()?;
        let on = [(0, op.flag("bold")?), (1, op.flag("italic")?)];
        if font.is_none()
            && size.is_none()
            && paint.is_none()
            && on.iter().all(|(_, on)| on.is_none())
        {
            return Err(Wrong::Shape("It says nothing to change.".to_owned()));
        }
        if size.is_some_and(|size| !(1.0..=4_000.0).contains(&size)) {
            return Err(Wrong::Shape("`size` is 1 to 4000 points.".to_owned()));
        }
        let action = |kind: &str| json!({ "type": kind, "slide": slide, "part": part, "node": node, "start": 0, "end": length });
        if font.is_some() || size.is_some() {
            let mut set = action("text_set_font");
            set["family"] = json!(font);
            set["sizeHundredths"] = json!(size.map(|size| (size * 100.0).round() as i64));
            self.does(set, done)?;
        }
        if let Some(hex) = paint {
            let mut set = action("text_set_run");
            set["setting"] = json!(2);
            set["value"] = json!(format!("srgb {hex}"));
            self.does(set, done)?;
        }
        for (toggle, on) in on {
            let Some(on) = on else { continue };
            // The engine only switches, and text that is partly bold becomes bold all over first.
            for _ in 0..2 {
                let mut set = action("text_toggle");
                set["toggle"] = json!(toggle);
                self.does(set, done)?;
                let mut look = action("text_caret");
                look["offset"] = json!(1);
                let flags = self.act(look)?["result"]["flags"].as_u64().unwrap_or(0);
                if (flags >> toggle & 1 == 1) == on {
                    break;
                }
            }
        }
        Ok(())
    }

    fn text_replace(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let find = op.need_words("find")?;
        let with = op.need_text("replace")?;
        for exact in [true, false] {
            let result = self.does(
                json!({ "type": "replace_text_all", "query": find, "with": with, "matchCase": exact }),
                done,
            )?;
            if result["result"]["count"].as_u64().unwrap_or(0) > 0 {
                return Ok(());
            }
        }
        Err(Wrong::Failed(format!(
            "`{find}` isn't in the presentation."
        )))
    }

    fn insert_picture(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        use base64::Engine as _;
        let slide = self.slide(op)?;
        let bytes = picture(op)?;
        let (_, natural) = picture_kind(&bytes).ok_or_else(|| {
            Wrong::Shape("`base64` has to be a PNG, JPEG, GIF, BMP, TIFF or WebP.".to_owned())
        })?;
        let (w, h) = natural.unwrap_or((3.0, 2.0));
        let size = self.see()?["slideSize"].clone();
        let room = |key: &str| size[key].as_f64().unwrap_or(6_858_000.0);
        let (wide, tall) = (room("cx"), room("cy"));
        let (cx, cy) = match (op.number("width")?, op.number("height")?) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, width * h / w),
            (None, Some(height)) => (height * w / h, height),
            // As big as fits in the middle of the slide, with a margin around it.
            (None, None) => {
                let scale = (wide * 0.6 / w).min(tall * 0.6 / h);
                (w * scale, h * scale)
            }
        };
        let usual = Place {
            x: ((wide - cx) / 2.0).round() as i64,
            y: ((tall - cy) / 2.0).round() as i64,
            cx: cx.round() as i64,
            cy: cy.round() as i64,
        };
        let mut action = self
            .place(op, usual, false)?
            .payload("insert_picture", slide);
        action["dataBase64"] = json!(base64::engine::general_purpose::STANDARD.encode(bytes));
        let result = self.does(action, done)?;
        self.made(slide, &result, done)?;
        Ok(())
    }

    fn table_insert(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let slide = self.slide(op)?;
        let cells = op.grid("cells")?.unwrap_or_default();
        let widest = cells.iter().map(Vec::len).max().unwrap_or(0);
        let given = if cells.is_empty() { 2 } else { 1 };
        let rows = (op.whole("rows")?.unwrap_or(given) as usize).max(cells.len());
        let cols = (op.whole("cols")?.unwrap_or(given) as usize).max(widest);
        if rows == 0 || cols == 0 || rows > 200 || cols > 50 {
            return Err(Wrong::Shape(
                "A table has 1 to 200 `rows` and 1 to 50 `cols`.".to_owned(),
            ));
        }
        let usual = Place {
            x: 1_371_600,
            y: 1_828_800,
            cx: 6_400_800,
            cy: 370_840 * rows as i64,
        };
        let mut action = self.place(op, usual, false)?.payload("insert_table", slide);
        action["rows"] = json!(rows);
        action["cols"] = json!(cols);
        let result = self.does(action, done)?;
        let node = self.made(slide, &result, done)?;
        for (row, texts) in cells.iter().enumerate() {
            for (col, text) in texts
                .iter()
                .enumerate()
                .filter(|(_, text)| !text.is_empty())
            {
                self.act(json!({
                    "type": "set_table_cell_text", "slide": slide, "node": node,
                    "row": row, "col": col, "text": text,
                }))?;
            }
        }
        Ok(())
    }

    fn table_edit(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (slide, shape) = self.shape(op)?;
        let table = &shape["table"];
        if table.is_null() {
            return Err(Wrong::Failed(format!(
                "shape {} isn't a table.",
                shape["node"]
            )));
        }
        let row = op.whole("row")?.ok_or_else(|| op.missing("row"))?;
        let col = op.whole("col")?.ok_or_else(|| op.missing("col"))?;
        let text = op.need_text("text")?;
        let size = |key: &str| table[key].as_u64().unwrap_or(0);
        if u64::from(row) >= size("rows") || u64::from(col) >= size("cols") {
            return Err(Wrong::Failed(format!(
                "there is no cell in row {row}, column {col}. That table has {} rows and {} columns, counted from 0.",
                size("rows"),
                size("cols")
            )));
        }
        self.does(
            json!({
                "type": "set_table_cell_text", "slide": slide, "node": shape["node"],
                "row": row, "col": col, "text": text,
            }),
            done,
        )?;
        Ok(())
    }

    fn chart_insert(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let slide = self.slide(op)?;
        let kind = op.choice("kind", &CHART_KINDS)?.unwrap_or("column");
        let title = op.text("title")?.filter(|title| !title.trim().is_empty());
        let usual = Place {
            x: 1_371_600,
            y: 1_371_600,
            cx: 6_400_800,
            cy: 3_657_600,
        };
        let mut place = self.place(op, usual, false)?;
        let data = chart_data(op)?;
        if let Some(title) = title {
            // The engine has no title of a chart's own, so it stands in a line above it.
            let line = Place {
                cy: (place.cy / 6).clamp(SMALLEST, 457_200),
                ..place
            };
            place.y += line.cy;
            place.cy -= line.cy;
            let mut action = line.payload("insert_shape", slide);
            action["kind"] = json!("textbox");
            let result = self.does(action, done)?;
            let node = self.made(slide, &result, done)?;
            self.write(slide, &node, title, false, done)?;
        }
        let mut action = place.payload("insert_chart", slide);
        action["kind"] = json!(kind);
        let result = self.does(action, done)?;
        let node = self.made(slide, &result, done)?;
        if let Some((categories, series)) = data {
            self.act(json!({
                "type": "set_chart_data", "slide": slide, "node": node,
                "categories": categories, "series": series,
            }))?;
        }
        Ok(())
    }

    fn transition(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let slide = self.slide(op)?;
        let kind = op
            .choice("kind", &TRANSITIONS)?
            .ok_or_else(|| op.missing("kind"))?;
        let code = TRANSITIONS.iter().position(|name| *name == kind);
        let duration = op.whole("durationMs")?;
        self.does(
            json!({ "type": "set_transition", "slide": slide, "kind": code, "durationMs": duration }),
            done,
        )?;
        if op.flag("allSlides")?.unwrap_or(false) {
            self.does(json!({ "type": "transition_to_all", "slide": slide }), done)?;
        }
        Ok(())
    }

    fn comments_on(&self, slide: usize) -> Result<Vec<Value>, String> {
        let index = u32::try_from(slide).map_err(|_| "there is no such slide.".to_owned())?;
        let seen = slides::snapshot(self.session.clone(), Some(index))?;
        Ok(seen["comments"].as_array().cloned().unwrap_or_default())
    }

    fn comment(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let how = op
            .how(&["add", "reply", "resolve", "delete"])?
            .unwrap_or("add");
        let named = self.named_slide(op)?;
        if how == "add" {
            let slide = self.slide(op)?;
            let text = op.need_words("text")?;
            let had = self.comments_on(slide)?;
            self.does(
                json!({ "type": "add_comment", "slide": slide, "text": text }),
                done,
            )?;
            let new = self
                .comments_on(slide)?
                .into_iter()
                .find(|comment| had.iter().all(|old| old["id"] != comment["id"]));
            let id = new.map(|comment| comment["id"].clone());
            self.note(slide, json!({ "commentId": id }), done)?;
            return Ok(());
        }
        let id = op.need_words("commentId")?.trim();
        // An ID is only on one slide, so it is found without that slide being named.
        let places = match named {
            Some(slide) => slide..slide + 1,
            None => 0..self.slide_count()?,
        };
        let mut found = None;
        for slide in places {
            if self
                .comments_on(slide)?
                .iter()
                .any(|comment| comment["id"] == id)
            {
                found = Some(slide);
                break;
            }
        }
        let slide = found.ok_or_else(|| {
            Wrong::Failed(format!(
                "there is no comment `{id}`. slides_read lists the ones there are."
            ))
        })?;
        let mut action = json!({ "type": format!("{how}_comment"), "slide": slide, "thread": id });
        if how == "reply" {
            action["text"] = json!(op.need_words("text")?);
        }
        self.does(action, done)?;
        Ok(())
    }

    fn step_back(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let session = self.session.clone();
        let mut result = if op.name() == "undo" {
            slides::undo(session)?
        } else {
            slides::redo(session)?
        };
        self.seen = result["snapshot"].take();
        if result["changed"] != json!(true) {
            return Err(Wrong::Failed(format!(
                "there is nothing to {} in this call.",
                op.name()
            )));
        }
        // The one made last may be gone now.
        self.made_slide = None;
        self.made_shape = None;
        done.changed = true;
        done.count += 1;
        Ok(())
    }
}

fn node_of(shape: &Value) -> u32 {
    shape["node"]
        .as_u64()
        .and_then(|node| u32::try_from(node).ok())
        .unwrap_or(0)
}

/// A line of a slide's text without its bullet, and how many levels down it is: two spaces or a tab for each.
fn bullet(line: &str) -> (usize, &str) {
    let text = line.trim_start();
    let indent = &line[..line.len() - text.len()];
    let spaces: usize = indent.chars().map(|c| if c == '\t' { 2 } else { 1 }).sum();
    let text = ["- ", "* ", "+ ", "• "]
        .iter()
        .find_map(|mark| text.strip_prefix(mark))
        .unwrap_or(text);
    ((spaces / 2).min(8), text.trim_end())
}

/// One of a list by its number or its name.
fn named(list: &Value, id: &str, key: &str, value: &Value) -> Result<Value, Wrong> {
    let list = list.as_array().cloned().unwrap_or_default();
    let found = match value.as_str() {
        Some(name) => list.iter().find(|entry| {
            entry["name"]
                .as_str()
                .is_some_and(|known| known.eq_ignore_ascii_case(name.trim()))
        }),
        None => match whole_number(value) {
            Some(number) => list.iter().find(|entry| entry[id] == json!(number)),
            None => return Err(must_be(key, "a name or a number", value)),
        },
    };
    found.map(|entry| entry[id].clone()).ok_or_else(|| {
        let known: Vec<String> = list
            .iter()
            .map(|entry| {
                format!(
                    "{} {}",
                    entry[id],
                    entry["name"].as_str().unwrap_or_default()
                )
            })
            .collect();
        Wrong::Failed(format!(
            "there is no `{key}` {value}. There are: {}.",
            known.join(", ")
        ))
    })
}

/// The categories and the series.
type ChartData = (Vec<String>, Vec<Value>);

/// A chart's own numbers, if a step brings them.
fn chart_data(op: &Op) -> Result<Option<ChartData>, Wrong> {
    let categories = op.list("categories")?;
    let series = op.list("series")?;
    let (Some(categories), Some(series)) = (categories, series) else {
        return match (categories, series) {
            (None, None) => Ok(None),
            (None, _) => Err(op.missing("categories")),
            (_, _) => Err(op.missing("series")),
        };
    };
    let names: Option<Vec<String>> = categories.iter().map(as_words).collect();
    let names = names
        .filter(|names| !names.is_empty())
        .ok_or_else(|| Wrong::Shape("`categories` has to be a list of texts.".to_owned()))?;
    let mut out = Vec::with_capacity(series.len());
    for (index, one) in series.iter().enumerate() {
        let values = one["values"].as_array().filter(|values| {
            values.len() == names.len()
                && values
                    .iter()
                    .all(|value| value.is_number() || value.is_null())
        });
        let values = values.ok_or_else(|| {
            Wrong::Shape(format!(
                "`series[{index}]` has to be {{\"name\": \"…\", \"values\": […]}} with a number for each of the {} categories.",
                names.len()
            ))
        })?;
        let name = one["name"]
            .as_str()
            .map_or_else(|| format!("Series {}", index + 1), str::to_owned);
        out.push(json!({ "name": name, "values": values }));
    }
    if out.is_empty() {
        return Err(Wrong::Shape("`series` is empty.".to_owned()));
    }
    Ok(Some((names, out)))
}

impl Engine for Editor {
    fn raw(&mut self, action: &str, payload: &Value, done: &mut Done) -> Result<(), String> {
        let result = self.act(payload.clone()).map_err(|why| {
            if !why.contains("Unknown Slides action") {
                return why;
            }
            let names: Vec<&str> = crate::tools::office_ops::office_ops("slides")
                .unwrap_or_default()
                .iter()
                .map(|op| op.name)
                .collect();
            format!(
                "there is no such step. `op` is one of: {}.",
                names.join(", ")
            )
        })?;
        done.add(&result);
        if matches!(action, "new_slide" | "duplicate_slide") {
            self.made_slide = result["result"]["slide"]
                .as_u64()
                .map(|slide| slide as usize);
        }
        Ok(())
    }

    fn step(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        match op.name() {
            "slide_add" => self.slide_add(op, done),
            "slide_duplicate" => {
                let slide = self.slide(op)?;
                let result =
                    self.does(json!({ "type": "duplicate_slide", "slide": slide }), done)?;
                let slide = result["result"]["slide"]
                    .as_u64()
                    .unwrap_or(slide as u64 + 1) as usize;
                self.made_slide = Some(slide);
                self.made_shape = None;
                self.note(slide, json!({}), done)?;
                Ok(())
            }
            "slide_move" => self.slide_move(op, done),
            "slide_delete" => self.slide_delete(op, done),
            "slide_layout" => {
                let slide = self.slide(op)?;
                let layout = self.layout(op)?.ok_or_else(|| op.missing("layout"))?;
                self.does(
                    json!({ "type": "change_layout", "slide": slide, "layout": layout }),
                    done,
                )?;
                Ok(())
            }
            "slide_background" => {
                let slide = self.slide(op)?;
                let hex = color("color", op.need_words("color")?)?;
                self.does(
                    json!({ "type": "set_background", "slide": slide, "mode": "solid", "color": hex }),
                    done,
                )?;
                Ok(())
            }
            "apply_theme" => {
                let value = op.get("theme").ok_or_else(|| op.missing("theme"))?;
                let themes = self.see()?["themes"].clone();
                let theme = named(&themes, "index", "theme", value)?;
                self.does(json!({ "type": "apply_theme", "theme": theme }), done)?;
                Ok(())
            }
            "shape_add" => self.shape_add(op, done),
            "shape_update" => self.shape_update(op, done),
            "shape_delete" => {
                let (slide, nodes) = self.shapes(op)?;
                self.does(
                    json!({ "type": "delete_shapes", "slide": slide, "nodes": nodes }),
                    done,
                )?;
                self.made_shape = self.made_shape.filter(|(_, made)| !nodes.contains(made));
                Ok(())
            }
            "shape_arrange" => self.shape_arrange(op, done),
            "text_set" => {
                let (slide, shape) = self.shape(op)?;
                let text = op.need_text("text")?;
                if shape["text"].is_null() {
                    return Err(Wrong::Failed(format!(
                        "shape {} can't have text of its own. A table's cells are set with table_edit.",
                        shape["node"]
                    )));
                }
                let body = self.about(slide)?["outline"]["bodyNode"] == shape["node"];
                self.write(slide, &shape["node"], text, body, done)?;
                Ok(())
            }
            "text_format" => self.text_format(op, done),
            "text_replace" => self.text_replace(op, done),
            "insert_picture" => self.insert_picture(op, done),
            "table_insert" => self.table_insert(op, done),
            "table_edit" => self.table_edit(op, done),
            "chart_insert" => self.chart_insert(op, done),
            "set_notes" => {
                let slide = self.slide(op)?;
                let notes = op.need_text("notes")?;
                self.does(
                    json!({ "type": "set_notes", "slide": slide, "text": notes }),
                    done,
                )?;
                Ok(())
            }
            "set_transition" => self.transition(op, done),
            "comment_manage" => self.comment(op, done),
            "undo" | "redo" => self.step_back(op, done),
            other => Err(Wrong::Failed(format!("`{other}` can't be done here."))),
        }
    }
}
