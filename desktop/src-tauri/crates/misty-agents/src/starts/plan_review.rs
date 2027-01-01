//! The smallest typed contract for plan preview and human review.
//!
//! The source of truth is the `cli_plan_reviews` table plus the native reply context parked in
//! the backend registry; neither the CLI transcript nor the search index carries review meaning.
//! The renderer submits only `planId + expectedRevision + decision + optional feedback`; native
//! RPC methods, paths and reply contexts never leave native code.
//!
//! Review states:
//! `draft → awaiting_review → submitting → approved | changes_requested | deferred`
//! plus the terminal `cancelled | expired | superseded`. `deferred` (not now) is not terminal:
//! the native wait point is still parked, and the person can come back to the same session and
//! decide (both deferred and awaiting_review accept a submission).
//!
//! Execution is tracked apart: `not_started / starting / running / completed / failed /
//! unknown`. approved is not "executed"; a successful pipe write is no proof the other side ran
//! it either. A lost connection may only be marked unknown and checked upstream first, never
//! blindly resent (no engine has an idempotent approval key).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PlanApproval {
    Typed {
        #[serde(rename = "reviewKind")]
        review_kind: PlanReviewKind,
        evidence: &'static str,
        limitations: &'static str,
    },
    Legacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanReviewKind {
    NativeRequest,
    NextTurn,
}

impl PlanReviewKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NativeRequest => "native_request",
            Self::NextTurn => "next_turn",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "native_request" => Some(Self::NativeRequest),
            "next_turn" => Some(Self::NextTurn),
            _ => None,
        }
    }
}
