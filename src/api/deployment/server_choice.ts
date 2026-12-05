import { invoke } from "@/native/invoke";
import { create } from "zustand";
import { normalizeAPIBaseUrl, withDefaultAPIPath } from "@/api/client/base_url";
import { hasTauriInternals } from "@/shared/platform/tauri";

export type ServerChoice = { mode: "server"; url: string } | { mode: "none" };

interface StoredChoice {
  version: 1;
  choice: ServerChoice;
}

const scope = "device:server";
const channelName = "misty:server-choice";

export function mistyCloudServer(): string {
  return import.meta.env.DEV ? "https://dev-api.mistysys.com/v1" : "https://api.mistysys.com/v1";
}

export function mistyWebsite(): string {
  return import.meta.env.DEV ? "http://localhost:5176" : "https://mistysys.com";
}

const loopback = /^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(\/|$)|\.localhost(:\d+)?(\/|$)/i;

export function configuredServerBase(address: string | null | undefined): string {
  const text = normalizeAPIBaseUrl(address);
  if (!text) return "";
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(text)
    ? text
    : `${loopback.test(text) ? "http" : "https"}://${text}`;
  return withDefaultAPIPath(normalizeAPIBaseUrl(withScheme));
}

async function readConfiguredServer(): Promise<string> {
  if (!hasTauriInternals()) return "";
  try {
    return configuredServerBase(await invoke<string | null>("server_configured_url"));
  } catch {
    return "";
  }
}

export function isMistyCloud(choice: ServerChoice | null): boolean {
  return choice?.mode === "server" && choice.url === mistyCloudServer();
}

interface ServerChoiceState {
  loaded: boolean;
  choice: ServerChoice | null;
}

export const useServerChoice = create<ServerChoiceState>(() => ({ loaded: false, choice: null }));

let loading: Promise<ServerChoice | null> | null = null;
let channel: BroadcastChannel | null = null;

interface Snapshot {
  revision: number;
  state: StoredChoice | null;
}

const snapshot = () => invoke<Snapshot>("settings_session_state", { scope });

async function readSaved(): Promise<ServerChoice | null> {
  for (let attempt = 0; ; attempt++) {
    try {
      return (await snapshot()).state?.choice ?? null;
    } catch {
      if (attempt >= 3) return null;
      await new Promise((resolve) => setTimeout(resolve, 250 * (attempt + 1)));
    }
  }
}

async function save(choice: ServerChoice): Promise<void> {
  const document: StoredChoice = { version: 1, choice };
  for (let attempt = 0; ; attempt++) {
    const { revision } = await snapshot();
    try {
      await invoke("settings_session_commit", { scope, revision, document });
      return;
    } catch (error) {
      if (attempt >= 5 || !String(error).includes("SETTINGS_REVISION_CONFLICT")) throw error;
    }
  }
}

async function read(): Promise<ServerChoice> {
  const url = (await readConfiguredServer()) || mistyCloudServer();
  const choice: ServerChoice = { mode: "server", url };
  const saved = await readSaved();
  if (saved?.mode !== "server" || saved.url !== url) await save(choice).catch(() => undefined);
  return choice;
}

function listen() {
  if (channel || typeof BroadcastChannel === "undefined") return;
  channel = new BroadcastChannel(channelName);
  channel.onmessage = () => {
    void read().then((choice) => useServerChoice.setState({ loaded: true, choice }));
  };
}

export function loadServerChoice(): Promise<ServerChoice | null> {
  listen();
  loading ??= read().then((choice) => {
    useServerChoice.setState({ loaded: true, choice });
    return choice;
  });
  return loading;
}

export function currentAPIBase(): string {
  const choice = useServerChoice.getState().choice;
  return choice?.mode === "server" ? choice.url : "";
}
