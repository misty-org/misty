import JSZip from "jszip";

export interface ParsedSocialMessage {
  externalId: string;
  authorName: string;
  text: string;
  timestamp: string;
  threadParentId?: string;
  attachments: string[];
}

export interface ParsedSocialChannel {
  id: string;
  name: string;
  topic?: string;
  isPrivate: boolean;
  messages: ParsedSocialMessage[];
}

export interface ParsedSocialExport {
  source: "slack" | "discord";
  channels: ParsedSocialChannel[];
  skippedDms: number;
}

function slackTsToIso(ts: string | undefined): string {
  const num = Number(ts);
  if (!Number.isFinite(num) || num <= 0) return new Date().toISOString();
  return new Date(Math.floor(num * 1000)).toISOString();
}

function resolveSlackMentions(text: string, users: ReadonlyMap<string, string>): string {
  return text.replace(/<@([A-Z0-9]+)(?:\|([^>]+))?>/g, (_, uid: string, label?: string) => {
    const name = label || users.get(uid) || uid;
    return `@${name}`;
  });
}

/**
 * Parses a Slack workspace `.zip` export (channels.json, users.json, <channel>/*.json).
 * Skips DMs (`dms.json`, `mpims.json`) by default and preserves original timestamps, thread roots,
 * attachment names, and external author display names without creating user accounts.
 */
export async function parseSlackZipExport(
  zipData: ArrayBuffer | Uint8Array | Blob,
): Promise<ParsedSocialExport> {
  const zip = await JSZip.loadAsync(zipData);

  const users = new Map<string, string>();
  const usersFile = zip.file("users.json");
  if (usersFile) {
    try {
      const list = JSON.parse(await usersFile.async("string")) as Record<string, unknown>[];
      for (const u of Array.isArray(list) ? list : []) {
        const id = String(u.id ?? "");
        const profile = (u.profile ?? {}) as Record<string, unknown>;
        const name = String(
          profile.display_name || profile.real_name || u.real_name || u.name || id,
        ).trim();
        if (id && name) users.set(id, name);
      }
    } catch {
      // Ignore malformed users.json gracefully.
    }
  }

  let skippedDms = 0;
  for (const dmFile of ["dms.json", "mpims.json"]) {
    const f = zip.file(dmFile);
    if (f) {
      try {
        const list = JSON.parse(await f.async("string")) as unknown[];
        if (Array.isArray(list)) skippedDms += list.length;
      } catch {
        // ignore
      }
    }
  }

  const channelMeta = new Map<
    string,
    { id: string; name: string; topic?: string; isPrivate: boolean }
  >();
  const channelsFile = zip.file("channels.json");
  if (channelsFile) {
    const list = JSON.parse(await channelsFile.async("string")) as Record<string, unknown>[];
    for (const ch of Array.isArray(list) ? list : []) {
      const name = String(ch.name ?? "").trim();
      if (!name || ch.is_archived === true) continue;
      const topic = (ch.topic as { value?: string } | undefined)?.value?.trim();
      channelMeta.set(name, {
        id: String(ch.id ?? name),
        name,
        topic: topic || undefined,
        isPrivate: ch.is_private === true,
      });
    }
  }

  const filesByChannel = new Map<string, string[]>();
  zip.forEach((relativePath, entry) => {
    if (entry.dir || !relativePath.endsWith(".json")) return;
    const parts = relativePath.split("/").filter(Boolean);
    if (parts.length !== 2) return;
    const [folder] = parts;
    if (!folder || folder.startsWith("__MACOSX")) return;
    if (channelMeta.size > 0 && !channelMeta.has(folder)) return;
    filesByChannel.set(folder, [...(filesByChannel.get(folder) ?? []), relativePath]);
  });

  const channels: ParsedSocialChannel[] = [];
  for (const [folder, jsonPaths] of filesByChannel.entries()) {
    jsonPaths.sort();
    const meta = channelMeta.get(folder) ?? {
      id: folder,
      name: folder,
      isPrivate: false,
    };
    const messages: ParsedSocialMessage[] = [];
    for (const path of jsonPaths) {
      const entry = zip.file(path);
      if (!entry) continue;
      let arr: Record<string, unknown>[] = [];
      try {
        const parsed = JSON.parse(await entry.async("string"));
        if (Array.isArray(parsed)) arr = parsed as Record<string, unknown>[];
      } catch {
        continue;
      }
      for (const msg of arr) {
        if (
          msg.type !== "message" ||
          msg.subtype === "channel_join" ||
          msg.subtype === "channel_leave"
        ) {
          continue;
        }
        const ts = typeof msg.ts === "string" ? msg.ts : "";
        const threadTs = typeof msg.thread_ts === "string" ? msg.thread_ts : undefined;
        const rawText = typeof msg.text === "string" ? msg.text : "";
        const text = resolveSlackMentions(rawText, users).trim();
        const files = Array.isArray(msg.files) ? (msg.files as Record<string, unknown>[]) : [];
        const attachments = files
          .map((f) => String(f.name ?? f.title ?? "").trim())
          .filter(Boolean);
        if (!text && attachments.length === 0) continue;
        const userId = typeof msg.user === "string" ? msg.user : "";
        const authorName =
          users.get(userId) ||
          String(
            (msg.user_profile as { display_name?: string; real_name?: string } | undefined)
              ?.display_name ?? "",
          ) ||
          String(msg.username ?? "") ||
          "Slack member";
        messages.push({
          externalId: ts || `slack_${messages.length + 1}`,
          authorName,
          text,
          timestamp: slackTsToIso(ts),
          threadParentId: threadTs && threadTs !== ts ? threadTs : undefined,
          attachments,
        });
      }
    }
    messages.sort((a, b) => a.timestamp.localeCompare(b.timestamp));
    channels.push({ ...meta, messages });
  }

  return { source: "slack", channels, skippedDms };
}

