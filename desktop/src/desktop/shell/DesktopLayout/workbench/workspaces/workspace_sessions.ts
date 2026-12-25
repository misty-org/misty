import type { ResourceSession } from "@misty/ui";

// openWorkspaceAgent assigns this prefix before the host can identify the CLI.
// Only classify live rows returned by the scoped session inventory.
export function isWorkspaceAgentSession(session: ResourceSession) {
  return Boolean(session.agent) || session.id.startsWith("mode-terminal-agent-");
}

/**
 * A chat has no terminal behind it, here or on another computer, so its own ID stands for it. A
 * tab that is an agent's own CLI is known by its terminal's ID instead.
 */
export const isTerminalFreeChat = (id: string) => id.startsWith("sess_");

const changes = new Set<(key: string) => void>();
export function onSessionsChanged(keys: ReadonlySet<string>, refresh: () => void) {
  const listener = (changed: string) => {
    if (keys.has(changed)) refresh();
  };
  changes.add(listener);
  return () => {
    changes.delete(listener);
  };
}
// Binding changes after reconnect even when the stored ID does not change.
export function sessionsChanged(key: string) {
  for (const listener of changes) listener(key);
}

// A saved id is only a layout hint. Resolve every tab from this owner’s live
// host inventory, including after browser restoration and agent sign-out.
export function sessionKey(scope: string, id: string) {
  return "misty.workspace.shells.v1." + JSON.stringify([scope, id]);
}
export function sessionIds(key: string): string[] {
  try {
    const value: unknown = JSON.parse(sessionStorage.getItem(key) ?? "[]");
    return Array.isArray(value)
      ? value.filter(
          (id) =>
            typeof id === "string" && (id.startsWith("mode-terminal-") || isTerminalFreeChat(id)),
        )
      : [];
  } catch {
    return [];
  }
}
export function rememberSession(key: string, id: string) {
  try {
    sessionStorage.setItem(
      key,
      JSON.stringify([id, ...sessionIds(key).filter((item) => item !== id)]),
    );
    sessionsChanged(key);
  } catch {
    // The scoped host inventory remains available from the footer.
  }
}

// Removing a closed pane only drops the local layout hint for that exact ID.
// The terminal's history and other workspace associations remain untouched.
export function forgetSession(key: string, id: string) {
  try {
    const ids = sessionIds(key).filter((item) => item !== id);
    if (ids.length) sessionStorage.setItem(key, JSON.stringify(ids));
    else sessionStorage.removeItem(key);
  } catch {
    // The next inventory refresh still rules out ended processes.
  }
  sessionsChanged(key);
}
