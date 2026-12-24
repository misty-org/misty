/** What a Misty link leads to. */
export type MistyLink =
  | { kind: "task"; spaceId: string; id: string }
  | { kind: "file"; spaceId: string; id: string }
  | {
      kind: "chat";
      spaceId: string;
      conversationId: string;
      threadId?: string;
      messageId?: string;
    }
  | { kind: "space"; spaceId: string }
  | { kind: "invite"; link: string }
  | { kind: "approve" };

/**
 * Reads a link that another app opened Misty with. Anyone can write one, so it only says which page to show:
 * whoever follows it still reads that page and presses what is on it. Nothing for a link that isn't known.
 */
export function readMistyLink(url: string): MistyLink | undefined {
  const [, path = "", query = ""] =
    /^misty(?:-dev)?:\/\/([^?#]*)(?:\?([^#]*))?/i.exec(url.trim()) ?? [];
  try {
    const parts = path.split("/").filter(Boolean).map(decodeURIComponent);
    const asked = new Map(
      query.split("&").map((pair) => {
        const [name = "", ...value] = pair.split("=");
        return [name, decodeURIComponent(value.join("="))] as const;
      }),
    );
    if (parts[0] === "pair" || parts[0] === "device") return { kind: "approve" };
    if (parts[0] !== "open") return undefined;
    const [, area, spaceId, page] = parts;
    if (area === "pair") return { kind: "approve" };
    if (area === "invite") return spaceId ? { kind: "invite", link: url.trim() } : undefined;
    if (area !== "spaces" || !spaceId) return undefined;
    const task = asked.get("task");
    const file = asked.get("artifact");
    if (page === "tasks" && task) return { kind: "task", spaceId, id: task };
    if (page === "artifacts" && file) return { kind: "file", spaceId, id: file };
    if (page === "social")
      return {
        kind: "chat",
        spaceId,
        conversationId: asked.get("conversation") ?? "",
        threadId: asked.get("thread") || undefined,
        messageId: asked.get("message") || undefined,
      };
    return { kind: "space", spaceId };
  } catch {
    // Its escapes are broken.
    return undefined;
  }
}
