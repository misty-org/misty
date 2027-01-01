use std::cell::RefCell;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::sync::Arc;

use fontique::{Blob, FontInfoOverride, Script};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, IndentOptions,
    InlineBox, InlineBoxKind, LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
    YieldData,
};

use crate::docs::layout::font_registry::FontRegistry;
use crate::docs::layout::model::{ModelPos, ModelRange};
use crate::docs::layout::text::{
    Decoration, FontId, Glyph, GlyphRun, InlineFloatSide, InlineFloatSpec, InlineImage,
    InlineImageSpec, InlineMathSpec, Line, LineBreak, LineConstraints, LineLayout, LineShaper,
    StyledRun, TextAlignment,
};
use crate::docs::layout::units::{Point, Size, Twip};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct RunBrush {
    color: [u8; 4],
    font: u32,
    size: i32,
    character_scale_percent: u16,
    highlight: [u8; 4],
    shading: [u8; 4],
    double_strike: bool,
    underline_color: [u8; 4],
    underline_style: crate::docs::model::v1::UnderlineStyle,
    emphasis: Option<crate::docs::model::v1::EmphasisMark>,
    border: Option<crate::docs::layout::block::ResolvedEdge>,
    baseline_shift: i32,
    effects: crate::docs::layout::text::GlyphEffects,
    kerning_half_points: Option<u32>,
    ligatures: Option<crate::docs::model::v1::Ligatures>,
}

pub struct ParleyShaper {
    fonts: RefCell<FontContext>,
    layout_cx: RefCell<LayoutContext<RunBrush>>,
    default_family: String,
    families: Vec<(u32, String)>,
    bundled_blobs: HashMap<u64, FontId>,
    registry: FontRegistry,
    unresolved_families: RefCell<BTreeSet<String>>,
}

const HOST_SUPPLIES_BUNDLED_FAMILIES: bool =
    cfg!(all(feature = "viewer-core-fonts", target_arch = "wasm32"));

impl ParleyShaper {
    #[must_use]
    pub fn new() -> Self {
        Self::with_context(FontContext::new())
    }

    #[must_use]
    pub fn without_system_fonts() -> Self {
        Self::with_context(FontContext {
            collection: fontique::Collection::new(fontique::CollectionOptions {
                system_fonts: false,
                ..fontique::CollectionOptions::default()
            }),
            source_cache: parley::fontique::SourceCache::default(),
        })
    }

    fn with_context(mut fonts: FontContext) -> Self {
        let mut families: Vec<(u32, String)> =
            Vec::with_capacity(crate::docs::layout::fonts::FAMILIES.len());
        let mut bundled_blobs: HashMap<u64, FontId> = HashMap::new();
        let mut bundled_family_ids: Vec<_> =
            Vec::with_capacity(crate::docs::layout::fonts::FAMILIES.len());
        for family in crate::docs::layout::fonts::FAMILIES {
            let mut family_id = None;
            let mut registered_slices: Vec<*const u8> = Vec::with_capacity(4);
            for offset in 0..4u32 {
                let bytes = family.face_bytes(offset);
                if registered_slices.contains(&bytes.as_ptr()) {
                    continue;
                }
                registered_slices.push(bytes.as_ptr());
                let blob = Blob::new(Arc::new(bytes.to_vec()));
                bundled_blobs.insert(blob.id(), family.face_id(offset & 1 == 1, offset & 2 == 2));
                let registered = fonts.collection.register_fonts(blob, None);
                if family_id.is_none() {
                    family_id = registered.first().map(|(id, _)| *id);
                }
            }
            if let Some(id) = family_id {
                bundled_family_ids.push(id);
            }
            let name = family_id
                .and_then(|id| fonts.collection.family_name(id).map(str::to_owned))
                .unwrap_or_else(|| family.name.to_owned());
            families.push((family.base, name));
        }
        for code in [
            b"Latn", b"Grek", b"Cyrl", b"Copt", b"Armn", b"Geor", b"Hebr", b"Zyyy",
        ] {
            let script = Script::from_bytes(*code);
            fonts
                .collection
                .append_fallbacks(script, bundled_family_ids.iter().copied());
        }
        let default_family = families
            .iter()
            .find(|(base, _)| *base == crate::docs::layout::fonts::DEFAULT_FAMILY.base)
            .map(|(_, name)| name.clone())
            .expect("the bundled faces register at least one family");
        Self {
            fonts: RefCell::new(fonts),
            layout_cx: RefCell::new(LayoutContext::new()),
            default_family,
            families,
            bundled_blobs,
            registry: FontRegistry::new(),
            unresolved_families: RefCell::new(BTreeSet::new()),
        }
    }

    #[must_use]
    pub fn registry(&self) -> FontRegistry {
        self.registry.clone()
    }

    pub fn register_font(&self, bytes: Vec<u8>) -> Vec<FontId> {
        let blob = Blob::new(Arc::new(bytes));
        let registered = {
            let mut fonts = self.fonts.borrow_mut();
            fonts.collection.register_fonts(blob.clone(), None)
        };
        let mut ids = Vec::new();
        for (_family, infos) in &registered {
            for info in infos {
                ids.push(self.registry.intern(blob.clone(), info.index()));
            }
        }
        ids
    }

    pub fn register_embedded_face(
        &self,
        bytes: Vec<u8>,
        family: &str,
        bold: bool,
        italic: bool,
    ) -> Vec<FontId> {
        let blob = Blob::new(Arc::new(bytes));
        let registered = {
            let mut fonts = self.fonts.borrow_mut();
            fonts.collection.register_fonts(
                blob.clone(),
                Some(FontInfoOverride {
                    family_name: Some(family),
                    width: None,
                    style: Some(if italic {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    }),
                    weight: Some(if bold {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    }),
                    axes: None,
                }),
            )
        };
        let mut ids = Vec::new();
        for (_family, infos) in &registered {
            for info in infos {
                ids.push(self.registry.intern(blob.clone(), info.index()));
            }
        }
        ids
    }

    pub fn register_fallback_font(&self, bytes: Vec<u8>, scripts: &[&str]) -> Vec<FontId> {
        let colour = face_has_colour_glyphs(&bytes);
        let blob = Blob::new(Arc::new(bytes));
        let registered = {
            let mut fonts = self.fonts.borrow_mut();
            let registered = fonts.collection.register_fonts(blob.clone(), None);
            let family_ids: Vec<_> = registered.iter().map(|(family, _)| *family).collect();
            for code in scripts {
                let Ok(code) = <[u8; 4]>::try_from(code.as_bytes()) else {
                    continue;
                };
                let script = Script::from_bytes(code);
                if colour {
                    let ordered: Vec<_> = family_ids
                        .iter()
                        .copied()
                        .chain(
                            fonts
                                .collection
                                .fallback_families(script)
                                .filter(|id| !family_ids.contains(id))
                                .collect::<Vec<_>>(),
                        )
                        .collect();
                    fonts.collection.set_fallbacks(script, ordered.into_iter());
                } else {
                    fonts
                        .collection
                        .append_fallbacks(script, family_ids.iter().copied());
                }
            }
            registered
        };
        let mut ids = Vec::new();
        for (_family, infos) in &registered {
            for info in infos {
                ids.push(self.registry.intern(blob.clone(), info.index()));
            }
        }
        ids
    }

    fn pick_family<'r>(&'r self, fonts: &mut FontContext, run: &'r StyledRun<'_>) -> &'r str {
        if let Some(name) = run.requested_family.as_deref() {
            // Android knows Arial and others by name alone, without a face.
            if fonts.collection.family_by_name(name).is_some() {
                return name;
            }
            self.note_unresolved_family(name);
            if let Some(sub) =
                crate::docs::layout::font_substitution::substitute(name, run.requested_family_kind)
            {
                if let Some(registered) = self.registered_name(sub.family.base) {
                    return registered;
                }
                if HOST_SUPPLIES_BUNDLED_FAMILIES
                    && fonts.collection.family_id(sub.family.name).is_some()
                {
                    return sub.family.name;
                }
            }
        }
        if HOST_SUPPLIES_BUNDLED_FAMILIES
            && let Some(family) = crate::docs::layout::fonts::RESOLVER_FAMILIES
                .iter()
                .find(|family| family.contains(run.font))
            && self.registered_name(family.base).is_none()
            && fonts.collection.family_id(family.name).is_some()
        {
            return family.name;
        }
        self.family_for(run.font)
    }

    fn note_unresolved_family(&self, name: &str) {
        let mut unresolved = self.unresolved_families.borrow_mut();
        if !unresolved.contains(name) {
            unresolved.insert(name.to_owned());
        }
    }

    fn registered_name(&self, base: u32) -> Option<&str> {
        self.families
            .iter()
            .find(|(b, _)| *b == base)
            .map(|(_, name)| name.as_str())
    }

    fn family_for(&self, font: FontId) -> &str {
        self.families
            .iter()
            .rev()
            .find(|(base, _)| font.0 >= *base)
            .map_or(self.default_family.as_str(), |(_, name)| name.as_str())
    }
}

