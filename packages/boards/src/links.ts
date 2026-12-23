import type { Linked } from "./bridge";

const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

/**
 * Answers what the editor asks about links to other canvases: their titles, and finding one by name.
 * It knows no blocks inside them, and not which canvases link here. The desktop reads the whole Space for that.
 */
export function answerLinks(address: string, init: RequestInit | undefined, canvases: Linked[]): Promise<Response> | null {
  const url = new URL(address, "https://misty.invalid");
  const found = (id: string | null) => canvases.find((canvas) => canvas.id === id);
  switch (url.pathname) {
    case "/v1/backlinks":
      return Promise.resolve(answer({ items: [], total: 0, blocks: {}, next: null }));
    case "/v1/links/resolve": {
      const { targets = [] } = JSON.parse(String(init?.body ?? "{}")) as { targets?: { fileId: string; blockId?: string }[] };
      const items = targets.map(({ fileId, blockId = null }) => {
        const canvas = found(fileId);
        return canvas ? { fileId, blockId, state: "ok", title: canvas.name, path: null } : { fileId, blockId, state: "none" };
      });
      return Promise.resolve(answer({ items }));
    }
    case "/v1/links/targets": {
      const canvas = found(url.searchParams.get("fileId"));
      return Promise.resolve(canvas ? answer({ fileId: canvas.id, title: canvas.name, path: null, items: [] }) : answer({ code: "ROLE_FORBIDDEN" }, 403));
    }
    case "/v1/links/preview": {
      const fileId = url.searchParams.get("fileId");
      const canvas = found(fileId);
      return Promise.resolve(answer(canvas ? { fileId, state: "ok", title: canvas.name, path: null, updatedAt: canvas.at, updatedBy: null, block: null, lines: [] } : { fileId, state: "none" }));
    }
    case "/v1/search": {
      const words = (url.searchParams.get("q") ?? "").toLowerCase().split(/\s+/).filter(Boolean);
      const hits = canvases.filter(({ name }) => words.every((word) => name.toLowerCase().includes(word)));
      return Promise.resolve(answer({ items: hits.slice(0, 8).map(({ id, name, at }) => ({ fileId: id, title: name, snippet: "", updatedAt: at })), partial: false, next: null }));
    }
    default:
      return null;
  }
}
