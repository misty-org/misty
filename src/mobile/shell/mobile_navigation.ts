import { create } from "zustand";

export type MobileTab = "spaces" | "search" | "computers" | "you";

export type MobileSpaceSection =
  | "agents"
  | "ai"
  | "tasks"
  | "artifacts"
  | "voice"
  | "docs"
  | "sheets"
  | "slides"
  | "canvas"
  | "whiteboard";

export type MobilePlace =
  | { kind: "spaces" }
  | { kind: "space"; spaceId: string }
  | {
      kind: "channel";
      spaceId: string;
      conversationId: string;
      messageId?: string;
      threadId?: string;
    }
  | { kind: "section"; spaceId: string; section: MobileSpaceSection; itemId?: string }
  | { kind: "space-settings"; spaceId: string }
  | { kind: "space-members"; spaceId: string }
  | { kind: "person"; spaceId: string; userId: string }
  | { kind: "invite"; token: string };

export type MobileOpening = { place: MobilePlace; push: boolean; nonce: number };

export const useMobileNavigation = create<{
  tab: MobileTab;
  activeSpaceId: string;
  opening: MobileOpening | null;
  setTab(tab: MobileTab): void;
  setActiveSpace(spaceId: string): void;
  open(place: MobilePlace, push?: boolean): void;
  reset(): void;
}>((set, get) => ({
  tab: "spaces",
  activeSpaceId: "",
  opening: null,
  setTab: (tab) => set({ tab }),
  setActiveSpace: (spaceId) => set({ tab: "spaces", activeSpaceId: spaceId }),
  open: (place, push = false) =>
    set((state) => ({
      tab: "spaces",
      activeSpaceId: "spaceId" in place && place.spaceId ? place.spaceId : state.activeSpaceId,
      opening: { place, push, nonce: (get().opening?.nonce ?? 0) + 1 },
    })),
  reset: () => set({ tab: "spaces", activeSpaceId: "", opening: null }),
}));

export function openMobilePlace(place: MobilePlace, push = false) {
  useMobileNavigation.getState().open(place, push);
}

export function placeKey(place: MobilePlace): string {
  if (place.kind === "spaces") return "spaces";
  if (place.kind === "space") return `space:${place.spaceId}`;
  if (place.kind === "channel") return `channel:${place.spaceId}:${place.conversationId}`;
  if (place.kind === "section")
    return `section:${place.spaceId}:${place.section}:${place.itemId ?? ""}`;
  if (place.kind === "space-settings") return `space-settings:${place.spaceId}`;
  if (place.kind === "space-members") return `space-members:${place.spaceId}`;
  if (place.kind === "invite") return `invite:${place.token}`;
  return `person:${place.spaceId}:${place.userId}`;
}

export function placePath(place: MobilePlace): MobilePlace[] {
  const spaces: MobilePlace = { kind: "spaces" };
  if (place.kind === "spaces") return [spaces];
  if (place.kind === "invite") return [spaces, place];
  const space: MobilePlace = { kind: "space", spaceId: place.spaceId };
  if (place.kind === "space") return [spaces, space];
  return [spaces, space, place];
}

const VALID_SECTIONS = new Set<string>([
  "agents",
  "ai",
  "hub",
  "core",
  "orchestrator",
  "tasks",
  "artifacts",
  "voice",
  "docs",
  "sheets",
  "slides",
  "canvas",
  "whiteboard",
]);

/**
 * Translates any desktop app route (e.g. `/spaces/:id/tasks`, `/spaces/:id/docs/:docId`,
 * `/spaces/:id/chat?conversation=...`, `/invite/:token`) into a `MobilePlace` so
 * existing desktop components calling `requestOpenRoute(...)` navigate natively on mobile.
 */
export function routeToMobilePlace(rawRoute: string): MobilePlace | null {
  try {
    const url = new URL(rawRoute, "https://misty.invalid");
    const parts = url.pathname.split("/").filter(Boolean).map(decodeURIComponent);
    if (parts[0] === "invite" && parts[1]) {
      return { kind: "invite", token: parts[1] };
    }
    if (parts[0] !== "spaces" || !parts[1]) return null;
    const spaceId = parts[1];
    const section = parts[2] ?? "home";
    const itemId = parts[3];
    if (section === "home" || section === "chat" || section === "social") {
      const conversationId = url.searchParams.get("conversation") ?? "";
      const messageId = url.searchParams.get("message") ?? undefined;
      const threadId = url.searchParams.get("thread") ?? undefined;
      if (conversationId || messageId || threadId || section === "chat") {
        return { kind: "channel", spaceId, conversationId, messageId, threadId };
      }
      return { kind: "section", spaceId, section: "tasks" };
    }
    if (section === "settings") return { kind: "space-settings", spaceId };
    if (section === "members") return { kind: "space-members", spaceId };
    if (VALID_SECTIONS.has(section)) {
      const normalized = (
        section === "orchestrator" || section === "core"
          ? "ai"
          : section === "hub"
            ? "tasks"
            : section
      ) as MobileSpaceSection;
      return { kind: "section", spaceId, section: normalized, itemId };
    }
    return { kind: "space", spaceId };
  } catch {
    return null;
  }
}

export function mobileLinkPlace(path: string): MobilePlace | null {
  const parts = path.split("/").filter(Boolean);
  if (parts[0] === "invite" && parts[1]) return { kind: "invite", token: parts[1] };
  if (parts[0] === "spaces" && parts[1]) return routeToMobilePlace(`/${path}`);
  if (parts[0] !== "space" || !parts[1]) return null;
  const spaceId = parts[1];
  if (parts[2] !== "c") return parts.length === 2 ? { kind: "space", spaceId } : null;
  const conversationId = parts[3] === "everyone" ? "" : (parts[3] ?? "");
  if (parts[3] === undefined) return null;
  if (parts[4] === "t" && parts[5])
    return { kind: "channel", spaceId, conversationId, threadId: parts[5] };
  return parts.length === 4 ? { kind: "channel", spaceId, conversationId } : null;
}