impl Default for ParleyShaper {
    fn default() -> Self {
        Self::new()
    }
}

fn synthesized_effects(
    mut effects: crate::docs::layout::text::GlyphEffects,
    synthesis: &fontique::Synthesis,
) -> crate::docs::layout::text::GlyphEffects {
    effects.synthetic_bold = synthesis.embolden();
    effects.synthetic_oblique = synthesis.skew().is_some();
    effects
}

fn same_bundled_family(a: FontId, b: FontId) -> bool {
    crate::docs::layout::fonts::FAMILIES
        .iter()
        .any(|family| family.contains(a) && family.contains(b))
}

fn face_has_colour_glyphs(bytes: &[u8]) -> bool {
    use skrifa_docs::raw::{TableProvider, TopLevelTable};
    let Ok(font) = skrifa_docs::FontRef::from_index(bytes, 0) else {
        return false;
    };
    for tag in [
        skrifa_docs::raw::tables::colr::Colr::TAG,
        skrifa_docs::raw::tables::cbdt::Cbdt::TAG,
        skrifa_docs::raw::tables::sbix::Sbix::TAG,
    ] {
        if font.data_for_tag(tag).is_some() {
            return true;
        }
    }
    false
}

const CJK_SINGLE_LINE_FACTOR: f32 = 1.2;

fn is_cjk_scalar(ch: char) -> bool {
    crate::docs::layout::script::is_east_asian(ch)
}

fn is_full_width_cjk(ch: char) -> bool {
    is_cjk_scalar(ch) && !matches!(u32::from(ch), 0xFF61..=0xFFDC | 0xFFE8..=0xFFEE)
}

fn full_width_cjk_advance(is_full_width: bool, native: i32, em: i32) -> i32 {
    if is_full_width && native > em {
        em
    } else {
        native
    }
}

fn compact_fallback_glyph_widow(
    layout: &mut LineLayout,
    max_width: Twip,
    final_scalar_is_cjk: bool,
) {
    if !final_scalar_is_cjk || layout.lines.len() != 2 || max_width <= Twip::ZERO {
        return;
    }
    let (head, tail) = layout.lines.split_at_mut(1);
    let previous = &mut head[0];
    let last = &mut tail[0];
    let plain = |line: &Line| {
        line.images.is_empty()
            && line.fields.is_empty()
            && line.text_boxes.is_empty()
            && line.rules.is_empty()
            && line.bars.is_empty()
            && line.runs.iter().all(|run| run.bidi_level % 2 == 0)
    };
    let final_glyphs = last.runs.iter().map(|run| run.glyphs.len()).sum::<usize>();
    if previous.line_break != LineBreak::Wrap
        || last.line_break != LineBreak::ParagraphEnd
        || previous.page_break_after
        || last.page_break_after
        || previous.range.end != last.range.start
        || !plain(previous)
        || !plain(last)
        || previous.runs.is_empty()
        || last.runs.is_empty()
        || final_glyphs != 1
        || last
            .range
            .end
            .offset
            .saturating_sub(last.range.start.offset)
            > 4
        || previous
            .runs
            .iter()
            .chain(&last.runs)
            .any(|run| run.origin.x < Twip::ZERO)
    {
        return;
    }

    let run_end = |run: &GlyphRun| {
        run.glyphs
            .iter()
            .fold(run.origin.x, |x, glyph| x + glyph.advance)
    };
    let previous_end = previous
        .runs
        .iter()
        .map(run_end)
        .max_by_key(|x| x.raw())
        .unwrap_or(Twip::ZERO);
    let last_start = last
        .runs
        .iter()
        .map(|run| run.origin.x)
        .min_by_key(|x| x.raw())
        .unwrap_or(Twip::ZERO);
    let last_end = last
        .runs
        .iter()
        .map(run_end)
        .max_by_key(|x| x.raw())
        .unwrap_or(last_start);
    let combined = previous_end + (last_end - last_start);
    if combined <= max_width || i64::from(combined.raw()) * 100 > i64::from(max_width.raw()) * 103 {
        return;
    }

    let target_baseline = previous
        .runs
        .first()
        .map_or(previous.ascent, |run| run.origin.y);
    let last_baseline = last.runs.first().map_or(last.ascent, |run| run.origin.y);
    for run in &mut last.runs {
        run.origin.x = previous_end + (run.origin.x - last_start);
        run.origin.y = run.origin.y + (target_baseline - last_baseline);
    }
    previous.runs.append(&mut last.runs);

    let numerator = i64::from(max_width.raw());
    let denominator = i64::from(combined.raw());
    for run in &mut previous.runs {
        run.origin.x = Twip((i64::from(run.origin.x.raw()) * numerator / denominator) as i32);
        run.character_scale_percent = ((u64::from(run.character_scale_percent) * numerator as u64
            / denominator as u64) as u16)
            .max(1);
        for glyph in &mut run.glyphs {
            glyph.advance = Twip((i64::from(glyph.advance.raw()) * numerator / denominator) as i32);
        }
    }
    previous.range.end = last.range.end;
    previous.line_break = LineBreak::ParagraphEnd;
    layout.lines.pop();
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct LineBox {
    pub ascent: Twip,
    pub descent: Twip,
    pub height: Twip,
    pub baseline: Twip,
}

pub(crate) fn apply_line_rule(
    ascent: Twip,
    descent: Twip,
    natural: Twip,
    constraints: &LineConstraints,
    inline_box_height: Twip,
) -> LineBox {
    if let Some(exact) = constraints.line_exact {
        let height = exact.raw().max(0);
        let ascent = Twip(ascent.raw().clamp(0, height));
        return LineBox {
            ascent,
            descent: Twip((height - ascent.raw()).max(0)),
            height: Twip(height),
            baseline: ascent,
        };
    }
    let natural = if inline_box_height > Twip::ZERO {
        natural.max(ascent + descent)
    } else {
        natural
    };
    let required = constraints
        .line_at_least
        .filter(|at_least| at_least.raw() > natural.raw())
        .unwrap_or(natural);
    let height = match constraints.line_grid_pitch {
        Some(pitch) if pitch.raw() > 0 => {
            let required = i64::from(required.raw().max(0));
            let pitch = i64::from(pitch.raw());
            let units = required.saturating_add(pitch - 1) / pitch;
            Twip(units.saturating_mul(pitch).clamp(0, i64::from(i32::MAX)) as i32)
        }
        _ => required,
    };
    let at_least_extra = constraints
        .line_at_least
        .map_or(0, |at_least| (at_least.raw() - natural.raw()).max(0));
    let baseline = Twip(ascent.raw().saturating_add(at_least_extra));
    if height.raw() > natural.raw() {
        let extra = height.raw() - natural.raw();
        return LineBox {
            ascent,
            descent: Twip(descent.raw().saturating_add(extra)),
            height,
            baseline,
        };
    }
    LineBox {
        ascent,
        descent,
        height: natural,
        baseline,
    }
}

fn alignment(alignment: TextAlignment, rtl: bool) -> Alignment {
    match (alignment, rtl) {
        (TextAlignment::Start, false) => Alignment::Start,
        (TextAlignment::End, false) => Alignment::End,
        (TextAlignment::Start, true) => Alignment::Right,
        (TextAlignment::End, true) => Alignment::Left,
        (TextAlignment::Center, _) => Alignment::Center,
        (TextAlignment::Justify, _) => Alignment::Justify,
    }
}

fn break_lines_around_floats(
    layout: &mut parley::Layout<RunBrush>,
    image_count: usize,
    floats: &[InlineFloatSpec],
    max_width: Twip,
) {
    #[derive(Clone, Copy)]
    struct ActiveFloat {
        side: InlineFloatSide,
        width: f32,
        start_y: f64,
        end_y: f64,
    }

    fn insets(active: &[ActiveFloat], y: f64, height: f64) -> (f32, f32) {
        let bottom = y + height;
        let overlapping = active
            .iter()
            .filter(|float| float.end_y > y && (float.start_y <= y || float.start_y < bottom));
        let mut left = 0.0_f32;
        let mut right = 0.0_f32;
        for float in overlapping {
            match float.side {
                InlineFloatSide::Left => left = left.max(float.width),
                InlineFloatSide::Right => right = right.max(float.width),
            }
        }
        (left, right)
    }

    fn apply_geometry(
        breaker: &mut parley::BreakLines<'_, RunBrush>,
        (left, right): (f32, f32),
        full_width: f32,
    ) {
        let available = (full_width - left - right).max(1.0);
        breaker.state_mut().set_line_x(left);
        breaker.state_mut().set_line_max_advance(available);
    }

    let full_width = max_width.raw().max(1) as f32;
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(full_width);
    breaker.state_mut().set_line_max_advance(full_width);
    let mut active: Vec<ActiveFloat> = Vec::new();
    let mut placed = vec![false; floats.len()];
    let mut assumed_height = 0.0_f64;
    let mut retried = false;

    while let Some(event) = breaker.break_next() {
        match event {
            YieldData::InlineBoxBreak(data) => {
                let Some(index) = (data.inline_box_id as usize).checked_sub(image_count) else {
                    breaker
                        .state_mut()
                        .append_inline_box_to_line(data.advance, 0.0);
                    continue;
                };
                let Some(float) = floats.get(index) else {
                    breaker
                        .state_mut()
                        .append_inline_box_to_line(data.advance, 0.0);
                    continue;
                };
                let y = breaker.committed_y();
                if !placed[index] {
                    placed[index] = true;
                    active.push(ActiveFloat {
                        side: float.side,
                        width: float.width.raw().max(0) as f32,
                        start_y: y + f64::from(float.top.raw().max(0)),
                        end_y: y + f64::from(float.height.raw().max(0)),
                    });
                }
                breaker
                    .state_mut()
                    .append_inline_box_to_line(data.advance, 0.0);
                apply_geometry(&mut breaker, insets(&active, y, assumed_height), full_width);
            }
            YieldData::LineBreak(data) => {
                let measured = data.line_y_end - data.line_y_start;
                let needed = insets(&active, data.line_y_start, measured);
                if !retried
                    && needed != insets(&active, data.line_y_start, assumed_height)
                    && breaker.revert()
                {
                    retried = true;
                    assumed_height = measured;
                    apply_geometry(&mut breaker, needed, full_width);
                    continue;
                }
                retried = false;
                assumed_height = measured;
                active.retain(|float| float.end_y > data.line_y_end);
                apply_geometry(
                    &mut breaker,
                    insets(&active, data.line_y_end, assumed_height),
                    full_width,
                );
            }
            YieldData::MaxHeightExceeded(_) => {
                breaker.state_mut().set_line_max_height(f32::INFINITY);
            }
        }
    }
    breaker.finish();
}

impl core::fmt::Debug for ParleyShaper {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ParleyShaper")
            .field("default_family", &self.default_family)
            .finish_non_exhaustive()
    }
}

