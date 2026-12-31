//! One folder for each agent, with everything that is only that agent's, and the one list of them all.
//!
//! `acp` and `jsonl` aren't agents. They are the two languages several agents share, written once, and an agent's
//! own folder adds what it says differently. Something new starts in the folder of the agent that brought it, and
//! moves up only once a second agent needs it.

pub mod acp;
pub mod amp;
pub mod ante;
pub mod antigravity;
pub mod auggie;
pub mod autohand;
pub mod claude;
pub mod cline;
pub mod codebuddy;
pub mod codex;
pub mod command_code;
pub mod copilot;
pub mod crush;
pub mod cursor;
pub mod devin;
pub mod droid;
pub mod dsh;
pub mod fx;
pub mod gemini;
pub mod generic;
pub mod goose;
pub mod grok;
pub mod hermes;
pub mod huggingface;
pub mod jsonl;
pub mod kilo;
pub mod kimi;
pub mod kiro;
pub mod mimo_code;
pub mod minimax_code;
pub mod mistral_vibe;
pub mod muse;
pub mod omp;
pub mod opencode;
pub mod opencode2;
pub mod openrouter;
pub mod pi;
pub mod qoder;
pub mod qoder_cn;
pub mod qwen_code;
pub mod reasonix;

use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::harness::Provider;
use acp::agent::Agent;

macro_rules! speaks_acp {
    ($($flavor:ident => $agent:path,)*) => {
        /// The provider with this ID.
        pub fn of(kind: EngineKind) -> &'static dyn Provider {
            match kind {
                EngineKind::Claude => &claude::Claude,
                EngineKind::Codex => &codex::Codex,
                EngineKind::Acp(AcpFlavor::Amp) => &amp::Amp,
                EngineKind::Acp(AcpFlavor::Muse) => &muse::Muse,
                EngineKind::Acp(AcpFlavor::Pi) => &pi::Pi,
                $(EngineKind::Acp(AcpFlavor::$flavor) => &$agent,)*
            }
        }

        /// What an agent that speaks ACP does its own way.
        pub fn agent(flavor: AcpFlavor) -> &'static dyn Agent {
            match flavor {
                // These speak something else, so nothing is known about their ACP.
                AcpFlavor::Amp | AcpFlavor::Muse | AcpFlavor::Pi => &generic::Generic,
                $(AcpFlavor::$flavor => &$agent,)*
            }
        }
    };
}

speaks_acp! {
    Generic => generic::Generic,
    Grok => grok::Grok,
    Agy => antigravity::Antigravity,
    Gemini => gemini::Gemini,
    OpenCode => opencode::OpenCode,
    Cursor => cursor::Cursor,
    Kiro => kiro::Kiro,
    Fx => fx::Fx,
    Copilot => copilot::Copilot,
    Droid => droid::Droid,
    QwenCode => qwen_code::QwenCode,
    Kimi => kimi::Kimi,
    Goose => goose::Goose,
    Codebuddy => codebuddy::Codebuddy,
    Omp => omp::Omp,
    Cline => cline::Cline,
    Kilo => kilo::Kilo,
    Devin => devin::Devin,
    Hermes => hermes::Hermes,
    Auggie => auggie::Auggie,
    MimoCode => mimo_code::MimoCode,
    Dsh => dsh::Dsh,
    QoderCn => qoder_cn::QoderCn,
    OpenCode2 => opencode2::OpenCode2,
    Crush => crush::Crush,
    MiniMaxCode => minimax_code::MiniMaxCode,
    Ante => ante::Ante,
    Autohand => autohand::Autohand,
    CommandCode => command_code::CommandCode,
    MistralVibe => mistral_vibe::MistralVibe,
    Qoder => qoder::Qoder,
    Reasonix => reasonix::Reasonix,
    OpenRouter => openrouter::OpenRouter,
    HuggingFace => huggingface::HuggingFace,
}
