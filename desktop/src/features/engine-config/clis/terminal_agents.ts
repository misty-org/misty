/** Agents people run in a terminal: how each one signs in with its own CLI, and where its docs are. */
export interface TerminalAgentHelp {
  id: string;
  name: string;
  /** What to type to sign in. An agent that asks on its first run has none. */
  signIn?: string;
  docs: string;
}

export const TERMINAL_AGENT_HELP: readonly TerminalAgentHelp[] = [
  {
    id: "opencode",
    name: "OpenCode",
    signIn: "opencode auth login",
    docs: "https://opencode.ai/docs/cli/",
  },
  {
    id: "cursor",
    name: "Cursor",
    signIn: "cursor-agent login",
    docs: "https://cursor.com/cli",
  },
  {
    id: "copilot",
    name: "GitHub Copilot",
    signIn: "copilot login",
    docs: "https://docs.github.com/en/copilot/how-tos/copilot-cli",
  },
  {
    id: "droid",
    name: "Droid",
    signIn: "droid, then /login",
    docs: "https://docs.factory.com/droid-cli/overview",
  },
  { id: "kiro", name: "Kiro", signIn: "kiro-cli login", docs: "https://kiro.dev/docs/cli/" },
  { id: "fx", name: "fx", signIn: "fx login", docs: "https://fx.sh" },
  { id: "amp", name: "Amp", docs: "https://ampcode.com/docs" },
  {
    id: "qwen-code",
    name: "Qwen Code",
    signIn: "qwen, then /auth",
    docs: "https://github.com/QwenLM/qwen-code",
  },
  {
    id: "kimi",
    name: "Kimi",
    signIn: "kimi login",
    docs: "https://www.kimi.com/code/docs/en/kimi-code-cli/guides/getting-started",
  },
  {
    id: "goose",
    name: "Goose",
    signIn: "goose configure",
    docs: "https://github.com/aaif-goose/goose",
  },
  { id: "pi", name: "Pi", signIn: "pi, then /login", docs: "https://pi.dev" },
  { id: "omp", name: "OMP", signIn: "omp, then /login", docs: "https://omp.sh" },
  {
    id: "aug",
    name: "Auggie",
    signIn: "auggie auth login",
    docs: "https://docs.augmentcode.com/cli/overview",
  },
  {
    id: "kilo",
    name: "Kilocode",
    signIn: "kilo auth login",
    docs: "https://kilo.ai/docs/code-with-ai/platforms/cli",
  },
  {
    id: "cline",
    name: "Cline",
    signIn: "cline auth",
    docs: "https://docs.cline.bot/usage/cli-overview",
  },
  { id: "devin", name: "Devin", signIn: "devin auth login", docs: "https://docs.devin.ai/cli" },
  {
    id: "codebuddy",
    name: "CodeBuddy",
    signIn: "codebuddy, then /login",
    docs: "https://www.codebuddy.ai/docs/cli/overview",
  },
  {
    id: "hermes",
    name: "Hermes",
    signIn: "hermes model",
    docs: "https://hermes-agent.nousresearch.com/docs/",
  },
  {
    id: "opencode2",
    name: "OpenCode 2",
    signIn: "opencode2 auth login",
    docs: "https://opencode.ai/docs/cli/",
  },
  {
    id: "mimo-code",
    name: "MiMo Code",
    signIn: "mimo auth login",
    docs: "https://mimo.xiaomi.com/coder",
  },
  {
    id: "qoder-cn",
    name: "Qoder CLI China",
    signIn: "qoderclicn, then /login",
    docs: "https://qoder.com.cn",
  },
  { id: "crush", name: "Crush", docs: "https://github.com/charmbracelet/crush" },
  { id: "aider", name: "Aider", docs: "https://aider.chat/docs/install.html" },
  { id: "rovo", name: "Rovo Dev", docs: "https://www.atlassian.com/software/rovo-dev" },
  {
    id: "mistral-vibe",
    name: "Mistral Vibe",
    docs: "https://github.com/mistralai/mistral-vibe",
  },
  { id: "openclaw", name: "OpenClaw", docs: "https://docs.openclaw.ai" },
];
