import { invoke } from "@api/native/invoke";
import { create } from "zustand";
import { normalizeAPIBaseUrl, withDefaultAPIPath } from "@api/client/baseUrl";
import { hasTauriInternals } from "@shared/platform/tauri";

export type ServerChoice = { mode: "server"; url: string } | { mode: "none" };

interface StoredChoice {
  version: 1;
  /** The person chose this server in the app. Without it, the choice is only what the app started with. */
  picked?: true;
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

/** What this device has saved, or undefined when that can't be read right now. */
async function readSaved(): Promise<StoredChoice | null | undefined> {
  for (let attempt = 0; ; attempt++) {
    try {
      return (await snapshot()).state;
    } catch {
      if (attempt >= 3) return undefined;
      await new Promise((resolve) => setTimeout(resolve, 250 * (attempt + 1)));
    }
  }
}

async function save(document: StoredChoice): Promise<void> {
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

/** The address in misty.conf wins, then the server the person chose, then Misty's own. */
async function read(): Promise<ServerChoice> {
  const configured = await readConfiguredServer();
  const saved = await readSaved();
  if (saved?.picked && saved.choice.mode === "server")
    return configured ? { mode: "server", url: configured } : saved.choice;
  const choice: ServerChoice = { mode: "server", url: configured || mistyCloudServer() };
  const known = saved?.choice?.mode === "server" ? saved.choice.url : "";
  if (saved !== undefined && known !== choice.url)
    await save({ version: 1, choice }).catch(() => undefined);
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

/** Fails when ~/.misty/misty.conf names another server, since that one always wins. */
export async function checkServerCanChange(url: string): Promise<void> {
  const configured = await readConfiguredServer();
  if (configured && configured !== url)
    throw new Error(
      "This computer always uses the server in ~/.misty/misty.conf. Remove MISTY_URL there, then restart Misty.",
    );
}

/**
 * Moves this device to another server, or back to Misty's own with null. An account belongs to one
 * server, so whoever is signed in signs out first.
 */
export async function chooseServer(url: string | null): Promise<void> {
  listen();
  const wanted = url ?? mistyCloudServer();
  await checkServerCanChange(wanted);
  const choice: ServerChoice = { mode: "server", url: wanted };
  await save(
    wanted === mistyCloudServer() ? { version: 1, choice } : { version: 1, picked: true, choice },
  );
  loading = Promise.resolve(choice);
  useServerChoice.setState({ loaded: true, choice });
  channel?.postMessage("changed");
}

export function currentAPIBase(): string {
  const choice = useServerChoice.getState().choice;
  return choice?.mode === "server" ? choice.url : "";
}
