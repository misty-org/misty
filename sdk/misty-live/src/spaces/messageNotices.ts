/** Which Space messages notify a person: the ones aimed at them, all of them, or none. */
export type SpaceNotices = "mentions" | "all" | "off";

export const spaceNoticeChoices: { value: SpaceNotices; label: string }[] = [
  { value: "mentions", label: "Mentions" },
  { value: "all", label: "All" },
  { value: "off", label: "Off" },
];

export interface NoticeOverride {
  level?: SpaceNotices;
  muted_until?: string | null;
  muted_forever?: boolean;
}

export interface QuietHoursConfig {
  enabled: boolean;
  start: string;
  end: string;
  tz?: string;
}

export interface AccountNotificationPrefsDTO {
  default_level: SpaceNotices;
  overrides: Record<string, NoticeOverride>;
  quiet_hours_enabled: boolean;
  quiet_hours_start: string;
  quiet_hours_end: string;
  quiet_hours_tz: string;
  updated_at?: string;
}

/** Names one chat in a list of what is muted. A Space's own chat has no conversation. */
export const chatMuteId = (spaceId: string, conversationId = "") =>
  `${spaceId}/${conversationId || "everyone"}`;

export const spaceNoticeKey = (spaceId: string) => `space:${spaceId}`;
export const channelNoticeKey = (spaceId: string, conversationId = "") =>
  `channel:${chatMuteId(spaceId, conversationId)}`;
export const categoryNoticeKey = (spaceId: string, categoryId: string) =>
  `category:${spaceId}/${categoryId}`;
export const sectionNoticeKey = (spaceId: string, sectionId: string) =>
  `section:${spaceId}/${sectionId}`;

export function isOverrideMuted(override: NoticeOverride | undefined, nowMs = Date.now()): boolean {
  if (!override) return false;
  if (override.muted_forever) return true;
  if (override.muted_until) {
    const ms = Date.parse(override.muted_until);
    if (!Number.isNaN(ms) && ms > nowMs) return true;
  }
  return false;
}

export function isQuietHoursActive(
  quietHours: QuietHoursConfig | undefined,
  now = new Date(),
): boolean {
  if (!quietHours?.enabled) return false;
  const parse = (hhmm: string, fallback: number) => {
    const match = /^([01]\d|2[0-3]):([0-5]\d)$/.exec(hhmm.trim());
    return match ? Number(match[1]) * 60 + Number(match[2]) : fallback;
  };
  const start = parse(quietHours.start, 22 * 60);
  const end = parse(quietHours.end, 8 * 60);
  if (start === end) return false;
  const cur = now.getHours() * 60 + now.getMinutes();
  return start < end ? cur >= start && cur < end : cur >= start || cur < end;
}

/** A muted Space, category, section or channel mutes chats inside it. */
export function noticesMuted(
  prefs: { muted: readonly string[]; overrides?: Record<string, NoticeOverride> },
  spaceId: string,
  conversationId?: string,
  options?: { categoryId?: string | null; sectionId?: string | null; nowMs?: number },
): boolean {
  const nowMs = options?.nowMs ?? Date.now();
  const overrides = prefs.overrides;
  if (prefs.muted.includes(spaceId) || isOverrideMuted(overrides?.[spaceNoticeKey(spaceId)], nowMs))
    return true;
  if (
    options?.categoryId &&
    isOverrideMuted(overrides?.[categoryNoticeKey(spaceId, options.categoryId)], nowMs)
  )
    return true;
  if (
    options?.sectionId &&
    isOverrideMuted(overrides?.[sectionNoticeKey(spaceId, options.sectionId)], nowMs)
  )
    return true;
  if (conversationId !== undefined) {
    const legacyId = chatMuteId(spaceId, conversationId);
    if (
      prefs.muted.includes(legacyId) ||
      isOverrideMuted(overrides?.[channelNoticeKey(spaceId, conversationId)], nowMs)
    )
      return true;
  }
  return false;
}

/** Resolves the effective notification level (channel -> category/section -> Space -> default). */
export function effectiveNoticeLevel(
  prefs: { spaces: SpaceNotices; overrides?: Record<string, NoticeOverride> },
  target: {
    spaceId: string;
    conversationId?: string;
    categoryId?: string | null;
    sectionId?: string | null;
  },
): SpaceNotices {
  const overrides = prefs.overrides;
  if (target.conversationId !== undefined) {
    const ch = overrides?.[channelNoticeKey(target.spaceId, target.conversationId)]?.level;
    if (ch) return ch;
  }
  if (target.sectionId) {
    const sec = overrides?.[sectionNoticeKey(target.spaceId, target.sectionId)]?.level;
    if (sec) return sec;
  }
  if (target.categoryId) {
    const cat = overrides?.[categoryNoticeKey(target.spaceId, target.categoryId)]?.level;
    if (cat) return cat;
  }
  const sp = overrides?.[spaceNoticeKey(target.spaceId)]?.level;
  if (sp) return sp;
  return prefs.spaces;
}

/** `muted` with one Space or chat added or taken out. */
export const withMuted = (muted: readonly string[], id: string, on: boolean): string[] => [
  ...muted.filter((each) => each !== id),
  ...(on ? [id] : []),
];

/** Extracts `@silent` prefix if present at the start of a message draft. */
export function parseSilentMessageText(raw: string): { silent: boolean; text: string } {
  const trimmedStart = raw.replace(/^[ \t]+/, "");
  if (!trimmedStart.startsWith("@silent")) return { silent: false, text: raw };
  const after = trimmedStart.slice("@silent".length);
  if (after !== "" && !/^[ \t\n]/.test(after)) return { silent: false, text: raw };
  return { silent: true, text: after.replace(/^[ \t]+/, "") };
}
