export const ENGINE_IDS = ["claude", "codex", "grok", "agy", "gemini"] as const;
export type EngineId = (typeof ENGINE_IDS)[number];

export const OFFERED_ENGINES: readonly EngineId[] = ["claude", "codex", "agy", "grok", "gemini"];

export const PROFILE_CAPABLE_ENGINES = ["claude", "codex", "grok", "agy"] as const;
export type ProfileCapableEngineId = (typeof PROFILE_CAPABLE_ENGINES)[number];

/** What Misty knows of an agent's program. Its name, sign-in hint and docs are written only here. */
export interface AgentSpec {
  name: string;
  /** Set when Misty can install the program itself. */
  npmPackage?: string;
  /** What to type to sign in. An agent that asks on its first run has none. */
  signIn?: string;
  docs?: string;
}

const STANDARD_AGENTS: Record<EngineId, AgentSpec & { docs: string }> = {
  claude: {
    name: "Claude Code",
    npmPackage: "@anthropic-ai/claude-code",
    signIn: "claude auth login",
    docs: "https://code.claude.com/docs/en/cli-reference",
  },
  codex: {
    name: "Codex",
    npmPackage: "@openai/codex",
    signIn: "codex login",
    docs: "https://learn.chatgpt.com/docs/codex/cli",
  },
  grok: { name: "Grok CLI", signIn: "grok login", docs: "https://x.ai/cli" },
  agy: { name: "Antigravity", docs: "https://www.antigravity.google/docs/cli/headless/" },
  gemini: {
    name: "Gemini CLI",
    npmPackage: "@google/gemini-cli",
    signIn: "gemini",
    docs: "https://github.com/google-gemini/gemini-cli",
  },
};

/** The agents beyond the standard ones, in the order Settings lists those with docs. */
const OTHER_AGENTS: Readonly<Record<string, AgentSpec>> = {
  opencode: {
    name: "OpenCode",
    npmPackage: "opencode-ai",
    signIn: "opencode auth login",
    docs: "https://opencode.ai/docs/cli/",
  },
  amp: {
    name: "Amp",
    npmPackage: "@sourcegraph/amp",
    signIn: "amp login or AMP_API_KEY",
    docs: "https://ampcode.com/manual",
  },
  reasonix: {
    name: "Reasonix",
    npmPackage: "reasonix",
    signIn: "reasonix setup",
    docs: "https://github.com/esengine/DeepSeek-Reasonix",
  },
  openrouter: {
    name: "OpenRouter",
    npmPackage: "opencode-ai",
    signIn: "OPENROUTER_API_KEY (runs via OpenCode)",
    docs: "https://openrouter.ai/docs/quickstart",
  },
  huggingface: {
    name: "Hugging Face",
    npmPackage: "opencode-ai",
    signIn: "HF_TOKEN (runs via OpenCode)",
    docs: "https://huggingface.co/docs/inference-providers/index",
  },
  cursor: { name: "Cursor", signIn: "cursor-agent login", docs: "https://cursor.com/cli" },
  copilot: {
    name: "GitHub Copilot",
    npmPackage: "@github/copilot",
    signIn: "copilot login",
    docs: "https://docs.github.com/en/copilot/how-tos/copilot-cli",
  },
  droid: {
    name: "Droid",
    signIn: "droid, then /login",
    docs: "https://docs.factory.com/droid-cli/overview",
  },
  kiro: { name: "Kiro", signIn: "kiro-cli login", docs: "https://kiro.dev/docs/cli/" },
  fx: { name: "fx", signIn: "fx login", docs: "https://fx.sh" },
  "qwen-code": {
    name: "Qwen Code",
    npmPackage: "@qwen-code/qwen-code",
    signIn: "qwen, then /auth",
    docs: "https://github.com/QwenLM/qwen-code",
  },
  kimi: {
    name: "Kimi",
    signIn: "kimi login",
    docs: "https://www.kimi.com/code/docs/en/kimi-code-cli/guides/getting-started",
  },
  goose: { name: "Goose", signIn: "goose configure", docs: "https://github.com/aaif-goose/goose" },
  pi: {
    name: "Pi",
    npmPackage: "@mariozechner/pi-coding-agent",
    signIn: "pi, then /login",
    docs: "https://pi.dev",
  },
  omp: {
    name: "OMP",
    npmPackage: "@oh-my-pi/pi-coding-agent",
    signIn: "omp, then /login",
    docs: "https://omp.sh",
  },
  aug: {
    name: "Auggie",
    signIn: "auggie auth login",
    docs: "https://docs.augmentcode.com/cli/overview",
  },
  kilo: {
    name: "Kilocode",
    npmPackage: "@kilocode/cli",
    signIn: "kilo auth login",
    docs: "https://kilo.ai/docs/code-with-ai/platforms/cli",
  },
  cline: {
    name: "Cline",
    npmPackage: "cline",
    signIn: "cline auth",
    docs: "https://docs.cline.bot/usage/cli-overview",
  },
  devin: { name: "Devin", signIn: "devin auth login", docs: "https://docs.devin.ai/cli" },
  codebuddy: {
    name: "CodeBuddy",
    signIn: "codebuddy, then /login",
    docs: "https://www.codebuddy.ai/docs/cli/overview",
  },
  hermes: {
    name: "Hermes",
    signIn: "hermes model",
    docs: "https://hermes-agent.nousresearch.com/docs/",
  },
  opencode2: {
    name: "OpenCode 2",
    signIn: "opencode2 auth login",
    docs: "https://opencode.ai/docs/cli/",
  },
  "mimo-code": {
    name: "MiMo Code",
    signIn: "mimo auth login",
    docs: "https://mimo.xiaomi.com/coder",
  },
  "qoder-cn": {
    name: "Qoder CLI China",
    signIn: "qoderclicn, then /login",
    docs: "https://qoder.com.cn",
  },
  qoder: {
    name: "Qoder CLI",
    signIn: "qodercli login",
    docs: "https://docs.qoder.com/cli/installation",
  },
  "mistral-vibe": {
    name: "Mistral Vibe",
    signIn: "vibe-acp --setup",
    docs: "https://github.com/mistralai/mistral-vibe",
  },
  "command-code": {
    name: "Command Code",
    npmPackage: "command-code",
    signIn: "command-code login",
    docs: "https://commandcode.ai/docs/quickstart",
  },
  autohand: {
    name: "Autohand Code",
    signIn: "autohand --login",
    docs: "https://github.com/autohandai/code-cli",
  },
  ante: {
    name: "Ante",
    signIn: "ante-acp --login",
    docs: "https://github.com/AntigmaLabs/ante/tree/main/ante-acp",
  },
  "minimax-code": {
    name: "MiniMax Code",
    signIn: "mcode login",
    docs: "https://github.com/MiniMax-AI/minimax-code",
  },
  crush: { name: "Crush", signIn: "crush login", docs: "https://github.com/charmbracelet/crush" },
  dsh: { name: "DeepSeek Harness" },
  "claude-agent-teams": { name: "Claude Agent Teams (in-process)" },
  openclaude: { name: "OpenClaude" },
  trae: { name: "Trae" },
  "prime-agent": { name: "Prime Agent" },
  aider: { name: "Aider" },
  freebuff: { name: "Freebuff" },
  codebuff: { name: "Codebuff" },
  continue: { name: "Continue" },
  rovo: { name: "Rovo Dev" },
  openclaw: { name: "OpenClaw" },
  muse: {
    name: "Muse",
    signIn: "muse login",
    docs: "https://dev.meta.ai/docs/muse-code",
  },
  zcode: { name: "ZCode" },
  jcode: { name: "Jcode" },
};

