/**
 * A chat has no terminal behind it, here or on another computer, so its own ID stands for it. Any
 * other session is a terminal, whatever program runs in it, and belongs in the Toolkit.
 */
export const isTerminalFreeChat = (id: string) => id.startsWith("sess_");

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
  } catch {
    // The scoped host inventory remains available from the footer.
  }
}
