use crate::docs::model::NodeId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ModelPos {
    pub node: NodeId,
    pub offset: u32,
}

impl ModelPos {
    #[must_use]
    pub const fn new(node: NodeId, offset: u32) -> Self {
        Self { node, offset }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ModelRange {
    pub start: ModelPos,
    pub end: ModelPos,
}

impl ModelRange {
    #[must_use]
    pub const fn new(start: ModelPos, end: ModelPos) -> Self {
        Self { start, end }
    }
}