impl LineShaper for ParleyShaper {
    fn shape_paragraph(
        &self,
        runs: &[StyledRun<'_>],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        self.shape_with_objects(runs, &[], &[], &[], constraints, range)
    }

    fn shape_paragraph_with_inline_images(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        self.shape_with_objects(runs, images, &[], &[], constraints, range)
    }

    fn shape_paragraph_with_inline_objects(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        floats: &[InlineFloatSpec],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        self.shape_with_objects(runs, images, &[], floats, constraints, range)
    }

    fn shape_paragraph_with_rich_inline_objects(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        maths: &[InlineMathSpec],
        floats: &[InlineFloatSpec],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        self.shape_with_objects(runs, images, maths, floats, constraints, range)
    }
}

#[derive(Clone, Copy)]
struct InlineObjects<'a> {
    images: &'a [InlineImageSpec],
    maths: &'a [InlineMathSpec],
    floats: &'a [InlineFloatSpec],
}

impl ParleyShaper {
    fn shape_with_objects(
        &self,
        runs: &[StyledRun<'_>],
        images: &[InlineImageSpec],
        maths: &[InlineMathSpec],
        floats: &[InlineFloatSpec],
        constraints: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        let objects = InlineObjects {
            images,
            maths,
            floats,
        };
        let (layout, cjk_fallback) = self.shape_inner(runs, objects, constraints, range, false);
        if !cjk_fallback {
            return layout;
        }
        let mut normalized = self.shape_inner(runs, objects, constraints, range, true).0;
        if constraints.alignment == TextAlignment::Start
            && images.is_empty()
            && maths.is_empty()
            && floats.is_empty()
        {
            let final_scalar_is_cjk = runs
                .iter()
                .rev()
                .find_map(|run| run.text.chars().next_back())
                .is_some_and(is_cjk_scalar);
            compact_fallback_glyph_widow(
                &mut normalized,
                constraints.max_width,
                final_scalar_is_cjk,
            );
        }
        normalized
    }

    fn shape_inner(
        &self,
        runs: &[StyledRun<'_>],
        objects: InlineObjects<'_>,
        constraints: LineConstraints,
        range: ModelRange,
        normalize_cjk: bool,
    ) -> (LineLayout, bool) {
        if runs.is_empty()
            && objects.images.is_empty()
            && objects.maths.is_empty()
            && objects.floats.is_empty()
        {
            return (LineLayout { lines: Vec::new() }, false);
        }

        let mut fonts = self.fonts.borrow_mut();
        let mut layout_cx = self.layout_cx.borrow_mut();

        let mut text = String::new();
        let mut spans: Vec<(usize, usize, &StyledRun<'_>)> = Vec::with_capacity(runs.len());
        for run in runs {
            let start = text.len();
            text.push_str(&run.text);
            spans.push((start, text.len(), run));
        }

        let families: Vec<&str> = spans
            .iter()
            .map(|(_, _, run)| self.pick_family(&mut fonts, run))
            .collect();

        let base = range.start.offset;
        let node = range.start.node;
        let to_offset = |byte: usize| base.saturating_add(byte as u32);

        let mut builder = layout_cx.ranged_builder(&mut fonts, &text, 1.0, false);
        builder.push_default(FontFamily::from(self.default_family.as_str()));
        let percent = constraints
            .line_height_percent
            .map_or(1.0, |p| f32::from(p) / 100.0);
        let cjk_line_factor = CJK_SINGLE_LINE_FACTOR * percent;
        if normalize_cjk {
            builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                cjk_line_factor,
            )));
        } else if constraints.line_height_percent.is_some() {
            builder.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(
                percent,
            )));
        }
        let features: Vec<String> = spans
            .iter()
            .map(|(_, _, run)| {
                let mut settings = Vec::new();
                let kern = run.decoration.kerning_half_points.is_some_and(|threshold| {
                    threshold > 0 && i64::from(run.size.raw()) >= i64::from(threshold) * 10
                });
                settings.push(format!("'kern' {}", u8::from(kern)));
                if let Some(groups) = run.decoration.ligatures {
                    for (tag, mask) in [("liga", 1), ("clig", 2), ("hlig", 4), ("dlig", 8)] {
                        settings.push(format!("'{tag}' {}", u8::from(groups.bits() & mask != 0)));
                    }
                }
                settings.join(",")
            })
            .collect();
        for (i, (start, end, run)) in spans.iter().enumerate() {
            if !features[i].is_empty() {
                builder.push(
                    StyleProperty::FontFeatures(parley::style::FontFeatures::from(
                        features[i].as_str(),
                    )),
                    *start..*end,
                );
            }
            let scale = run.character_scale_percent.clamp(1, 600);
            let shaped_size = (run.size.raw() as f32 * f32::from(scale) / 100.0).max(1.0);
            builder.push(StyleProperty::FontSize(shaped_size), *start..*end);
            builder.push(
                StyleProperty::FontFamily(FontFamily::from(families[i])),
                *start..*end,
            );
            builder.push(
                StyleProperty::Brush(RunBrush {
                    color: run.color,
                    font: run.font.0,
                    size: run.size.raw(),
                    character_scale_percent: scale,
                    highlight: run.highlight.unwrap_or([0, 0, 0, 0]),
                    shading: run.shading.unwrap_or([0, 0, 0, 0]),
                    double_strike: run.decoration.double_strike,
                    underline_color: run.decoration.underline_color.unwrap_or([0, 0, 0, 0]),
                    underline_style: run.decoration.underline_style,
                    emphasis: run.decoration.emphasis,
                    border: run.decoration.border,
                    effects: run.decoration.effects,
                    kerning_half_points: run.decoration.kerning_half_points,
                    ligatures: run.decoration.ligatures,
                    baseline_shift: run.baseline_shift.raw(),
                }),
                *start..*end,
            );
            if scale != 100 {
                builder.push(
                    StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                        cjk_line_factor * 100.0 / f32::from(scale),
                    )),
                    *start..*end,
                );
            }
            if run.bold {
                builder.push(
                    StyleProperty::FontWeight(FontWeight::new(700.0)),
                    *start..*end,
                );
            }
            if run.italic {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), *start..*end);
            }
            if run.letter_spacing != Twip::ZERO {
                builder.push(
                    StyleProperty::LetterSpacing(run.letter_spacing.raw() as f32),
                    *start..*end,
                );
            }
            if run.decoration.underline {
                builder.push(StyleProperty::Underline(true), *start..*end);
            }
            if run.decoration.strikethrough {
                builder.push(StyleProperty::Strikethrough(true), *start..*end);
            }
        }
        for (id, image) in objects.images.iter().enumerate() {
            builder.push_inline_box(InlineBox {
                id: id as u64,
                kind: InlineBoxKind::InFlow,
                index: image.index as usize,
                width: image.size.width.raw() as f32,
                height: image.size.height.raw() as f32,
            });
        }
        for (id, math) in objects.maths.iter().enumerate() {
            builder.push_inline_box(InlineBox {
                id: (objects.images.len() + id) as u64,
                kind: InlineBoxKind::InFlow,
                index: math.index as usize,
                width: math.size.width.raw() as f32,
                height: math.size.height.raw() as f32,
            });
        }
        for (id, float) in objects.floats.iter().enumerate() {
            builder.push_inline_box(InlineBox {
                id: (objects.images.len() + objects.maths.len() + id) as u64,
                kind: InlineBoxKind::CustomOutOfFlow,
                index: float.index as usize,
                width: 0.0,
                height: 0.0,
            });
        }

        let mut layout = builder.build(&text);
        if constraints.first_line_indent != Twip::ZERO {
            layout.set_text_indent(
                constraints.first_line_indent.raw() as f32,
                IndentOptions::default(),
            );
        }
        if objects.floats.is_empty() {
            layout.break_all_lines(Some(constraints.max_width.raw() as f32));
        } else {
            break_lines_around_floats(
                &mut layout,
                objects.images.len() + objects.maths.len(),
                objects.floats,
                constraints.max_width,
            );
        }
        layout.align(
            alignment(constraints.alignment, constraints.rtl),
            AlignmentOptions::default(),
        );

        let line_count = layout.lines().count();
        let mut lines = Vec::with_capacity(line_count);
        let mut output_y = Twip::ZERO;
        let mut source_y = Twip::ZERO;
        let mut cjk_fallback = false;
        for (index, line) in layout.lines().enumerate() {
            let metrics = line.metrics();
            let mut out_runs = Vec::new();
            let mut out_images = Vec::new();
            let mut out_rules = Vec::new();
            let mut inline_box_height = Twip::ZERO;
            let mut run_offsets: Vec<u32> = Vec::new();
            let mut run_cjk: Vec<bool> = Vec::new();
            let mut run_whitespace: Vec<bool> = Vec::new();
            let mut run_range: Option<std::ops::Range<usize>> = None;
            let mut cursor = 0usize;
            let mut cjk_trim_before = 0i32;
            for item in line.items() {
                let glyph_run = match item {
                    PositionedLayoutItem::InlineBox(inline_box) => {
                        inline_box_height =
                            inline_box_height.max(Twip(inline_box.height.round() as i32));
                        if let Some(image) = objects.images.get(inline_box.id as usize) {
                            out_images.push(InlineImage {
                                media: image.media.clone(),
                                origin: Point::new(
                                    Twip(inline_box.x.round() as i32),
                                    Twip(inline_box.y.round() as i32),
                                ),
                                size: Size::new(
                                    Twip(inline_box.width.round() as i32),
                                    Twip(inline_box.height.round() as i32),
                                ),
                                crop: image.crop,
                                opacity: image.opacity,
                                transform: image.transform,
                            });
                        } else if let Some(math_index) =
                            (inline_box.id as usize).checked_sub(objects.images.len())
                            && let Some(math) = objects.maths.get(math_index)
                        {
                            let box_x = Twip(inline_box.x.round() as i32);
                            let box_y = Twip(inline_box.y.round() as i32);
                            let cluster = base.saturating_add(math.index);
                            for source in &math.runs {
                                let mut run = source.clone();
                                run.origin = Point::new(run.origin.x + box_x, run.origin.y + box_y);
                                run.node = None;
                                for glyph in &mut run.glyphs {
                                    glyph.cluster = cluster;
                                }
                                out_runs.push(run);
                            }
                            for source in &math.rules {
                                let mut rule = *source;
                                rule.origin =
                                    Point::new(rule.origin.x + box_x, rule.origin.y + box_y);
                                out_rules.push(rule);
                            }
                        }
                        continue;
                    }
                    PositionedLayoutItem::GlyphRun(glyph_run) => glyph_run,
                };
                let style = glyph_run.style();
                let run = glyph_run.run();
                let shaped_size = Twip(run.font_size().round() as i32);
                let size = Twip(style.brush.size);
                let resolved = run.font();
                let resolved_bundled = self.bundled_blobs.get(&resolved.data.id()).copied();
                let is_fallback = resolved_bundled.is_none();
                let font = if let Some(bundled) = resolved_bundled {
                    let brush = FontId(style.brush.font);
                    if same_bundled_family(bundled, brush) {
                        brush
                    } else {
                        bundled
                    }
                } else {
                    self.registry.intern(resolved.data.clone(), resolved.index)
                };
                if is_fallback
                    && let Some(slice) = text.get(run.text_range())
                    && slice.chars().any(is_cjk_scalar)
                {
                    cjk_fallback = true;
                }
                let emoji_base = crate::docs::layout::fonts::NOTO_EMOJI.contains(font);
                if emoji_base || run.clusters().any(|c| c.glyphs().any(|g| g.id == 0)) {
                    let run_range = run.text_range();
                    if let Some(run_text) = text.get(run_range.clone()) {
                        let mut flagged: Vec<usize> = Vec::new();
                        if !emoji_base {
                            for cluster in run.visual_clusters() {
                                if cluster.glyphs().any(|glyph| glyph.id == 0) {
                                    flagged.push(
                                        cluster.text_range().start.saturating_sub(run_range.start),
                                    );
                                }
                            }
                        }
                        let mut offset = 0usize;
                        for grapheme in
                            unicode_segmentation::UnicodeSegmentation::graphemes(run_text, true)
                        {
                            let end = offset + grapheme.len();
                            if emoji_base
                                || flagged.iter().any(|start| *start >= offset && *start < end)
                            {
                                for ch in grapheme.chars() {
                                    self.registry.note_missing(ch);
                                }
                            }
                            offset = end;
                        }
                    }
                }
                let is_rtl = glyph_run.run().is_rtl();
                let origin_x =
                    glyph_run.offset().round() as i32 - if is_rtl { 0 } else { cjk_trim_before };
                let origin = Point::new(
                    Twip(origin_x),
                    Twip(glyph_run.baseline().round() as i32 - style.brush.baseline_shift),
                );
                let this_range = glyph_run.run().text_range();
                if run_range.as_ref() != Some(&this_range) {
                    run_offsets.clear();
                    run_cjk.clear();
                    run_whitespace.clear();
                    for cluster in glyph_run.run().visual_clusters() {
                        let offset = to_offset(cluster.text_range().start);
                        let cluster_text = text.get(cluster.text_range());
                        let is_cjk = cluster_text
                            .and_then(|slice| slice.chars().next())
                            .is_some_and(is_full_width_cjk);
                        let is_whitespace = cluster_text.is_some_and(|slice| {
                            !slice.is_empty() && slice.chars().all(char::is_whitespace)
                        });
                        for _ in cluster.glyphs() {
                            run_offsets.push(offset);
                            run_cjk.push(is_cjk);
                            run_whitespace.push(is_whitespace);
                        }
                    }
                    run_range = Some(this_range);
                    cursor = 0;
                }
                let em = shaped_size.raw();
                let mut this_run_trim = 0i32;
                let mut glyphs: Vec<Glyph> = Vec::new();
                for glyph in glyph_run.glyphs() {
                    let cluster = run_offsets.get(cursor).copied().unwrap_or(base);
                    let is_whitespace = run_whitespace.get(cursor).copied().unwrap_or(false);
                    let native = glyph.advance.round() as i32;
                    let advance = if is_fallback && !is_rtl {
                        full_width_cjk_advance(
                            run_cjk.get(cursor).copied().unwrap_or(false),
                            native,
                            em,
                        )
                    } else {
                        native
                    };
                    this_run_trim += native - advance;
                    cursor += 1;
                    glyphs.push(Glyph {
                        id: glyph.id,
                        advance: Twip(advance),
                        cluster,
                        is_whitespace,
                    });
                }
                if !is_rtl {
                    cjk_trim_before += this_run_trim;
                }
                let bidi_level = u8::from(is_rtl);
                let highlight = (style.brush.highlight[3] != 0).then_some(style.brush.highlight);
                let shading = (style.brush.shading[3] != 0).then_some(style.brush.shading);
                let run_metrics = glyph_run.run().metrics();
                out_runs.push(GlyphRun {
                    is_marker: false,
                    is_leader: false,
                    node: Some(node),
                    font,
                    size,
                    ascent: Twip(run_metrics.ascent.round() as i32),
                    descent: Twip(run_metrics.descent.round() as i32),
                    character_scale_percent: style.brush.character_scale_percent,
                    color: style.brush.color,
                    origin,
                    bidi_level,
                    decoration: Decoration {
                        underline: style.underline.is_some(),
                        strikethrough: style.strikethrough.is_some(),
                        double_strike: style.brush.double_strike,
                        underline_color: (style.brush.underline_color[3] != 0)
                            .then_some(style.brush.underline_color),
                        underline_style: style.brush.underline_style,
                        emphasis: style.brush.emphasis,
                        border: style.brush.border,
                        effects: synthesized_effects(style.brush.effects, &run.synthesis()),
                        kerning_half_points: style.brush.kerning_half_points,
                        ligatures: style.brush.ligatures,
                    },
                    highlight,
                    shading,
                    glyphs,
                });
            }
            let line_break = if index + 1 == line_count {
                LineBreak::ParagraphEnd
            } else {
                LineBreak::Wrap
            };
            let text_range = line.text_range();
            let line_range = ModelRange::new(
                ModelPos::new(node, to_offset(text_range.start)),
                ModelPos::new(node, to_offset(text_range.end)),
            );
            let ascent = Twip(metrics.ascent.round() as i32);
            let descent = Twip(metrics.descent.round() as i32);
            let natural = Twip(metrics.line_height.round() as i32);
            let line_box =
                apply_line_rule(ascent, descent, natural, &constraints, inline_box_height);
            let (ascent, descent, height) = (line_box.ascent, line_box.descent, line_box.height);
            let source_baseline = Twip(metrics.baseline.round() as i32);
            let baseline_in_line = line_box.baseline;
            let target_baseline = output_y + baseline_in_line;
            let baseline_delta = target_baseline - source_baseline;
            let box_delta = output_y - source_y;
            for run in &mut out_runs {
                run.origin.y = run.origin.y + baseline_delta;
            }
            for image in &mut out_images {
                image.origin.y = image.origin.y + box_delta;
            }
            for rule in &mut out_rules {
                rule.origin.y = rule.origin.y + box_delta;
            }
            lines.push(Line {
                runs: out_runs,
                ascent,
                descent,
                height,
                clip: constraints.line_exact.is_some(),
                range: line_range,
                line_break,
                page_break_after: false,
                bars: Vec::new(),
                images: out_images,
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules: out_rules,
                tab_extents: Vec::new(),
                charts: Vec::new(),
            });
            output_y = output_y + height;
            source_y = source_y + natural;
        }
        (LineLayout { lines }, cjk_fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::model::NodeId;

    fn para_range() -> ModelRange {
        let node = NodeId::from_parts(1, 1).unwrap();
        ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0))
    }

    fn run(text: &str) -> StyledRun<'_> {
        StyledRun {
            text: text.into(),
            requested_family: None,
            requested_family_kind: None,
            font: FontId(0),
            size: Twip::from_points(11),
            character_scale_percent: 100,
            bold: false,
            italic: false,
            letter_spacing: Twip::ZERO,
            color: [0, 0, 0, 255],
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            baseline_shift: Twip::ZERO,
        }
    }

    fn constraints(width_points: i32) -> LineConstraints {
        LineConstraints {
            max_width: Twip::from_points(width_points),
            ..LineConstraints::default()
        }
    }

    #[test]
    fn a_glyph_missing_from_the_default_face_falls_back_to_a_bundled_sibling() {
        use crate::docs::layout::resolve::covers;
        let default_face = FontId(0);
        let target = ('\u{00C0}'..='\u{24FF}').find(|&ch| {
            !covers(default_face, ch)
                && crate::docs::layout::fonts::FAMILIES
                    .iter()
                    .any(|f| covers(f.face_id(false, false), ch))
        });
        let Some(ch) = target else {
            panic!("expected a code point covered by a sibling but not the default face");
        };

        let shaper = ParleyShaper::new();
        let text = ch.to_string();
        let line = shaper.shape_paragraph(&[run(&text)], constraints(400), para_range());

        let has_notdef = line
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .flat_map(|r| &r.glyphs)
            .any(|g| g.id == 0);
        assert!(
            !has_notdef,
            "{ch:?} should fall back to a covering bundled face, not .notdef"
        );
        assert!(
            !shaper.registry().missing_coverage().contains(&ch),
            "{ch:?} is covered by a bundled sibling and must not be reported as missing",
        );
    }

    fn fallback_widow_line(
        node: NodeId,
        start: u32,
        end: u32,
        advance: Twip,
        line_break: LineBreak,
    ) -> Line {
        Line {
            runs: vec![GlyphRun {
                is_marker: false,
                is_leader: false,
                node: None,
                font: FontId(0),
                size: Twip(220),
                ascent: Twip(0),
                descent: Twip(0),
                character_scale_percent: 100,
                color: [0, 0, 0, 255],
                origin: Point::new(Twip::ZERO, Twip(180)),
                bidi_level: 0,
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                glyphs: vec![Glyph {
                    id: 1,
                    advance,
                    cluster: start,
                    is_whitespace: false,
                }],
            }],
            ascent: Twip(180),
            descent: Twip(40),
            height: Twip(220),
            clip: false,
            range: ModelRange::new(ModelPos::new(node, start), ModelPos::new(node, end)),
            line_break,
            page_break_after: false,
            bars: Vec::new(),
            images: Vec::new(),
            fields: Vec::new(),
            notes: Vec::new(),
            text_boxes: Vec::new(),
            rules: Vec::new(),
            tab_extents: Vec::new(),
            charts: Vec::new(),
        }
    }

    fn fallback_widow_layout() -> LineLayout {
        let node = NodeId::from_parts(7, 1).unwrap();
        LineLayout {
            lines: vec![
                fallback_widow_line(node, 0, 3, Twip(3_000), LineBreak::Wrap),
                fallback_widow_line(node, 3, 6, Twip(200), LineBreak::ParagraphEnd),
            ],
        }
    }

    #[test]
    fn bounded_fallback_glyph_widow_is_compacted_inside_the_measure() {
        let max_width = Twip(3_122);
        let mut layout = fallback_widow_layout();

        compact_fallback_glyph_widow(&mut layout, max_width, true);

        assert_eq!(layout.lines.len(), 1);
        let line = &layout.lines[0];
        let right_edge = line
            .runs
            .iter()
            .map(|run| {
                run.origin.x
                    + run
                        .glyphs
                        .iter()
                        .fold(Twip::ZERO, |width, glyph| width + glyph.advance)
            })
            .max_by_key(|edge| edge.raw())
            .unwrap();
        assert!(right_edge <= max_width);
        assert_eq!(line.range.end.offset, 6);
        assert_eq!(line.line_break, LineBreak::ParagraphEnd);
        assert!(
            line.runs
                .iter()
                .all(|run| run.character_scale_percent < 100)
        );
    }

    #[test]
    fn fallback_glyph_widow_beyond_the_compensation_bound_still_wraps() {
        let mut layout = fallback_widow_layout();

        compact_fallback_glyph_widow(&mut layout, Twip(3_000), true);

        assert_eq!(layout.lines.len(), 2);
    }

    #[test]
    fn non_cjk_glyph_widow_is_not_compacted() {
        let mut layout = fallback_widow_layout();

        compact_fallback_glyph_widow(&mut layout, Twip(3_122), false);

        assert_eq!(layout.lines.len(), 2);
    }

    #[test]
    fn explicit_ligatures_and_kerning_change_shaping_without_rewriting_source() {
        use crate::docs::model::v1::Ligatures;
        let shaper = ParleyShaper::new();
        let shape = |text: &'static str, ligatures, kerning, scale| {
            let mut styled = run(text);
            styled.decoration.ligatures = ligatures;
            styled.decoration.kerning_half_points = kerning;
            styled.character_scale_percent = scale;
            shaper.shape_paragraph(&[styled], constraints(500), para_range())
        };
        let off = shape("office ffi", Some(Ligatures::None), None, 100);
        let on = shape("office ffi", Some(Ligatures::Standard), None, 100);
        let count = |layout: &LineLayout| {
            layout
                .lines
                .iter()
                .flat_map(|l| &l.runs)
                .map(|r| r.glyphs.len())
                .sum::<usize>()
        };
        assert!(
            count(&on) < count(&off),
            "standard ligatures must reach OpenType shaping"
        );
        let width = |layout: &LineLayout| {
            layout
                .lines
                .iter()
                .flat_map(|l| &l.runs)
                .flat_map(|r| &r.glyphs)
                .map(|g| g.advance.raw())
                .sum::<i32>()
        };
        let kern = shape("AVAV", None, Some(2), 100);
        let no_kern = shape("AVAV", None, Some(65534), 100);
        assert!(
            width(&kern) < width(&no_kern),
            "the threshold must enable font kerning"
        );
        let below = shape("AVAV", None, Some(65534), 200);
        let above = shape("AVAV", None, Some(2), 200);
        assert!(
            width(&above) < width(&below),
            "horizontal scale must not change threshold units"
        );
        assert_eq!(on.lines[0].range.end.offset, "office ffi".len() as u32);
    }

    #[test]
    fn a_run_without_w_kern_is_set_unkerned() {
        let shaper = ParleyShaper::new();
        let width = |kerning: Option<u32>| {
            let mut styled = run("AVAVToTo");
            styled.decoration.kerning_half_points = kerning;
            shaper
                .shape_paragraph(&[styled], constraints(500), para_range())
                .lines
                .iter()
                .flat_map(|l| &l.runs)
                .flat_map(|r| &r.glyphs)
                .map(|g| g.advance.raw())
                .sum::<i32>()
        };
        let absent = width(None);
        let unreachable = width(Some(65534));
        let switched_off = width(Some(0));
        let kerned = width(Some(2));
        assert_eq!(
            absent, unreachable,
            "no w:kern means no kerning (unkerned sum of advances)"
        );
        assert_eq!(
            switched_off, absent,
            "w:kern w:val=0 switches kerning off (a style overriding docDefaults); \
             it is not a 0pt threshold that kerns every size"
        );
        assert!(kerned < absent, "w:kern=2 at 11pt kerns the AV/To pairs");
    }

    #[test]
    fn shapes_a_single_line_of_text() {
        let shaper = ParleyShaper::new();
        let layout = shaper.shape_paragraph(&[run("Hello world")], constraints(500), para_range());
        assert_eq!(layout.lines.len(), 1, "short text fits on one line");
        let line = &layout.lines[0];
        assert!(!line.runs.is_empty(), "the line has at least one glyph run");
        let glyph_count: usize = line.runs.iter().map(|r| r.glyphs.len()).sum();
        assert!(
            glyph_count >= 11,
            "one glyph per visible character at least"
        );
        assert!(
            line.ascent.raw() > 0 && line.height.raw() > 0,
            "positive metrics"
        );
    }

    #[test]
    fn alignment_shifts_the_line_position() {
        let shaper = ParleyShaper::new();
        let left = LineConstraints {
            max_width: Twip::from_points(400),
            alignment: TextAlignment::Start,
            ..LineConstraints::default()
        };
        let centered = LineConstraints {
            alignment: TextAlignment::Center,
            ..left
        };
        let x = |c| {
            shaper
                .shape_paragraph(&[run("short")], c, para_range())
                .lines[0]
                .runs[0]
                .origin
                .x
                .raw()
        };
        assert!(
            x(centered) > x(left),
            "center alignment offsets the line inward"
        );
    }

    #[test]
    fn alignment_maps_start_and_end_by_base_direction() {
        assert_eq!(alignment(TextAlignment::Start, false), Alignment::Start);
        assert_eq!(alignment(TextAlignment::End, false), Alignment::End);
        assert_eq!(alignment(TextAlignment::Start, true), Alignment::Right);
        assert_eq!(alignment(TextAlignment::End, true), Alignment::Left);
        assert_eq!(alignment(TextAlignment::Center, true), Alignment::Center);
        assert_eq!(alignment(TextAlignment::Justify, true), Alignment::Justify);
    }

    #[test]
    fn rtl_paragraph_aligns_start_content_to_the_right_edge() {
        let shaper = ParleyShaper::new();
        let ltr = LineConstraints {
            max_width: Twip::from_points(400),
            alignment: TextAlignment::Start,
            rtl: false,
            ..LineConstraints::default()
        };
        let rtl = LineConstraints { rtl: true, ..ltr };
        let x = |c| {
            shaper
                .shape_paragraph(&[run("short")], c, para_range())
                .lines[0]
                .runs[0]
                .origin
                .x
                .raw()
        };
        assert_eq!(x(ltr), 0, "LTR start-aligned content sits at the left edge");
        assert!(
            x(rtl) > 0,
            "RTL start-aligned content is pushed toward the right edge"
        );
    }

    #[test]
    fn bold_and_letter_spacing_are_applied() {
        let shaper = ParleyShaper::new();
        let plain = run("iiiii");
        let spaced = StyledRun {
            letter_spacing: Twip::from_points(4),
            ..run("iiiii")
        };
        let width = |r: StyledRun<'_>| {
            let line = &shaper
                .shape_paragraph(&[r], constraints(500), para_range())
                .lines[0];
            line.runs
                .iter()
                .flat_map(|g| &g.glyphs)
                .map(|g| g.advance.raw())
                .sum::<i32>()
        };
        assert!(
            width(spaced) > width(plain),
            "letter spacing widens the run's advances"
        );
    }

    #[test]
    fn wraps_when_the_line_is_narrow() {
        let shaper = ParleyShaper::new();
        let layout = shaper.shape_paragraph(&[run("Hello world")], constraints(30), para_range());
        assert!(
            layout.lines.len() >= 2,
            "narrow width wraps to multiple lines"
        );
        assert_eq!(
            layout.lines.last().unwrap().line_break,
            LineBreak::ParagraphEnd
        );
    }

    #[test]
    fn a_right_float_narrows_only_the_lines_that_intersect_it() {
        let shaper = ParleyShaper::new();
        let text = "aaaa aaaa aaaa aaaa aaaa ".repeat(24);
        let styled = run(&text);
        let max_width = Twip(3000);
        let exclusion = Twip(1200);
        let float_height = Twip(700);
        let layout = shaper.shape_paragraph_with_inline_objects(
            &[styled],
            &[],
            &[InlineFloatSpec {
                index: 0,
                side: InlineFloatSide::Right,
                width: exclusion,
                top: Twip::ZERO,
                height: float_height,
            }],
            LineConstraints {
                max_width,
                ..LineConstraints::default()
            },
            para_range(),
        );

        let line_end = |line: &Line| {
            line.runs
                .iter()
                .map(|run| {
                    run.origin.x.raw()
                        + run
                            .glyphs
                            .iter()
                            .map(|glyph| glyph.advance.raw())
                            .sum::<i32>()
                })
                .max()
                .unwrap_or(0)
        };
        let reduced_width = max_width.raw() - exclusion.raw();
        let mut y = 0;
        let mut saw_cleared_line = false;
        for line in &layout.lines {
            let end = line_end(line);
            if y < float_height.raw() {
                assert!(
                    end <= reduced_width + 2,
                    "an intersecting line ended at {end}, past {reduced_width}"
                );
            } else if end > reduced_width {
                saw_cleared_line = true;
            }
            y += line.height.raw();
        }
        assert!(
            saw_cleared_line,
            "a line below the float should recover the full paragraph width"
        );
    }

    #[test]
    fn simultaneous_edge_floats_union_the_available_line_interval() {
        let shaper = ParleyShaper::new();
        let text = "aaaa aaaa aaaa aaaa aaaa ".repeat(30);
        let max_width = Twip(3_600);
        let left = Twip(900);
        let right = Twip(1_100);
        let float_height = Twip(700);
        let layout = shaper.shape_paragraph_with_inline_objects(
            &[run(&text)],
            &[],
            &[
                InlineFloatSpec {
                    index: 0,
                    side: InlineFloatSide::Left,
                    width: left,
                    top: Twip::ZERO,
                    height: float_height,
                },
                InlineFloatSpec {
                    index: 0,
                    side: InlineFloatSide::Right,
                    width: right,
                    top: Twip::ZERO,
                    height: float_height,
                },
            ],
            LineConstraints {
                max_width,
                ..LineConstraints::default()
            },
            para_range(),
        );

        let mut y = 0;
        let mut saw_cleared_line = false;
        for line in &layout.lines {
            let start = line.runs.first().map_or(0, |run| run.origin.x.raw());
            let end = line
                .runs
                .iter()
                .map(|run| {
                    run.origin.x.raw()
                        + run
                            .glyphs
                            .iter()
                            .map(|glyph| glyph.advance.raw())
                            .sum::<i32>()
                })
                .max()
                .unwrap_or(0);
            if y < float_height.raw() {
                assert!(start >= left.raw());
                assert!(end <= max_width.raw() - right.raw() + 2);
            } else if start == 0 && end > max_width.raw() - right.raw() {
                saw_cleared_line = true;
            }
            y += line.height.raw();
        }
        assert!(
            saw_cleared_line,
            "a line below both floats should recover the full measure"
        );
    }

    #[test]
    fn dense_auto_spacing_preserves_the_authored_sub_single_pitch() {
        let shaper = ParleyShaper::new();
        let scaled = StyledRun {
            character_scale_percent: 95,
            ..run("scaled words scaled words scaled words scaled words")
        };
        let authored_size = scaled.size;
        let layout = shaper.shape_paragraph(
            &[scaled],
            LineConstraints {
                max_width: Twip(1200),
                line_height_percent: Some(70),
                ..LineConstraints::default()
            },
            para_range(),
        );
        assert!(layout.lines.len() > 1);
        let expected = (authored_size.raw() as f32 * CJK_SINGLE_LINE_FACTOR * 0.70).round() as i32;
        assert!(
            layout
                .lines
                .iter()
                .all(|line| line.height.raw() == expected),
            "the authored 70% auto multiple remains below one em"
        );
    }

    #[test]
    fn exact_lines_reanchor_each_baseline_inside_its_authored_box() {
        let shaper = ParleyShaper::new();
        let large = StyledRun {
            size: Twip::from_points(24),
            ..run("large words large words large words")
        };
        let exact = Twip(180);
        let layout = shaper.shape_paragraph(
            &[large],
            LineConstraints {
                max_width: Twip(1600),
                line_exact: Some(exact),
                ..LineConstraints::default()
            },
            para_range(),
        );
        assert!(layout.lines.len() > 1);
        for (index, line) in layout.lines.iter().enumerate() {
            let top = exact.raw() * index as i32;
            let bottom = top + exact.raw();
            assert_eq!(line.height, exact);
            assert!(line.clip);
            assert!(line.runs.iter().all(|run| {
                let baseline = run.origin.y.raw();
                (top..=bottom).contains(&baseline)
            }));
        }
    }

    #[test]
    fn leading_sits_below_the_baseline_and_only_at_least_raises_it() {
        let ascent = Twip(214);
        let descent = Twip(52);
        let natural = Twip(276);

        let plain = apply_line_rule(
            ascent,
            descent,
            natural,
            &LineConstraints::default(),
            Twip::ZERO,
        );
        assert_eq!(plain.baseline, ascent, "the font's line gap sits below");
        assert_eq!(plain.height, natural);

        for scaled in [Twip(414), Twip(552)] {
            let multiple = apply_line_rule(
                ascent,
                descent,
                scaled,
                &LineConstraints {
                    line_height_percent: Some(150),
                    ..LineConstraints::default()
                },
                Twip::ZERO,
            );
            assert_eq!(
                multiple.baseline, ascent,
                "an auto multiple adds leading below, so the first line does not \
                 move down: at {scaled:?} it used to move by half the extra"
            );
            assert_eq!(multiple.height, scaled);
        }

        let at_least = apply_line_rule(
            ascent,
            descent,
            natural,
            &LineConstraints {
                line_at_least: Some(Twip(480)),
                ..LineConstraints::default()
            },
            Twip::ZERO,
        );
        assert_eq!(at_least.baseline, Twip(214 + 204));
        assert_eq!(at_least.height, Twip(480));
        assert_eq!(
            at_least.descent,
            Twip(52 + 204),
            "the box still advances by the full height"
        );

        let slack = apply_line_rule(
            ascent,
            descent,
            natural,
            &LineConstraints {
                line_at_least: Some(Twip(100)),
                ..LineConstraints::default()
            },
            Twip::ZERO,
        );
        assert_eq!((slack.baseline, slack.height), (ascent, natural));
    }

    #[test]
    fn document_grid_rounds_required_height_and_exact_still_wins() {
        let natural = Twip(250);
        let ascent = Twip(180);
        let descent = Twip(70);

        let one_unit = LineConstraints {
            line_grid_pitch: Some(Twip(360)),
            ..LineConstraints::default()
        };
        assert_eq!(
            apply_line_rule(ascent, descent, natural, &one_unit, Twip::ZERO),
            LineBox {
                ascent: Twip(180),
                descent: Twip(180),
                height: Twip(360),
                baseline: Twip(180),
            }
        );

        let two_units = LineConstraints {
            line_at_least: Some(Twip(370)),
            line_grid_pitch: Some(Twip(360)),
            ..LineConstraints::default()
        };
        assert_eq!(
            apply_line_rule(ascent, descent, natural, &two_units, Twip::ZERO),
            LineBox {
                ascent: Twip(180),
                descent: Twip(540),
                height: Twip(720),
                baseline: Twip(300),
            }
        );

        let exact = LineConstraints {
            line_exact: Some(Twip(200)),
            line_grid_pitch: Some(Twip(360)),
            ..LineConstraints::default()
        };
        assert_eq!(
            apply_line_rule(ascent, descent, natural, &exact, Twip::ZERO),
            LineBox {
                ascent: Twip(180),
                descent: Twip(20),
                height: Twip(200),
                baseline: Twip(180),
            }
        );
    }

    #[test]
    fn preserves_run_color_and_decoration() {
        let shaper = ParleyShaper::new();
        let styled = StyledRun {
            text: "x".into(),
            requested_family: None,
            requested_family_kind: None,
            font: FontId(0),
            size: Twip::from_points(11),
            character_scale_percent: 100,
            bold: false,
            italic: false,
            letter_spacing: Twip::ZERO,
            color: [255, 0, 0, 255],
            decoration: Decoration {
                underline: true,
                strikethrough: false,
                double_strike: false,
                underline_color: None,
                underline_style: crate::docs::model::v1::UnderlineStyle::Single,
                ..Decoration::default()
            },
            highlight: None,
            shading: None,
            baseline_shift: Twip::ZERO,
        };
        let layout = shaper.shape_paragraph(&[styled], constraints(500), para_range());
        let run = &layout.lines[0].runs[0];
        assert_eq!(
            run.color,
            [255, 0, 0, 255],
            "run color round-trips through parley"
        );
        assert!(run.decoration.underline, "underline round-trips");
    }

    #[test]
    fn glyphs_carry_unicode_whitespace_cluster_classification() {
        let shaper = ParleyShaper::new();
        let layout = shaper.shape_paragraph(&[run("A \u{00a0}B")], constraints(500), para_range());
        let glyphs: Vec<_> = layout.lines[0]
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .collect();

        for offset in [1, 2] {
            let cluster: Vec<_> = glyphs
                .iter()
                .filter(|glyph| glyph.cluster == offset)
                .collect();
            assert!(!cluster.is_empty(), "cluster {offset} is shaped");
            assert!(
                cluster.iter().all(|glyph| glyph.is_whitespace),
                "cluster {offset} is classified as Unicode whitespace"
            );
        }
        assert!(
            glyphs
                .iter()
                .filter(|glyph| glyph.cluster == 0 || glyph.cluster == 4)
                .all(|glyph| !glyph.is_whitespace),
            "word glyphs are not classified as whitespace"
        );
    }

    #[test]
    fn character_scale_changes_horizontal_advance_without_scaling_line_height() {
        let shaper = ParleyShaper::new();
        let shape = |scale| {
            let mut styled = run("MMMMMMMM");
            styled.character_scale_percent = scale;
            shaper.shape_paragraph(&[styled], constraints(500), para_range())
        };
        let width = |layout: &LineLayout| {
            layout.lines[0]
                .runs
                .iter()
                .map(|run| {
                    run.origin.x
                        + run
                            .glyphs
                            .iter()
                            .fold(Twip::ZERO, |advance, glyph| advance + glyph.advance)
                })
                .max()
                .unwrap_or(Twip::ZERO)
                .raw()
        };

        let narrow = shape(50);
        let normal = shape(100);
        let wide = shape(180);
        assert!(width(&narrow) < width(&normal));
        assert!(width(&wide) > width(&normal));
        assert_eq!(narrow.lines[0].runs[0].character_scale_percent, 50);
        assert_eq!(wide.lines[0].runs[0].character_scale_percent, 180);
        assert!(
            (narrow.lines[0].height.raw() - wide.lines[0].height.raw()).abs() <= 2,
            "horizontal character scaling must not change vertical line pitch"
        );
    }

    fn run_with_font(text: &str, font: FontId) -> StyledRun<'_> {
        StyledRun { font, ..run(text) }
    }

    #[test]
    fn two_runs_of_different_fonts_yield_increasing_node_relative_clusters() {
        let shaper = ParleyShaper::new();
        let roboto = run_with_font(
            "Hello ",
            crate::docs::layout::fonts::ROBOTO.face_id(false, false),
        );
        let caladea = run_with_font(
            "World",
            crate::docs::layout::fonts::CALADEA.face_id(false, false),
        );
        let layout = shaper.shape_paragraph(&[roboto, caladea], constraints(500), para_range());
        assert_eq!(layout.lines.len(), 1, "the text fits on one line");
        let clusters: Vec<u32> = layout.lines[0]
            .runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .map(|g| g.cluster)
            .collect();
        assert!(clusters.len() >= 11, "one cluster per ASCII char");
        assert!(
            clusters.iter().any(|&c| c != 0),
            "clusters are real byte offsets, not the placeholder 0"
        );
        assert!(
            clusters.windows(2).all(|w| w[0] <= w[1]),
            "clusters increase across the line: {clusters:?}"
        );
        assert_eq!(
            *clusters.first().unwrap(),
            0,
            "the first glyph anchors at byte 0"
        );
        assert!(
            clusters.iter().any(|&c| c >= 6),
            "the second run's glyphs carry offsets into its node text: {clusters:?}"
        );
        let fonts: std::collections::BTreeSet<u32> =
            layout.lines[0].runs.iter().map(|r| r.font.0).collect();
        assert_eq!(fonts.len(), 2, "the line carries two distinct faces");
    }

    #[test]
    fn first_line_indent_pushes_the_first_line_right() {
        let shaper = ParleyShaper::new();
        let c = LineConstraints {
            max_width: Twip::from_points(60),
            first_line_indent: Twip::from_points(24),
            ..LineConstraints::default()
        };
        let layout = shaper.shape_paragraph(&[run("Hello world this wraps")], c, para_range());
        assert!(layout.lines.len() >= 2, "the text wraps to multiple lines");
        let first_x = layout.lines[0].runs[0].origin.x.raw();
        let second_x = layout.lines[1].runs[0].origin.x.raw();
        assert!(
            first_x > second_x,
            "first-line indent starts the first line ({first_x}) right of the rest ({second_x})"
        );
    }

    #[test]
    fn hanging_indent_protrudes_the_first_line_left() {
        let shaper = ParleyShaper::new();
        let c = LineConstraints {
            max_width: Twip::from_points(60),
            first_line_indent: Twip::from_points(-24),
            ..LineConstraints::default()
        };
        let layout = shaper.shape_paragraph(&[run("Hello world this wraps")], c, para_range());
        assert!(layout.lines.len() >= 2, "the text wraps to multiple lines");
        let first_x = layout.lines[0].runs[0].origin.x.raw();
        let second_x = layout.lines[1].runs[0].origin.x.raw();
        assert!(
            first_x < second_x,
            "a hanging indent starts the first line ({first_x}) left of the rest ({second_x})"
        );
    }

    #[test]
    fn bidi_levels_reflect_run_direction() {
        let shaper = ParleyShaper::new();
        let ltr = shaper.shape_paragraph(&[run("abc")], constraints(500), para_range());
        assert!(
            ltr.lines[0].runs.iter().all(|r| r.bidi_level % 2 == 0),
            "LTR runs have an even bidi level"
        );
        let rtl = shaper.shape_paragraph(&[run("שלום")], constraints(500), para_range());
        assert!(
            rtl.lines
                .iter()
                .flat_map(|l| &l.runs)
                .any(|r| r.bidi_level % 2 == 1),
            "an RTL run has an odd bidi level"
        );
        let mixed = shaper.shape_paragraph(&[run("abc שלום def")], constraints(500), para_range());
        let levels: Vec<u8> = mixed
            .lines
            .iter()
            .flat_map(|l| &l.runs)
            .map(|r| r.bidi_level)
            .collect();
        assert!(
            levels.iter().any(|&b| b % 2 == 0) && levels.iter().any(|&b| b % 2 == 1),
            "a mixed line carries both LTR and RTL runs: {levels:?}"
        );
    }

    #[test]
    fn line_ranges_are_contiguous_subranges_of_the_paragraph() {
        let shaper = ParleyShaper::new();
        let text = "Hello world this is a longer paragraph that wraps onto lines";
        let total = text.len() as u32;
        let layout = shaper.shape_paragraph(&[run(text)], constraints(60), para_range());
        assert!(
            layout.lines.len() >= 2,
            "the text wraps to multiple lines (got {})",
            layout.lines.len()
        );
        let node = para_range().start.node;
        let mut prev_end = 0u32;
        for (index, line) in layout.lines.iter().enumerate() {
            assert_eq!(line.range.start.node, node, "the line anchors to the node");
            assert_eq!(line.range.end.node, node);
            assert!(
                line.range.start.offset <= line.range.end.offset,
                "the range is well-formed"
            );
            assert!(
                line.range.end.offset <= total,
                "the range stays within the paragraph text"
            );
            if index == 0 {
                assert_eq!(
                    line.range.start.offset, 0,
                    "the first line starts at byte 0"
                );
            } else {
                assert_eq!(
                    line.range.start.offset, prev_end,
                    "consecutive lines are contiguous — no gap, no overlap"
                );
            }
            prev_end = line.range.end.offset;
        }
        assert_eq!(prev_end, total, "the last line ends at the paragraph's end");
    }

    #[test]
    #[cfg(not(feature = "system-fonts"))]
    fn cjk_line_box_is_unchanged_on_the_bundled_path() {
        let shaper = ParleyShaper::new();
        let size = Twip::from_points(10);
        let cjk = shaper.shape_paragraph(
            &[StyledRun {
                size,
                ..run("中文字")
            }],
            constraints(500),
            para_range(),
        );
        let latin = shaper.shape_paragraph(
            &[StyledRun {
                size,
                ..run("Hello")
            }],
            constraints(500),
            para_range(),
        );
        assert_eq!(
            cjk.lines[0].height, latin.lines[0].height,
            "bundled .notdef CJK keeps the natural bundled line box (not normalized)"
        );
        assert_ne!(
            cjk.lines[0].height.raw(),
            normalized_single_line(size),
            "the bundled path is not driven to the run-font single line"
        );
    }

    #[test]
    fn full_width_cjk_scalars_exclude_half_width_forms() {
        assert!(is_full_width_cjk('中'), "a Han ideograph is full-width");
        assert!(is_full_width_cjk('あ'), "hiragana is full-width");
        assert!(is_full_width_cjk('２'), "a full-width digit is full-width");
        assert!(!is_full_width_cjk('2'), "an ASCII digit is not CJK");
        assert!(!is_full_width_cjk('A'), "Latin is not CJK");
        assert!(
            !is_full_width_cjk('\u{FF71}'),
            "half-width katakana advances at half an em, so it is not full-width"
        );
    }

    #[test]
    fn full_width_cjk_advance_clamps_over_em_and_leaves_others() {
        let em = 200;
        assert_eq!(
            full_width_cjk_advance(true, 214, em),
            em,
            "over-em CJK -> em"
        );
        assert_eq!(
            full_width_cjk_advance(true, em, em),
            em,
            "at-em CJK unchanged"
        );
        assert_eq!(
            full_width_cjk_advance(true, 180, em),
            180,
            "under-em CJK kept"
        );
        assert_eq!(
            full_width_cjk_advance(false, 260, em),
            260,
            "a non-CJK glyph keeps its native (proportional) advance"
        );
    }

    #[test]
    fn a_regular_only_family_asked_for_bold_or_italic_is_synthesized() {
        let shaper = ParleyShaper::new();
        let ids = shaper.register_embedded_face(
            crate::docs::layout::fonts::CALADEA_REGULAR.to_vec(),
            "Regular Only Serif",
            false,
            false,
        );
        assert!(!ids.is_empty());
        let shaped = |bold: bool, italic: bool, family: Option<&'static str>| {
            let layout = shaper.shape_paragraph(
                &[StyledRun {
                    bold,
                    italic,
                    requested_family: family.map(Into::into),
                    ..run("Heading")
                }],
                constraints(500),
                para_range(),
            );
            layout.lines[0].runs[0].decoration.effects
        };
        let family = Some("Regular Only Serif");
        let regular = shaped(false, false, family);
        assert!(!regular.synthetic_bold && !regular.synthetic_oblique);
        let bold = shaped(true, false, family);
        assert!(
            bold.synthetic_bold && !bold.synthetic_oblique,
            "bold from a regular-only face is emboldened: {bold:?}"
        );
        let italic = shaped(false, true, family);
        assert!(
            italic.synthetic_oblique && !italic.synthetic_bold,
            "italic from an upright-only face is sheared: {italic:?}"
        );
        let both = shaped(true, true, family);
        assert!(both.synthetic_bold && both.synthetic_oblique, "{both:?}");
        let real = shaped(true, true, None);
        assert!(
            !real.synthetic_bold && !real.synthetic_oblique,
            "a family with real bold/italic faces is not synthesized: {real:?}"
        );
    }
}
