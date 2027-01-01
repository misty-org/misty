import { isTabGroupColor, type TabGroupColor } from "@misty-ui/desktop";
import { accountScopeFor, useProfileWindowStore } from "@app/windows";
import { useUserStore } from "@features/account/core";
import {
  browserProfilesReady,
  generateDataStoreIdentifier,
  getBrowserProfiles,
  type NamedBrowserProfile,
} from "@features/browser/settings/browserProfiles";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { pageLabel } from "@features/browser/webviews/pageLabel";
import { create } from "zustand";
import { leaveAgentPages } from "./agentPages";

export interface WebTab {
  id: string;
  url: string;
  title: string;
  name?: string;
  icon?: string;
  group?: string;
  favorite?: string;
  /** Named browser profile id; omitted means the person's default Browser profile. */
  profileId?: string;
  /** Never saved: its pages, history and sign-ins are gone when it closes. */
  private?: boolean;
  usedAt: number;
}

export interface WebTabGroup {
  id: string;
  title: string;
  color: TabGroupColor;
  collapsed?: boolean;
}

export interface ClosedGroup {
  group: WebTabGroup;
  tabs: WebTab[];
}

export interface SavedTabs {
  kept: ClosedGroup[];
  tabs: WebTab[];
  groups: WebTabGroup[];
  active: string | null;
}

export interface SavedSite {
  id: string;
  url: string;
  title: string;
  icon?: string;
}

export interface SavedLibrary {
  store: string;
  favorites: SavedSite[];
  bookmarks: SavedSite[];
}

const maxTabs = 300;
const maxClosed = 40;
const text = (value: unknown, limit: number) =>
  typeof value === "string" ? value.slice(0, limit) : "";
const web = (url: unknown): url is string =>
  typeof url === "string" && url.length <= 8192 && /^https?:\/\//i.test(url);

function siteOf(raw: unknown): SavedSite | null {
  const site = raw as Partial<SavedSite> | null;
  if (!site || typeof site.id !== "string" || !web(site.url)) return null;
  return {
    id: site.id,
    url: site.url,
    title: text(site.title, 300),
    ...(web(site.icon) && { icon: site.icon }),
  };
}

function tabOf(tab: Partial<WebTab> | null): WebTab | null {
  if (!tab || typeof tab.id !== "string" || !web(tab.url)) return null;
  return {
    id: tab.id,
    url: tab.url,
    title: text(tab.title, 300),
    usedAt: typeof tab.usedAt === "number" ? tab.usedAt : 0,
    ...(tab.name && { name: text(tab.name, 160) }),
    ...(web(tab.icon) && { icon: tab.icon }),
    ...(typeof tab.favorite === "string" && { favorite: tab.favorite }),
    ...(typeof tab.profileId === "string" &&
      tab.profileId.trim() && { profileId: text(tab.profileId, 160) }),
    ...(typeof tab.group === "string" && { group: tab.group }),
  };
}

const groupOf = (group: Partial<WebTabGroup> | null): WebTabGroup | null =>
  group && typeof group.id === "string" && isTabGroupColor(group.color)
    ? {
        id: group.id,
        title: text(group.title, 80),
        color: group.color,
        collapsed: group.collapsed === true,
      }
    : null;

const savedTabs = createDeviceSettingMap<SavedTabs>({
  scope: "browser.tabs.v1",
  limit: 40,
  normalize: (raw) => {
    const saved = raw as Partial<SavedTabs> | null;
    if (!saved || !Array.isArray(saved.tabs)) return undefined;
    const groups = (Array.isArray(saved.groups) ? saved.groups : []).flatMap(
      (group) => groupOf(group) ?? [],
    );
    const known = new Set(groups.map((group) => group.id));
    const tabs = saved.tabs.slice(0, maxTabs).flatMap((raw): WebTab[] => {
      const tab = tabOf(raw);
      if (!tab) return [];
      return [tab.group && !known.has(tab.group) ? { ...tab, group: undefined } : tab];
    });
    const kept = (Array.isArray(saved.kept) ? saved.kept : [])
      .slice(0, maxClosed)
      .flatMap((item) => {
        const group = groupOf(item?.group ?? null);
        const own = Array.isArray(item?.tabs) ? item.tabs.flatMap((tab) => tabOf(tab) ?? []) : [];
        return group && own.length
          ? [{ group, tabs: own.map((tab) => ({ ...tab, group: group.id })) }]
          : [];
      });
    const active = tabs.find((tab) => tab.id === saved.active) ?? tabs.at(-1);
    return { tabs, groups, kept, active: active?.id ?? null };
  },
});

