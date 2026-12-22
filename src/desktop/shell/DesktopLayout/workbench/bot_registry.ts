import { computerDevicesOf, useSessionsStore } from "@/features/account";

type AccountDeviceRow = Parameters<typeof computerDevicesOf>[0][number];
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";

export type RemoteBotHostId = `device:${string}` | `ssh:${string}`;

export interface RemoteBotEntry {
  id: string;
  name: string;
  hostId: RemoteBotHostId;
  hostLabel: string;
  folder: string;
  engine?: string;
  createdAt: number;
  lastOpenedAt: number;
}

export interface AddRemoteBotInput {
  name: string;
  hostId: string;
  hostLabel: string;
  folder?: string;
  engine?: string;
}

const LOOPBACK_HOSTS = new Set(["local", "localhost", "127.0.0.1", "::1", "0.0.0.0"]);
const EMPTY_BOTS: RemoteBotEntry[] = [];

export function isLoopbackSshHost(targetOrName: string): boolean {
  const trimmed = targetOrName.trim();
  if (!trimmed) return true;
  const hostPart = trimmed.includes("@") ? (trimmed.split("@").pop() ?? "") : trimmed;
  const normalized = hostPart.replace(/^\[|\]$/g, "").toLowerCase();
  return LOOPBACK_HOSTS.has(normalized);
}

export function isValidRemoteBotHostId(
  raw: unknown,
  currentDeviceId?: string | null,
): raw is RemoteBotHostId {
  if (typeof raw !== "string") return false;
  if (raw.startsWith("device:")) {
    const deviceId = raw.slice(7).trim();
    if (!deviceId || /\s/.test(deviceId)) return false;
    if (currentDeviceId && deviceId === currentDeviceId) return false;
    return true;
  }
  if (raw.startsWith("ssh:")) {
    const name = raw.slice(4).trim();
    if (!name || /\s/.test(name)) return false;
    return !isLoopbackSshHost(name);
  }
  return false;
}

export function filterRemoteBotDevices(
  devices: readonly AccountDeviceRow[],
  currentDeviceId?: string | null,
): AccountDeviceRow[] {
  return computerDevicesOf([...devices]).filter(
    (device) => !currentDeviceId || device.id !== currentDeviceId,
  );
}

export function useCurrentDeviceId(): string | null {
  return useSessionsStore((state) => state.sessions?.find((row) => row.current)?.device_id ?? null);
}

function normalizeRemoteBots(raw: unknown): RemoteBotEntry[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const seen = new Set<string>();
  const out: RemoteBotEntry[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const candidate = item as Partial<RemoteBotEntry>;
    const id = typeof candidate.id === "string" ? candidate.id.trim() : "";
    const name = typeof candidate.name === "string" ? candidate.name.trim().slice(0, 80) : "";
    if (!id || seen.has(id) || !name) continue;
    if (!isValidRemoteBotHostId(candidate.hostId)) continue;
    seen.add(id);
    const hostLabel =
      typeof candidate.hostLabel === "string" && candidate.hostLabel.trim()
        ? candidate.hostLabel.trim().slice(0, 80)
        : candidate.hostId.replace(/^(?:device|ssh):/, "");
    const folder =
      typeof candidate.folder === "string" && candidate.folder.trim()
        ? candidate.folder.trim()
        : "~";
    const engine =
      typeof candidate.engine === "string" && candidate.engine.trim()
        ? candidate.engine.trim()
        : undefined;
    const createdAt =
      typeof candidate.createdAt === "number" && Number.isFinite(candidate.createdAt)
        ? candidate.createdAt
        : Date.now();
    const lastOpenedAt =
      typeof candidate.lastOpenedAt === "number" && Number.isFinite(candidate.lastOpenedAt)
        ? candidate.lastOpenedAt
        : createdAt;
    out.push({
      id,
      name,
      hostId: candidate.hostId,
      hostLabel,
      folder,
      ...(engine ? { engine } : {}),
      createdAt,
      lastOpenedAt,
    });
  }
  return out;
}

const remoteBotStorage = createDeviceSettingMap<RemoteBotEntry[]>({
  scope: "shell.remote-bots.v1",
  normalize: normalizeRemoteBots,
});

export function useRemoteBots(scope: string | undefined): RemoteBotEntry[] {
  return remoteBotStorage.useEntry(scope) ?? EMPTY_BOTS;
}

export function getRemoteBots(scope: string): RemoteBotEntry[] {
  return remoteBotStorage.get(scope) ?? EMPTY_BOTS;
}

export function replaceRemoteBots(scope: string, bots: RemoteBotEntry[]): void {
  remoteBotStorage.set(scope, bots);
}

export function subscribeRemoteBots(listener: () => void): () => void {
  return remoteBotStorage.subscribe(listener);
}

export function addRemoteBot(
  scope: string,
  input: AddRemoteBotInput,
  currentDeviceId?: string | null,
): RemoteBotEntry {
  const name = input.name.trim().slice(0, 80);
  if (!name) throw new Error("Enter a name for this bot.");
  if (!isValidRemoteBotHostId(input.hostId, currentDeviceId)) {
    throw new Error("Bots must run on a separate remote host, never this device.");
  }
  const folder = input.folder?.trim() || "~";
  const now = Date.now();
  const id =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? `bot-${crypto.randomUUID()}`
      : `bot-${now}-${Math.random().toString(36).slice(2, 10)}`;
  const entry: RemoteBotEntry = {
    id,
    name,
    hostId: input.hostId,
    hostLabel: input.hostLabel.trim().slice(0, 80) || input.hostId.replace(/^(?:device|ssh):/, ""),
    folder,
    ...(input.engine?.trim() ? { engine: input.engine.trim() } : {}),
    createdAt: now,
    lastOpenedAt: now,
  };
  remoteBotStorage.set(scope, (previous = []) => [entry, ...previous]);
  return entry;
}

export function updateRemoteBot(
  scope: string,
  id: string,
  patch: Partial<Pick<RemoteBotEntry, "name" | "folder" | "engine" | "hostLabel" | "lastOpenedAt">>,
): void {
  remoteBotStorage.set(scope, (previous = []) =>
    previous.map((item) =>
      item.id === id
        ? {
            ...item,
            ...(patch.name !== undefined && patch.name.trim()
              ? { name: patch.name.trim().slice(0, 80) }
              : {}),
            ...(patch.folder !== undefined && patch.folder.trim()
              ? { folder: patch.folder.trim() }
              : {}),
            ...(patch.hostLabel !== undefined && patch.hostLabel.trim()
              ? { hostLabel: patch.hostLabel.trim().slice(0, 80) }
              : {}),
            ...(patch.engine !== undefined ? { engine: patch.engine.trim() || undefined } : {}),
            ...(patch.lastOpenedAt !== undefined ? { lastOpenedAt: patch.lastOpenedAt } : {}),
          }
        : item,
    ),
  );
}

export function removeRemoteBot(scope: string, id: string): void {
  remoteBotStorage.set(scope, (previous = []) => previous.filter((item) => item.id !== id));
}

export function remoteBotPath(botId: string, connect = false): string {
  const params = new URLSearchParams({ bot: botId });
  if (connect) params.set("connect", "1");
  return `${globalPagePath("workbench")}?${params.toString()}`;
}

export function remoteBotRouteId(route: string | undefined): string | undefined {
  if (!route) return undefined;
  const raw = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "").get("bot")?.trim();
  return raw || undefined;
}
