import { Button, Text } from "@misty-ui/desktop";
import { useEngineReadiness, type TerminalAgentId } from "@features/agents";
import { openHubSection } from "@shared/lib/hubRoute";
import { ENGINE_IDS, engineSpec } from "@misty/agent-kit/engines/engineNames";

function signInHint(engine: string): string {
  const agent = (ENGINE_IDS as readonly string[]).includes(engine) ? engineSpec(engine) : undefined;
  return agent?.signIn
    ? `Sign in to ${agent.name} in Hub › Agents or run ${agent.signIn} in Terminal.`
    : "Sign in to this agent in Hub › Agents before starting a thread.";
}

/** Clear inline recovery notice when no agent CLI is installed or the chosen CLI isn't signed in. */
export function BuildAgentReadinessBanner({
  engine,
  engineLabel,
  hasInstalledAgents,
  loading,
  elsewhere,
  onRecheck,
}: {
  engine?: TerminalAgentId;
  engineLabel?: string;
  hasInstalledAgents: boolean;
  loading: boolean;
  elsewhere?: { hostId: string; name: string; problem?: string };
  onRecheck(): void;
}) {
  const readiness = useEngineReadiness(!elsewhere && engine ? engine : "");

  if (loading) return null;

  if (elsewhere?.problem) {
    return (
      <div className="mb-2 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {elsewhere.problem}
        </Text>
        <Button variant="secondary" onClick={onRecheck}>
          Try again
        </Button>
      </div>
    );
  }

  if (!hasInstalledAgents) {
    return (
      <div className="mb-2 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {elsewhere
            ? `No supported coding agent CLI is installed on ${elsewhere.name}. Install Claude Code or Codex there, then try again.`
            : "No coding agent CLI is installed yet. Install Claude Code or Codex in Hub › Agents."}
        </Text>
        <div className="flex shrink-0 items-center gap-1.5">
          {!elsewhere ? (
            <Button variant="primary" onClick={() => openHubSection("engines-clis")}>
              Open Hub
            </Button>
          ) : null}
          <Button variant="secondary" onClick={onRecheck}>
            Check again
          </Button>
        </div>
      </div>
    );
  }

  if (!elsewhere && engine && readiness.state === "sign-in") {
    return (
      <div className="mb-2 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {engineLabel ?? engine} isn’t signed in yet. {signInHint(engine)}
        </Text>
        <div className="flex shrink-0 items-center gap-1.5">
          <Button variant="primary" onClick={() => openHubSection("engines-clis")}>
            Sign in
          </Button>
          <Button
            variant="secondary"
            onClick={() => {
              readiness.view.refresh();
              onRecheck();
            }}
          >
            Check again
          </Button>
        </div>
      </div>
    );
  }

  return null;
}