const savedLibraries = createDeviceSettingMap<SavedLibrary>({
  scope: "browser.library.v1",
  normalize: (raw) => {
    const saved = raw as Partial<SavedLibrary> | null;
    if (!saved || typeof saved.store !== "string" || !/^[0-9a-f]{64}$/.test(saved.store))
      return undefined;
    const sites = (list: unknown) =>
      Array.isArray(list) ? list.flatMap((site) => siteOf(site) ?? []) : [];
    return {
      store: saved.store,
      favorites: sites(saved.favorites),
      bookmarks: sites(saved.bookmarks),
    };
  },
});

const noTabs: SavedTabs = { tabs: [], groups: [], active: null, kept: [] };

interface BrowserState extends SavedTabs {
  owner: string;
  person: string;
  closed: { tab: WebTab; index: number }[];
}

export const useBrowserTabs = create<BrowserState>(() => ({
  ...noTabs,
  owner: "",
  person: "",
  closed: [],
}));

const get = useBrowserTabs.getState;

function save(next: Partial<SavedTabs>) {
  const { owner } = get();
  if (!owner) return;
  useBrowserTabs.setState(next);
  const { tabs, groups, active, kept } = get();
  const open = tabs.filter((tab) => !tab.private);
  savedTabs.set(owner, {
    tabs: open,
    groups: withoutEmptyGroups(open, groups),
    active: open.some((tab) => tab.id === active) ? active : null,
    kept,
  });
}

let privateTabs = "";
/** What the open private tabs share, so a sign-in in one works in the next. */
export const privateTabsId = () => (privateTabs ||= crypto.randomUUID());

/** Follow the signed-in person and this window. Tabs of one never show in another. */
export function useBrowserOwner(): string {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  return account ? JSON.stringify([accountScopeFor(account), profile, windowId]) : "";
}

function libraryOf(person: string): SavedLibrary {
  const known = savedLibraries.get(person);
  if (known) return known;
  const library = { store: generateDataStoreIdentifier(), favorites: [], bookmarks: [] };
  savedLibraries.set(person, library);
  return library;
}

/** The signed-in person's own profile in the Browser, whether or not they opened it yet. */
export function personStore(): string {
  const { me, accountId } = useUserStore.getState();
  const account = me?.id || accountId;
  if (!account) return "";
  const profile = useProfileWindowStore.getState().profile.id;
  return libraryOf(JSON.stringify([accountScopeFor(account), profile])).store;
}

export const browserSettingsReady = () =>
  Promise.all([savedTabs.ready(), savedLibraries.ready(), browserProfilesReady()]);

/** Follow the signed-in person and this window. Tabs of one never show in another. */
export function openBrowserFor(owner: string) {
  if (get().owner === owner) return;
  const [account, profile] = owner ? (JSON.parse(owner) as string[]) : [];
  const person = owner ? JSON.stringify([account, profile]) : "";
  if (person) libraryOf(person);
  leaveAgentPages();
  useBrowserTabs.setState({
    ...(owner ? (savedTabs.get(owner) ?? noTabs) : noTabs),
    owner,
    person,
    closed: [],
  });
}

export const browserStore = () => savedLibraries.get(get().person)?.store ?? "";

/** Resolves a tab's named browser profile, or `undefined` for the default or private profile. */
export function tabProfile(tab?: WebTab): NamedBrowserProfile | undefined {
  if (!tab || tab.private || !tab.profileId) return undefined;
  const person = get().person;
  if (!person) return undefined;
  return getBrowserProfiles(person).find((profile) => profile.id === tab.profileId);
}

/** The persistent CEF profile store a tab opens in (falls back to the person's default store). */
export const tabStore = (tab?: WebTab): string =>
  tabProfile(tab)?.dataStoreIdentifier ?? browserStore();

