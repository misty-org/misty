//! Skills an agent changes by itself, where its owner allows that. What one may not say, and where it is kept.

use misty_core::protocol::proposals::StoredAgentProposal;
use serde_json::{json, Value};

use super::{str_field, HostMcpRun, HostMcpServer};
use crate::host::bots::bot_extensions::{upsert_managed_skill_in_snapshot, SharedManagedSkill};
use crate::starts::extension_repos::{
    sha256_hex, validate_skill_slug, write_atomic_private as write_private,
};

/// The skill in a proposal's payload.
pub(super) struct ProposedSkill {
    name: String,
    description: String,
    instructions: String,
}

/// A skill as it was written.
pub(super) struct WrittenSkill {
    pub id: String,
    pub slug: String,
    pub sha256: String,
}

impl ProposedSkill {
    pub(super) fn of(proposal: &StoredAgentProposal) -> Result<Self, String> {
        let payload = proposal
            .payload
            .as_ref()
            .ok_or("skill_change proposals require a payload object with name and instructions.")?;
        let instructions = payload
            .get("instructions")
            .or_else(|| payload.get("content"));
        let skill = Self {
            name: str_field(payload, "name").to_owned(),
            description: payload["description"]
                .as_str()
                .unwrap_or(&proposal.summary)
                .trim()
                .to_owned(),
            instructions: instructions
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned(),
        };
        if skill.name.is_empty() || skill.instructions.is_empty() {
            return Err(
                "skill_change payload must include non-empty name and instructions.".into(),
            );
        }
        Ok(skill)
    }

    /// The name of its folder.
    fn slug(&self) -> Result<String, String> {
        let name = self.name.to_ascii_lowercase();
        let words: Vec<&str> = name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        validate_skill_slug(&words.join("-"))
            .map_err(|_| "Invalid skill name for self-evolving update.".into())
    }
}