const ofStandard = <T>(pick: (agent: AgentSpec & { docs: string }) => T) =>
  Object.fromEntries(ENGINE_IDS.map((id) => [id, pick(STANDARD_AGENTS[id])])) as Record<
    EngineId,
    T
  >;

export const ENGINE_NAMES = ofStandard((agent) => agent.name);
export const ENGINE_DOCS_URLS = ofStandard((agent) => agent.docs);

/** The other agents Misty can chat with, for the list in Settings. */
export const OTHER_AGENT_HELP = Object.entries(OTHER_AGENTS).flatMap(([id, agent]) =>
  agent.docs ? [{ id, ...agent, docs: agent.docs }] : [],
);

/** Every agent whose turns Misty reads itself. It starts no others. */
export const CHAT_ENGINES: ReadonlySet<string> = new Set([
  ...ENGINE_IDS,
  "opencode",
  "cursor",
  "kiro",
  "fx",
  "muse",
  "pi",
  "copilot",
  "droid",
  "qwen-code",
  "kimi",
  "goose",
  "codebuddy",
  "omp",
  "cline",
  "kilo",
  "devin",
  "hermes",
  "aug",
  "mimo-code",
  "dsh",
  "qoder-cn",
  "opencode2",
  "crush",
  "minimax-code",
  "ante",
  "autohand",
  "command-code",
  "mistral-vibe",
  "qoder",
  "amp",
  "reasonix",
  "openrouter",
  "huggingface",
]);

/** Names a running program reports, where they differ from the agent's own ID. */
const REPORTED_IDS: Readonly<Record<string, string>> = {
  "claude-code": "claude",
  qodercli: "qoder",
  qwen: "qwen-code",
  "hugging-face": "huggingface",
  hf: "huggingface",
  "open-router": "openrouter",
};

export function agentIdOf(reported: string): string {
  const id = reported.trim().toLowerCase();
  return REPORTED_IDS[id] ?? id;
}

/** Whether Misty can hold a chat with this agent. One without a chat can't be started from a workspace. */
export const hasChat = (engine: string): boolean => CHAT_ENGINES.has(agentIdOf(engine));

export function supportsAccountProfiles(engine: string): engine is ProfileCapableEngineId {
  const id = agentIdOf(engine);
  return (PROFILE_CAPABLE_ENGINES as readonly string[]).includes(id);
}

export function engineSpec(id: string): AgentSpec | undefined {
  const agent = agentIdOf(id);
  return STANDARD_AGENTS[agent as EngineId] ?? OTHER_AGENTS[agent];
}

export function engineName(id: string): string {
  return engineSpec(id)?.name ?? id;
}
