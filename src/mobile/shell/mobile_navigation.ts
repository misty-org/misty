import { create } from "zustand";

export type MobileTab = "work" | "tasks" | "spaces" | "search" | "you";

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
  | { kind: "work" }
  | { kind: "bot"; botId: string; hostId?: string; serverId?: string }
  | { kind: "workspace"; workspaceId: string; hostId?: string; serverId?: string }
  | { kind: "spaces" }
  | { kind: "direct"; id: string }
  | { kind: "space"; spaceId: string }
  | {
      kind: "channel";
      spaceId: string;
      conversationId: string;
      messageId?: string;
      threadId?: string;
    }
  | {
      kind: "section";
      spaceId: string;
      section: MobileSpaceSection;
      itemId?: string;
      taskSearch?: string;
    }
  | { kind: "space-settings"; spaceId: string }
  | { kind: "space-members"; spaceId: string }
  | { kind: "person"; spaceId: string; userId: string }
  | { kind: "invite"; token: string };

export type MobileOpening = { place: MobilePlace; push: boolean; nonce: number };

function tabForPlace(place: MobilePlace): MobileTab {
  if (place.kind === "work" || place.kind === "bot" || place.kind === "workspace") return "work";
  if (place.kind === "section" && place.section === "tasks") return "tasks";
  return "spaces";
}

export const useMobileNavigation = create<{
  tab: MobileTab;
  searchOpen: boolean;
  dismissSearch(): void;
  activeSpaceId: string;
  opening: MobileOpening | null;
  setTab(tab: MobileTab): void;
  setActiveSpace(spaceId: string, navigate?: boolean): void;
  open(place: MobilePlace, push?: boolean): void;
  reset(): void;
}>((set, get) => ({
  tab: "work",
  searchOpen: false,
  dismissSearch: () => set({ searchOpen: false }),
  activeSpaceId: "",
  opening: null,
  setTab: (tab) => set(tab === "search" ? { searchOpen: true } : { tab, searchOpen: false }),
  setActiveSpace: (spaceId, navigate = true) =>
    set(
      navigate
        ? { tab: "spaces", activeSpaceId: spaceId, searchOpen: false }
        : { activeSpaceId: spaceId },
    ),
  open: (place, push = false) =>
    set((state) => ({
      searchOpen: false,
      tab: tabForPlace(place),
      activeSpaceId: "spaceId" in place && place.spaceId ? place.spaceId : state.activeSpaceId,
      opening: { place, push, nonce: (get().opening?.nonce ?? 0) + 1 },
    })),
  reset: () => set({ tab: "work", searchOpen: false, activeSpaceId: "", opening: null }),
}));

export function openMobilePlace(place: MobilePlace, push = false) {
  useMobileNavigation.getState().open(place, push);
}