const noSites: SavedSite[] = [];
export function useBrowserLibrary() {
  const person = useBrowserTabs((state) => state.person);
  const library = savedLibraries.useEntry(person || undefined);
  return {
    favorites: library?.favorites ?? noSites,
    bookmarks: library?.bookmarks ?? noSites,
  };
}

export function changeLibrary(change: (library: SavedLibrary) => SavedLibrary) {
  savedLibraries.set(get().person, (library) => library && change(library));
}

// Two tabs used in the same millisecond still have an order.
const nextUse = () => Math.max(Date.now(), ...get().tabs.map((tab) => tab.usedAt + 1));

export const webTab = (id: string | null) => get().tabs.find((tab) => tab.id === id);
/** What the person named the tab, or its page's title. */
export const tabName = (tab: WebTab) => tab.name || pageLabel(tab.url, tab.title);

export function updateTab(id: string, change: Partial<WebTab>) {
  const current = webTab(id);
  if (!current) return;
  const keys = Object.keys(change) as (keyof WebTab)[];
  if (keys.every((key) => current[key] === change[key])) return;
  save({ tabs: get().tabs.map((tab) => (tab.id === id ? { ...tab, ...change } : tab)) });
}

export function showTab(id: string) {
  const { tabs, groups } = get();
  const tab = tabs.find((item) => item.id === id);
  if (!tab) return;
  leaveAgentPages();
  save({
    active: id,
    tabs: tabs.map((item) => (item.id === id ? { ...item, usedAt: nextUse() } : item)),
    groups: groups.map((group) =>
      group.id === tab.group && group.collapsed ? { ...group, collapsed: false } : group,
    ),
  });
}

export function addTab(
  url: string,
  options: {
    after?: string;
    group?: string;
    background?: boolean;
    favorite?: string;
    title?: string;
    icon?: string;
    profileId?: string;
    private?: boolean;
  } = {},
): string {
  const { tabs, active } = get();
  const opener = options.after ? tabs.find((tab) => tab.id === options.after) : undefined;
  const hidden = options.private ?? opener?.private;
  const profileId = hidden ? undefined : (options.profileId ?? opener?.profileId);
  if (hidden && !tabs.some((tab) => tab.private)) privateTabs = "";
  const tab: WebTab = {
    id: `web-${crypto.randomUUID()}`,
    url,
    title: options.title ?? "",
    usedAt: nextUse(),
    ...(options.icon && { icon: options.icon }),
    ...(options.favorite && { favorite: options.favorite }),
    ...(profileId && { profileId }),
    ...(hidden && { private: true }),
    ...((options.group ?? opener?.group) && { group: options.group ?? opener?.group }),
  };
  const next = [...tabs];
  if (opener) next.splice(tabs.indexOf(opener) + 1, 0, tab);
  else if (options.group) {
    const last = tabs.findLastIndex((item) => item.group === options.group);
    next.splice(last + 1 || next.length, 0, tab);
  } else next.push(tab);
  if (!options.background) leaveAgentPages();
  save({ tabs: next.slice(0, maxTabs), active: options.background ? active : tab.id });
  return tab.id;
}

function withoutEmptyGroups(tabs: WebTab[], groups: WebTabGroup[]) {
  const used = new Set(tabs.map((tab) => tab.group));
  return groups.filter((group) => used.has(group.id));
}

export function removeTab(id: string) {
  const { tabs, groups, active, closed } = get();
  const index = tabs.findIndex((tab) => tab.id === id);
  if (index < 0) return;
  const tab = tabs[index]!;
  const rest = tabs.filter((item) => item.id !== id);
  const recent = [...rest].sort((a, b) => b.usedAt - a.usedAt)[0];
  save({
    tabs: rest,
    groups: withoutEmptyGroups(rest, groups),
    active: active === id ? (recent?.id ?? null) : active,
  });
  if (!tab.private)
    useBrowserTabs.setState({ closed: [{ tab, index }, ...closed].slice(0, maxClosed) });
}