function parseSingleDiscordJson(raw: Record<string, unknown>): {
  channel?: ParsedSocialChannel;
  skippedDm: boolean;
} {
  const ch = (raw.channel ?? {}) as Record<string, unknown>;
  const chType = String(ch.type ?? "").toLowerCase();
  if (chType.includes("direct")) {
    return { skippedDm: true };
  }
  const name = String(ch.name ?? "imported-channel").trim() || "imported-channel";
  const rawMsgs = Array.isArray(raw.messages) ? (raw.messages as Record<string, unknown>[]) : [];
  const messages: ParsedSocialMessage[] = [];
  for (const m of rawMsgs) {
    const authorObj = (m.author ?? {}) as Record<string, unknown>;
    const authorName = String(authorObj.nickname || authorObj.name || "Discord member").trim();
    const text = String(m.content ?? "").trim();
    const atts = Array.isArray(m.attachments)
      ? (m.attachments as Record<string, unknown>[])
          .map((a) => String(a.fileName ?? a.url ?? "").trim())
          .filter(Boolean)
      : [];
    if (!text && atts.length === 0) continue;
    const refId = (m.reference as { messageId?: string } | undefined)?.messageId;
    messages.push({
      externalId: String(m.id ?? `discord_${messages.length + 1}`),
      authorName,
      text,
      timestamp: typeof m.timestamp === "string" ? m.timestamp : new Date().toISOString(),
      threadParentId: refId || undefined,
      attachments: atts,
    });
  }
  messages.sort((a, b) => a.timestamp.localeCompare(b.timestamp));
  return {
    skippedDm: false,
    channel: {
      id: String(ch.id ?? name),
      name,
      topic: typeof ch.topic === "string" ? ch.topic : undefined,
      isPrivate: false,
      messages,
    },
  };
}

/** Parses a DiscordChatExporter JSON file or ZIP archive of channel JSON files (skipping DMs). */
export async function parseDiscordExport(
  fileName: string,
  data: ArrayBuffer | Uint8Array | Blob | string,
): Promise<ParsedSocialExport> {
  const channels: ParsedSocialChannel[] = [];
  let skippedDms = 0;

  if (typeof data === "string" || fileName.toLowerCase().endsWith(".json")) {
    const text = typeof data === "string" ? data : await new Blob([data as BlobPart]).text();
    const parsed = JSON.parse(text) as Record<string, unknown>;
    const one = parseSingleDiscordJson(parsed);
    if (one.skippedDm) skippedDms++;
    if (one.channel) channels.push(one.channel);
    return { source: "discord", channels, skippedDms };
  }

  const zip = await JSZip.loadAsync(data);
  const paths: string[] = [];
  zip.forEach((rel, entry) => {
    if (!entry.dir && rel.toLowerCase().endsWith(".json") && !rel.startsWith("__MACOSX/")) {
      paths.push(rel);
    }
  });
  paths.sort();
  for (const p of paths) {
    const entry = zip.file(p);
    if (!entry) continue;
    try {
      const parsed = JSON.parse(await entry.async("string")) as Record<string, unknown>;
      const one = parseSingleDiscordJson(parsed);
      if (one.skippedDm) skippedDms++;
      if (one.channel) channels.push(one.channel);
    } catch {
      continue;
    }
  }
  return { source: "discord", channels, skippedDms };
}
