//! Ink as plain typed values (`docs/spec/INK.md`, W3C InkML): the part a `p:contentPart`
//! names, `inkml:ink`, with `msink:context` inside `inkml:annotationXML`, and the
//! recorded `iact:actions`.
//!
//! A stroke's `inkml:trace` holds its points as the file wrote them: nothing here decodes
//! them, since drawing is Tier 2I's. `mc:Fallback`'s picture is a shape on the slide, so it
//! keeps its own bytes and is never regenerated here.

pub mod schema;

use crate::properties::Lexical;
use schema::{BrushProperty, Ink2016ExtendedBrushPropertyName, Ink2016InkEffectsType};
