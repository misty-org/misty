use std::borrow::Cow;

use crate::slides::model::fill::Fill;
use crate::slides::model::presentation::TextFont;
use crate::slides::model::shape::{NodeKind, ShapeNode};
use crate::slides::model::text::{
    BodyProperties, CharacterProperties, ParagraphProperties, TextListStyle,
};
use crate::slides::model::theme::{FontCollectionIndex, FontRef, ObjectDefaults};

use crate::slides::style::{Chain, TextStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextLevel {
    Run,
    Paragraph,
    ShapeBody,
    ShapeListStyle,
    ShapeStyle,
    LayoutPlaceholder,
    ThemeTextDefault,
    ThemeLineDefault,
    ThemeShapeDefault,
    MasterPlaceholder,
    MasterTextStyles,
    PresentationDefault,
    SchemaDefault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextResolved<T> {
    pub value: T,
    pub from: TextLevel,
}

impl<T> TextResolved<T> {
    fn new(value: T, from: TextLevel) -> Self {
        Self { value, from }
    }

    fn map<U>(self, f: impl FnOnce(T) -> U) -> TextResolved<U> {
        TextResolved {
            value: f(self.value),
            from: self.from,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontScript {
    Latin,
    EastAsian,
    ComplexScript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunFont<'a> {
    Stated(&'a TextFont),
    Theme(FontCollectionIndex),
}

#[derive(Debug, Clone, Default)]
pub struct TextChain<'a> {
    bodies: Vec<(TextLevel, &'a BodyProperties)>,
    styles: Vec<(TextLevel, &'a TextListStyle)>,
    font_ref: Option<&'a FontRef>,
}

pub fn paragraph_level(own: Option<&ParagraphProperties>) -> u8 {
    own.and_then(|p| p.level).unwrap_or(0)
}

impl<'a> Chain<'a> {
    pub fn text_chain(
        &self,
        shape: &'a ShapeNode,
        default: Option<&'a TextListStyle>,
        theme: Option<&'a ObjectDefaults>,
    ) -> TextChain<'a> {
        let mut chain = TextChain::default();
        if shape.kind == NodeKind::Shape {
            chain.font_ref = shape.style.as_ref().and_then(|s| s.font.as_ref());
        }
        if let Some(style) = shape.text_body.as_ref().and_then(|b| b.list_style.as_ref()) {
            chain.styles.push((TextLevel::ShapeListStyle, style));
        }
        let inherited = self.inherited(shape);
        let placeholder = |chain: &mut TextChain<'a>, level, node: Option<&'a ShapeNode>| {
            let Some(body) = node.and_then(|n| n.text_body.as_deref()) else {
                return;
            };
            if let Some(props) = &body.properties {
                chain.bodies.push((level, props));
            }
            if let Some(style) = &body.list_style {
                chain.styles.push((level, style));
            }
        };
        placeholder(&mut chain, TextLevel::LayoutPlaceholder, inherited.layout);
        for (level, definition) in [
            (
                TextLevel::ThemeTextDefault,
                theme.and_then(|t| t.text.as_ref()),
            ),
            (
                TextLevel::ThemeLineDefault,
                theme.and_then(|t| t.line.as_ref()),
            ),
            (
                TextLevel::ThemeShapeDefault,
                theme.and_then(|t| t.shape.as_ref()),
            ),
        ] {
            let Some(definition) = definition else {
                continue;
            };
            if let Some(props) = &definition.body_properties {
                chain.bodies.push((level, props));
            }
            if let Some(style) = &definition.list_style {
                chain.styles.push((level, style));
            }
        }
        placeholder(&mut chain, TextLevel::MasterPlaceholder, inherited.master);
        if let Some(style) = self.master_list_style(self.text_style(shape).value) {
            chain.styles.push((TextLevel::MasterTextStyles, style));
        }
        if let Some(style) = default {
            chain.styles.push((TextLevel::PresentationDefault, style));
        }
        chain
    }

    pub fn master_list_style(&self, style: TextStyle) -> Option<&'a TextListStyle> {
        let master = self.master?;
        match style {
            TextStyle::Title => master.text_styles.as_ref()?.title.as_ref(),
            TextStyle::Body => master.text_styles.as_ref()?.body.as_ref(),
            TextStyle::Other => master.text_styles.as_ref()?.other.as_ref(),
            TextStyle::Notes => master.notes_style.as_ref(),
            TextStyle::PresentationDefault => None,
        }
    }
}

impl<'a> TextChain<'a> {
    pub fn paragraph<T>(
        &self,
        own: Option<&'a ParagraphProperties>,
        get: impl Fn(&'a ParagraphProperties) -> Option<T>,
    ) -> Option<TextResolved<T>> {
        if let Some(value) = own.and_then(&get) {
            return Some(TextResolved::new(value, TextLevel::Paragraph));
        }
        let level = paragraph_level(own);
        self.styles.iter().find_map(|(from, style)| {
            let value = get(style.level(level)?)?;
            Some(TextResolved::new(value, *from))
        })
    }

    pub fn run<T>(
        &self,
        run: Option<&'a CharacterProperties>,
        paragraph: Option<&ParagraphProperties>,
        get: impl Fn(&'a CharacterProperties) -> Option<T>,
    ) -> Option<TextResolved<T>> {
        if let Some(value) = run.and_then(&get) {
            return Some(TextResolved::new(value, TextLevel::Run));
        }
        let level = paragraph_level(paragraph);
        self.styles.iter().find_map(|(from, style)| {
            let value = get(style.level(level)?.default_run.as_deref()?)?;
            Some(TextResolved::new(value, *from))
        })
    }

    pub fn body<T>(
        &self,
        own: Option<&'a BodyProperties>,
        get: impl Fn(&'a BodyProperties) -> Option<T>,
    ) -> Option<TextResolved<T>> {
        if let Some(value) = own.and_then(&get) {
            return Some(TextResolved::new(value, TextLevel::ShapeBody));
        }
        self.bodies.iter().find_map(|(from, props)| {
            let value = get(props)?;
            Some(TextResolved::new(value, *from))
        })
    }

    fn run_or_style<T>(
        &self,
        run: Option<&'a CharacterProperties>,
        paragraph: Option<&ParagraphProperties>,
        get: impl Fn(&'a CharacterProperties) -> Option<T>,
        style: impl Fn(&'a FontRef) -> Option<T>,
    ) -> Option<TextResolved<T>> {
        if let Some(value) = run.and_then(&get) {
            return Some(TextResolved::new(value, TextLevel::Run));
        }
        let level = paragraph_level(paragraph);
        let at = |from: TextLevel, list: &'a TextListStyle| {
            let value = get(list.level(level)?.default_run.as_deref()?)?;
            Some(TextResolved::new(value, from))
        };
        let (own, others) = match self.styles.split_first() {
            Some((first, rest)) if first.0 == TextLevel::ShapeListStyle => (Some(first), rest),
            _ => (None, self.styles.as_slice()),
        };
        own.and_then(|(from, list)| at(*from, list))
            .or_else(|| {
                let value = style(self.font_ref?)?;
                Some(TextResolved::new(value, TextLevel::ShapeStyle))
            })
            .or_else(|| others.iter().find_map(|(from, list)| at(*from, list)))
    }

    pub fn run_fill(
        &self,
        run: Option<&'a CharacterProperties>,
        paragraph: Option<&ParagraphProperties>,
    ) -> Option<TextResolved<Cow<'a, Fill>>> {
        self.run_or_style(
            run,
            paragraph,
            |c| c.fill.as_ref().map(Cow::Borrowed),
            |font| font.color.clone().map(|c| Cow::Owned(Fill::Solid(Some(c)))),
        )
        .map(|fill| {
            fill.map(|f| {
                if *f == Fill::Group {
                    Cow::Owned(Fill::None)
                } else {
                    f
                }
            })
        })
    }

    pub fn run_font(
        &self,
        run: Option<&'a CharacterProperties>,
        paragraph: Option<&ParagraphProperties>,
        script: FontScript,
    ) -> Option<TextResolved<RunFont<'a>>> {
        self.run_or_style(
            run,
            paragraph,
            |c| {
                let font = match script {
                    FontScript::Latin => &c.latin,
                    FontScript::EastAsian => &c.east_asian,
                    FontScript::ComplexScript => &c.complex_script,
                };
                font.as_deref().map(RunFont::Stated)
            },
            |font| match font.idx {
                Some(FontCollectionIndex::None) | None => None,
                Some(idx) => Some(RunFont::Theme(idx)),
            },
        )
    }

    pub fn font_size(
        &self,
        run: Option<&'a CharacterProperties>,
        paragraph: Option<&ParagraphProperties>,
    ) -> TextResolved<i32> {
        self.run(run, paragraph, |c| c.size)
            .unwrap_or(TextResolved::new(1800, TextLevel::SchemaDefault))
    }

    pub fn margin_left(&self, own: Option<&'a ParagraphProperties>) -> TextResolved<i32> {
        self.paragraph(own, |p| p.margin_left)
            .unwrap_or(TextResolved::new(0, TextLevel::SchemaDefault))
    }

    pub fn indent(&self, own: Option<&'a ParagraphProperties>) -> TextResolved<i32> {
        self.paragraph(own, |p| p.indent)
            .unwrap_or(TextResolved::new(0, TextLevel::SchemaDefault))
    }

    pub fn folded_list_style(&self) -> TextListStyle {
        let mut out = TextListStyle::default();
        for (level, slot) in out.levels.iter_mut().enumerate() {
            let mut merged = ParagraphProperties::default();
            let mut run = CharacterProperties::default();
            for (from, style) in &self.styles {
                let Some(p) = style.levels.get(level).and_then(|l| l.as_deref()) else {
                    continue;
                };
                fill_paragraph(&mut merged, p);
                if let Some(r) = p.default_run.as_deref() {
                    let under_style = self.font_ref.is_some() && *from != TextLevel::ShapeListStyle;
                    fill_run(&mut run, r, under_style);
                }
            }
            if run != CharacterProperties::default() {
                merged.default_run = Some(Box::new(run));
            }
            if merged != ParagraphProperties::default() {
                *slot = Some(Box::new(merged));
            }
        }
        out
    }

    pub fn folded_body(&self, own: Option<&BodyProperties>) -> BodyProperties {
        let mut out = own.cloned().unwrap_or_default();
        for (_, props) in &self.bodies {
            fill_body(&mut out, props);
        }
        out
    }
}

macro_rules! fill_absent {
    ($into:ident, $from:ident; $($field:ident),* $(,)?) => {
        $(if $into.$field.is_none() {
            $into.$field = $from.$field.clone();
        })*
    };
}

fn fill_paragraph(into: &mut ParagraphProperties, from: &ParagraphProperties) {
    fill_absent!(into, from;
        margin_left, margin_right, indent, align, default_tab_size, rtl,
        east_asian_line_break, font_align, latin_line_break, hanging_punctuation,
        line_spacing, space_before, space_after, bullet_color, bullet_size, bullet_font,
        bullet, tabs);
}

fn fill_run(into: &mut CharacterProperties, from: &CharacterProperties, under_style: bool) {
    fill_absent!(into, from;
        kumimoji, lang, alt_lang, size, bold, italic, underline, strike, kerning, caps,
        spacing, normalize_height, baseline, no_proof, line, effects, highlight,
        underline_line, underline_fill, symbol, rtl);
    if !under_style {
        fill_absent!(into, from; fill, latin, east_asian, complex_script);
    }
}

fn fill_body(into: &mut BodyProperties, from: &BodyProperties) {
    fill_absent!(into, from;
        rotation, space_first_last_paragraph, vertical_overflow, horizontal_overflow,
        vertical, wrap, inset_left, inset_top, inset_right, inset_bottom, columns,
        column_spacing, rtl_columns, from_word_art, anchor, anchor_center,
        force_antialias, upright, compat_line_spacing, warp, autofit, scene3d, text_3d);
}
