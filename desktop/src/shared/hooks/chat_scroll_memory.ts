import { createDeviceSetting } from "@/shared/lib/device_setting";

export interface ChatScrollPlace {
  bottom: boolean;
  id?: string;
  offset?: number;
  at: number;
}

const limit = 300;
const saveDelay = 600;

const useChatScrollMemory = createDeviceSetting<Record<string, ChatScrollPlace>>({
  scope: "chat-scroll-positions",
  defaults: {},
  normalize: (stored) => {
    const places: Record<string, ChatScrollPlace> = {};
    if (!stored || typeof stored !== "object") return places;
    for (const [key, value] of Object.entries(stored as Record<string, Partial<ChatScrollPlace>>)) {
      if (!value || typeof value.bottom !== "boolean") continue;
      places[key] = {
        bottom: value.bottom,
        id: typeof value.id === "string" ? value.id : undefined,
        offset: Number.isFinite(value.offset) ? value.offset : undefined,
        at: Number.isFinite(value.at) ? Number(value.at) : 0,
      };
    }
    return places;
  },
});

const pending = new Map<string, ChatScrollPlace>();
let timer: ReturnType<typeof setTimeout> | undefined;

export function readChatScroll(key: string): ChatScrollPlace | undefined {
  return pending.get(key) ?? useChatScrollMemory.getState().value[key];
}

export function flushChatScroll() {
  clearTimeout(timer);
  timer = undefined;
  if (!pending.size) return;
  const batch = [...pending];
  pending.clear();
  useChatScrollMemory.getState().set((current) => {
    const next = { ...current };
    for (const [key, place] of batch) next[key] = place;
    const keys = Object.keys(next);
    if (keys.length > limit)
      for (const key of keys.sort((a, b) => next[b].at - next[a].at).slice(limit)) delete next[key];
    return next;
  });
}

export function rememberChatScroll(key: string, place: Omit<ChatScrollPlace, "at">) {
  pending.set(key, { ...place, at: Date.now() });
  clearTimeout(timer);
  timer = setTimeout(flushChatScroll, saveDelay);
}

if (typeof window !== "undefined") {
  window.addEventListener("pagehide", flushChatScroll);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") flushChatScroll();
  });
}
