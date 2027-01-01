pub mod schema;

use crate::slides::model::math::{InlineMath, MathAlternate, MathItem, TextMath};
use crate::slides::model::text::TextItem;
use crate::slides::ooxml::MARKUP_COMPATIBILITY;

use crate::slides::import::diagram::{GraphicError, GraphicFinding, Res, SchemaReader};
use crate::slides::import::properties::{Elem, ImportError, ImportFindingKind as K, Reader, ns};
use crate::slides::import::text::TextReader;

pub const A14: &[&str] = &["http://schemas.microsoft.com/office/drawing/2010/main"];
const MC: &[&str] = &[MARKUP_COMPATIBILITY];

pub(crate) fn read_text_math(c: &mut SchemaReader<'_, '_>, el: &Elem) -> Res<TextMath> {
    c.enter()?;
    c.finish(el);
    let mut out = TextMath::default();
    for child in c.children(el)? {
        if child.is(schema::NS_M, "oMath") {
            out.items
                .push(MathItem::OMath(Box::new(schema::read_o_math(c, &child)?)));
        } else if child.is(schema::NS_M, "oMathPara") {
            out.items
                .push(MathItem::OMathPara(Box::new(schema::read_o_math_para(
                    c, &child,
                )?)));
        } else {
            c.retained(&child);
        }
    }
    c.leave();
    Ok(out)
}

struct Shape {
    choice: Elem,
    math: Elem,
    fallback: Option<Elem>,
}

fn equation_shape(r: &Reader<'_>, el: &Elem) -> Result<Option<Shape>, ImportError> {
    let (mut choice, mut fallback) = (None, None);
    for child in r.children(el)? {
        if child.is(MC, "Choice") && choice.is_none() {
            choice = Some(child);
        } else if child.is(MC, "Fallback") && fallback.is_none() {
            fallback = Some(child);
        } else {
            return Ok(None);
        }
    }
    let Some(choice) = choice else {
        return Ok(None);
    };
    let inner = r.children(&choice)?;
    let [math] = inner.as_slice() else {
        return Ok(None);
    };
    if !math.is(A14, "m") {
        return Ok(None);
    }
    Ok(Some(Shape {
        math: math.clone(),
        choice,
        fallback,
    }))
}

impl TextReader<'_, '_> {
    fn math_reader_run<T>(
        &mut self,
        read: impl FnOnce(&mut SchemaReader<'_, '_>) -> Res<T>,
    ) -> Result<Option<T>, ImportError> {
        let limits = self.r.limits.graphic;
        let spent = self.counts.math_elements;
        let mut c = SchemaReader::new(
            &mut *self.r,
            self.rels,
            &mut *self.color,
            &mut *self.counts,
            self.drawing,
            limits,
        );
        c.elements = spent;
        let out = read(&mut c);
        let spent = c.elements;
        self.counts.math_elements = spent;
        match out {
            Ok(v) => Ok(Some(v)),
            Err(GraphicError::Bound { .. }) => Ok(None),
            Err(GraphicError::Import(err)) => Err(err),
        }
    }

    pub(crate) fn inline_math(&mut self, el: &Elem) -> Result<TextItem, ImportError> {
        let Some(math) = self.math_reader_run(|c| read_text_math(c, el))? else {
            self.r
                .note(K::Graphic(GraphicFinding::EquationOverLimit), el, None);
            return Ok(TextItem::Retained(el.local.clone()));
        };
        Ok(TextItem::Math(Box::new(InlineMath {
            math: Some(math),
            alternate: None,
        })))
    }

    pub(crate) fn inline_alternate(&mut self, el: &Elem) -> Result<TextItem, ImportError> {
        let Some(shape) = equation_shape(self.r, el)? else {
            self.r.retained(el);
            return Ok(TextItem::Retained(el.local.clone()));
        };
        let Some(math) = self.math_reader_run(|c| read_text_math(c, &shape.math))? else {
            self.r
                .note(K::Graphic(GraphicFinding::EquationOverLimit), el, None);
            return Ok(TextItem::Retained(el.local.clone()));
        };
        let requires = shape.choice.get("Requires").map(str::to_owned);
        let fallback = match &shape.fallback {
            None => None,
            Some(fallback) => {
                let mut items = Vec::new();
                for child in self.r.children(fallback)? {
                    items.push(self.fallback_item(&child)?);
                }
                Some(items)
            }
        };
        Ok(TextItem::Math(Box::new(InlineMath {
            math: Some(math),
            alternate: Some(MathAlternate { requires, fallback }),
        })))
    }

    fn fallback_item(&mut self, child: &Elem) -> Result<TextItem, ImportError> {
        let dml = child.in_namespace(ns::DML);
        Ok(match child.local.as_str() {
            "r" if dml => TextItem::Run(self.run(child)?),
            "br" if dml => TextItem::Break(self.line_break(child)?),
            "fld" if dml => TextItem::Field(self.field(child)?),
            other => {
                self.r.retained(child);
                TextItem::Retained(other.to_owned())
            }
        })
    }
}