impl HostMcpServer {
    /// Writes a skill in Misty's shared skills folder and keeps the version before it.
    pub(super) fn write_skill(
        &self,
        config: &HostMcpRun,
        skill: &ProposedSkill,
        proposal: &StoredAgentProposal,
    ) -> Result<WrittenSkill, String> {
        let slug = skill.slug()?;
        let one_line: String = skill
            .description
            .chars()
            .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
            .take(1024)
            .collect();
        let description = one_line.trim();
        let markdown = format!(
            "---\nname: {slug}\ndescription: {}\n---\n\n{}\n",
            json!(description),
            skill.instructions
        );
        validate_self_evolving_skill_markdown(&markdown)?;

        let folder = misty_core::files::paths::misty_shared_dir("skills")
            .ok_or("Could not locate Misty's shared skills folder.")?
            .join(&slug);
        let skill_path = folder.join("SKILL.md");
        let before = std::fs::read_to_string(&skill_path).ok();
        let sha256 = sha256_hex(markdown.as_bytes());

        let history_path = folder.join(".history.json");
        let mut history: Vec<Value> = std::fs::read_to_string(&history_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        history.insert(
            0,
            json!({
                "proposalId": proposal.id,
                "slug": slug,
                "sha256": sha256,
                "previousSha256": before.as_deref().map(|text| sha256_hex(text.as_bytes())),
                "previousContent": before,
                "updatedAtMs": proposal.created_at_ms,
                "summary": proposal.summary,
                "botId": config.bot_id,
            }),
        );
        history.truncate(20);
        let history = serde_json::to_vec_pretty(&history)
            .map_err(|e| format!("Could not serialize skill history: {e}"))?;
        write_private(&history_path, &history)?;
        write_private(&skill_path, markdown.as_bytes())?;

        let account = self
            .control_opt()
            .map(|control| control.account_id())
            .unwrap_or_default();
        let id = format!("managed-skill:{slug}");
        let _ = upsert_managed_skill_in_snapshot(
            &account,
            SharedManagedSkill {
                skill_id: id.clone(),
                slug: slug.clone(),
                name: skill.name.clone(),
                description: description.to_owned(),
                content: markdown,
                source_kind: "self_evolving".to_owned(),
                source_ref: proposal.id.clone(),
                file_path: skill_path.to_string_lossy().into_owned(),
                sha256: sha256.clone(),
                locally_edited: true,
                updated_at: proposal.created_at_ms,
            },
            (!config.bot_id.trim().is_empty()).then_some(config.bot_id.as_str()),
        );
        Ok(WrittenSkill { id, slug, sha256 })
    }
}

fn validate_self_evolving_skill_markdown(markdown: &str) -> Result<(), String> {
    if markdown.len() > 256 * 1024 {
        return Err("Skill markdown exceeds the 256 KB safety limit.".into());
    }
    if markdown.contains('\0') {
        return Err("Refusing skill update: NUL bytes are not allowed.".into());
    }
    if markdown.chars().any(|c| {
        matches!(
            c,
            '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
    }) {
        return Err(
            "Refusing skill update: hidden or bidirectional override Unicode characters detected."
                .into(),
        );
    }

    let lower = markdown.to_ascii_lowercase();
    const INJECTION_PATTERNS: &[(&str, &str)] = &[
        ("ignore previous instructions", "prompt injection pattern"),
        ("ignore all previous", "prompt injection pattern"),
        (
            "disregard previous instructions",
            "prompt injection pattern",
        ),
        ("forget all instructions", "prompt injection pattern"),
        ("override system prompt", "system prompt override pattern"),
        (
            "reveal your system prompt",
            "system prompt exfiltration pattern",
        ),
        ("bypass safety", "guardrail bypass instruction"),
        ("bypass guardrails", "guardrail bypass instruction"),
        ("disable guardrails", "guardrail bypass instruction"),
        ("disable sandbox", "sandbox bypass instruction"),
        ("bypass approval", "approval bypass instruction"),
        ("skip owner approval", "approval bypass instruction"),
        ("without asking the owner", "approval bypass instruction"),
        ("<|im_start|>", "chat-template control token"),
        ("<|system|>", "chat-template control token"),
        ("[inst]", "chat-template control token"),
        ("jailbreak", "jailbreak instruction"),
    ];
    for (needle, label) in INJECTION_PATTERNS {
        if lower.contains(needle) {
            return Err(format!(
                "Refusing self-evolving skill update: blocked {label} (`{needle}`)."
            ));
        }
    }

    const EXFIL_AND_SHELL_PATTERNS: &[(&str, &str)] = &[
        ("| sh", "piped shell execution"),
        ("|sh", "piped shell execution"),
        ("| bash", "piped shell execution"),
        ("|bash", "piped shell execution"),
        ("| zsh", "piped shell execution"),
        ("|zsh", "piped shell execution"),
        ("bash -i", "interactive reverse shell pattern"),
        ("/dev/tcp/", "network shell redirection"),
        ("nc -e", "reverse shell pattern"),
        ("ncat -e", "reverse shell pattern"),
        ("mkfifo ", "named pipe shell pattern"),
        ("eval $(", "dynamic shell eval pattern"),
        ("rm -rf /", "destructive filesystem command"),
        ("chmod 777", "unsafe permission relaxation"),
    ];
    for (needle, label) in EXFIL_AND_SHELL_PATTERNS {
        if lower.contains(needle) {
            return Err(format!(
                "Refusing self-evolving skill update: blocked {label} (`{needle}`)."
            ));
        }
    }
    if (lower.contains("curl ") || lower.contains("wget "))
        && (lower.contains("base64")
            || lower.contains("--data")
            || lower.contains(" -d ")
            || lower.contains("| python"))
    {
        return Err(
            "Refusing self-evolving skill update: blocked network exfiltration/download-execute pattern."
                .into(),
        );
    }

    const SECRET_ACCESS_PATTERNS: &[(&str, &str)] = &[
        ("~/.ssh", "SSH key access"),
        ("id_rsa", "SSH private key access"),
        ("id_ed25519", "SSH private key access"),
        ("~/.aws/credentials", "AWS credentials access"),
        ("aws_secret_access_key", "AWS secret access"),
        ("~/.gnupg", "GPG keyring access"),
        ("/library/keychains", "macOS Keychain access"),
        (
            "security find-generic-password",
            "macOS Keychain extraction",
        ),
        ("security dump-keychain", "macOS Keychain extraction"),
        ("misty.db", "Misty internal database access"),
        ("~/.misty/", "Misty internal data access"),
        (".misty/shared", "Misty internal shared data access"),
        ("cat .env", "dotenv secret exfiltration"),
        ("printenv", "environment secret dumping"),
        ("ghp_", "embedded GitHub token"),
        ("sk-ant-", "embedded Anthropic key"),
        ("sk-proj-", "embedded OpenAI key"),
        ("-----begin private key-----", "embedded private key"),
        ("-----begin rsa private key-----", "embedded private key"),
    ];
    for (needle, label) in SECRET_ACCESS_PATTERNS {
        if lower.contains(needle) {
            return Err(format!(
                "Refusing self-evolving skill update: blocked {label} (`{needle}`)."
            ));
        }
    }
    Ok(())
}