export function placeKey(place: MobilePlace): string {
  if (place.kind === "work") return "work";
  if (place.kind === "bot") return `bot:${place.botId}`;
  if (place.kind === "workspace") return `workspace:${place.workspaceId}`;
  if (place.kind === "spaces") return "spaces";
  if (place.kind === "direct") return "direct:" + place.id;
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
  if (place.kind === "work") return [{ kind: "work" }];
  if (place.kind === "bot" || place.kind === "workspace") return [{ kind: "work" }, place];
  const spaces: MobilePlace = { kind: "spaces" };
  if (place.kind === "spaces") return [spaces];
  if (
    place.kind === "invite" ||
    place.kind === "direct" ||
    place.kind === "channel" ||
    (place.kind === "section" && place.section === "voice")
  )
    return [spaces, place];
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

function nonEmptyParam(value: string | null): string | undefined {
  const trimmed = value?.trim();
  return trimmed ? trimmed : undefined;
}

function scopedParams(url: URL): { hostId?: string; serverId?: string } {
  const hostId = nonEmptyParam(url.searchParams.get("host") ?? url.searchParams.get("hostId"));
  const serverId = nonEmptyParam(
    url.searchParams.get("server") ?? url.searchParams.get("serverId"),
  );
  return {
    ...(hostId ? { hostId } : {}),
    ...(serverId ? { serverId } : {}),
  };
}

/**
 * Translates any desktop app route (e.g. `/work?bot=...`, `/work/workspaces/:id`,
 * `/spaces/:id/tasks`, `/spaces/:id/docs/:docId`, `/spaces/:id/chat?conversation=...`,
 * `/invite/:token`) into a `MobilePlace` so existing components calling `requestOpenRoute(...)`
 * navigate natively on mobile.
 */
export function routeToMobilePlace(rawRoute: string): MobilePlace | null {
  try {
    const url = new URL(rawRoute, "https://misty.invalid");
    const parts = url.pathname.split("/").filter(Boolean).map(decodeURIComponent);
    if (parts[0] === "work") {
      const scope = scopedParams(url);
      if (parts[1] === "bots") {
        const botId = nonEmptyParam(parts[2] ?? null);
        return botId ? { kind: "bot", botId, ...scope } : null;
      }
      if (parts[1] === "workspaces") {
        const workspaceId = nonEmptyParam(parts[2] ?? null);
        return workspaceId ? { kind: "workspace", workspaceId, ...scope } : null;
      }
      if (parts.length === 1) {
        const botId = nonEmptyParam(url.searchParams.get("bot"));
        if (botId) return { kind: "bot", botId, ...scope };
        const workspaceId = nonEmptyParam(url.searchParams.get("workspace"));
        if (workspaceId) return { kind: "workspace", workspaceId, ...scope };
        return { kind: "work" };
      }
      return null;
    }
    if (parts[0] === "chats")
      return parts[1] ? { kind: "direct", id: parts[1] } : { kind: "spaces" };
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
      if (conversationId || messageId || threadId || section === "chat" || section === "social") {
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
      if (normalized === "tasks" && url.search)
        return { kind: "section", spaceId, section: normalized, itemId, taskSearch: url.search };
      return { kind: "section", spaceId, section: normalized, itemId };
    }
    return { kind: "space", spaceId };
  } catch {
    return null;
  }
}

export function mobileLinkPlace(path: string): MobilePlace | null {
  try {
    const url = new URL(`/${path.replace(/^\/+/, "")}`, "https://misty.invalid");
    const parts = url.pathname.split("/").filter(Boolean).map(decodeURIComponent);
    if (parts[0] === "bot") {
      const botId = nonEmptyParam(parts[1] ?? null);
      if (!botId || parts.length !== 2) return null;
      return { kind: "bot", botId, ...scopedParams(url) };
    }
    if (parts[0] === "workspace") {
      const workspaceId = nonEmptyParam(parts[1] ?? null);
      if (!workspaceId || parts.length !== 2) return null;
      return { kind: "workspace", workspaceId, ...scopedParams(url) };
    }
    if (parts[0] === "work") return routeToMobilePlace(`/${path.replace(/^\/+/, "")}`);
    if (parts[0] === "invite" && parts[1]) return { kind: "invite", token: parts[1] };
    if (parts[0] === "chats") return routeToMobilePlace("/" + path.replace(/^\/+/, ""));
    if (parts[0] === "spaces" && parts[1]) return routeToMobilePlace(`/${path.replace(/^\/+/, "")}`);
    if (parts[0] !== "space" || !parts[1]) return null;
    const spaceId = parts[1];
    if (parts[2] !== "c") return parts.length === 2 ? { kind: "space", spaceId } : null;
    const conversationId = parts[3] === "everyone" ? "" : (parts[3] ?? "");
    if (parts[3] === undefined) return null;
    if (parts[4] === "t" && parts[5])
      return { kind: "channel", spaceId, conversationId, threadId: parts[5] };
    return parts.length === 4 ? { kind: "channel", spaceId, conversationId } : null;
  } catch {
    return null;
  }
}