export function reopenTab(at = 0): string | null {
  const { closed, tabs, groups } = get();
  const last = closed[at];
  if (!last) return null;
  const rest = closed.filter((item) => item !== last);
  const next = [...tabs];
  const group = groups.some((item) => item.id === last.tab.group) ? last.tab.group : undefined;
  next.splice(last.index, 0, { ...last.tab, group, usedAt: nextUse() });
  leaveAgentPages();
  save({ tabs: next, active: last.tab.id });
  useBrowserTabs.setState({ closed: rest });
  return last.tab.id;
}

export function moveTab(id: string, place: { before: string | null; group?: string }) {
  const { tabs, groups } = get();
  const tab = tabs.find((item) => item.id === id);
  if (!tab) return;
  const moved: WebTab = {
    ...tab,
    group: place.group,
  };
  const next = tabs.filter((item) => item.id !== id);
  const at = next.findIndex((item) => item.id === place.before);
  next.splice(at < 0 ? next.length : at, 0, moved);
  save({ tabs: next, groups: withoutEmptyGroups(next, groups) });
}

/** Moves a group's tabs together, to just before `before` or to the end. */
export function moveGroup(id: string, before: string | null) {
  const { tabs } = get();
  const own = tabs.filter((tab) => tab.group === id);
  const rest = tabs.filter((tab) => tab.group !== id);
  const at = rest.findIndex((tab) => tab.id === before);
  rest.splice(at < 0 ? rest.length : at, 0, ...own);
  save({ tabs: rest });
}

export function groupTab(id: string, group: string | null): string | null {
  const { tabs, groups } = get();
  let target = group;
  if (target === "new") {
    target = `group-${crypto.randomUUID()}`;
    useBrowserTabs.setState({
      groups: [...groups, { id: target, title: "New group", color: "blue" }],
    });
  }
  const others = tabs.filter((tab) => tab.id !== id);
  const last = target ? others.findLastIndex((tab) => tab.group === target) : -1;
  const own = tabs.findIndex((tab) => tab.id === id);
  // Leaving a group from its middle lands after it, so the group stays in one piece.
  const leaving = target ? undefined : tabs[own]?.group;
  const end = leaving ? others.findLastIndex((tab) => tab.group === leaving) : -1;
  const at = last >= 0 ? last + 1 : end >= 0 ? end + 1 : own;
  moveTab(id, {
    before: others[at]?.id ?? null,
    group: target ?? undefined,
  });
  return target;
}

export function updateGroup(id: string, change: Partial<Omit<WebTabGroup, "id">>) {
  save({
    groups: get().groups.map((group) => (group.id === id ? { ...group, ...change } : group)),
  });
}

export function ungroup(id: string) {
  const { tabs, groups } = get();
  save({
    tabs: tabs.map((tab) => (tab.group === id ? { ...tab, group: undefined } : tab)),
    groups: groups.filter((group) => group.id !== id),
  });
}

/** Closes a group's tabs. A kept group can be opened again later. */
export function closeGroup(id: string, keep: boolean) {
  const { tabs, groups, active, kept } = get();
  const group = groups.find((item) => item.id === id);
  if (!group) return;
  const own = tabs.filter((tab) => tab.group === id);
  const lasting = own.filter((tab) => !tab.private);
  const rest = tabs.filter((tab) => tab.group !== id);
  const recent = [...rest].sort((a, b) => b.usedAt - a.usedAt)[0];
  save({
    tabs: rest,
    groups: groups.filter((item) => item.id !== id),
    active: own.some((tab) => tab.id === active) ? (recent?.id ?? null) : active,
    kept: keep && lasting.length ? [{ group, tabs: lasting }, ...kept].slice(0, maxClosed) : kept,
  });
}

export function reopenGroup(id: string) {
  const { tabs, groups, kept } = get();
  const found = kept.find((item) => item.group.id === id);
  if (!found) return;
  leaveAgentPages();
  save({
    tabs: [...tabs, ...found.tabs].slice(0, maxTabs),
    groups: [...groups, { ...found.group, collapsed: false }],
    active: found.tabs[0]?.id ?? null,
    kept: kept.filter((item) => item !== found),
  });
}

export function neighborTab(direction: 1 | -1): string | null {
  const { tabs, active } = get();
  if (!tabs.length) return null;
  const at = tabs.findIndex((tab) => tab.id === active);
  return tabs[(at + direction + tabs.length) % tabs.length]!.id;
}
