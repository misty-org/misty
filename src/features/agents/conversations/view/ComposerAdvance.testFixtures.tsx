import { afterEach, beforeEach, vi } from "vitest";
import { cleanup, fireEvent, screen } from "@testing-library/react";
import { MistyComposer } from "@/features/agents/conversations/composer/MistyComposer";
import { useThreadSubmit } from "@/features/agents/channel-threads/use_thread_submit";
import { SideChatAccess } from "./side_chat_drafts";
import { useComposerAdvance } from "./ComposerAdvance";
import {
  useChannelDevicesStore,
  channelHostingAPI,
  type ChannelDevice,
} from "@/features/agents/channel-threads/channel_hosting";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { composeReply } from "./reply_quote";

const env = vi.hoisted(() => ({
  session: 1,
  profile: "profile",
  space: "space",
  agent: "codex",
  browser: false,
  platform: "macos" as "macos" | "windows",
  send: vi.fn(),
  steer: vi.fn(),
  channels: vi.fn(),
  list: vi.fn(),
  create: vi.fn(),
  open: vi.fn(),
  error: vi.fn(),
  notification: vi.fn(),
  normal: vi.fn(),
  queue: vi.fn(),
  store: { accountId: "me", threadDrafts: {} as Record<string, string>, query: "", queryScope: "" },
  threadStore: {} as Record<string, unknown>,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: env.notification,
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@/shared/lib/file_pick", () => ({ pickFiles: vi.fn() }));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@/shared/platform/mobile", async (original) => ({
  ...(await original<object>()),
  isMobileApp: () => false,
}));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => env.platform,
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => env.store.accountId,
  readAPISessionGeneration: () => env.session,
  isAPISessionTransitioning: () => false,
  isAPISignedOut: () => false,
}));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": "mac" }),
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => "window",
  spaceWindow: () => ({ spaceId: env.space }),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => env.store.accountId,
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      accountId: "me",
      agents: [
        { id: "agent", enabled: true, owner_user_id: "me", space_id: "space", engine: env.agent },
      ],
    }),
  },
}));
vi.mock("@/features/engine-config/channels", () => ({ OFFERED_ENGINES: ["codex", "claude"] }));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: {
    getState: () => env.store,
    setState: (patch: object) => Object.assign(env.store, patch),
  },
}));
vi.mock("@/features/agents/conversations/composer/controls/composer_choices", () => ({
  useBrowserAttachment: { getState: () => ({ attached: { draft: env.browser } }) },
}));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  useThreadStore: { getState: () => env.threadStore },
}));
vi.mock("@/features/agents/channel-threads/thread_runner", () => ({
  sendThreadMessage: env.send,
  steerThreadTurn: env.steer,
  runningRunId: () => undefined,
}));
vi.mock("@/features/agents/channel-threads/thread_answers", () => ({
  answerThreadApproval: vi.fn(),
}));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({ threadAPI: { list: env.list } }));
vi.mock("@/features/agents/channel-threads/thread_actions", () => ({ createThread: env.create }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ conversations: env.channels }) },
}));
vi.mock("@/api/realtime/realtime_extras", () => ({ sendRealtimeMessage: vi.fn() }));

const place = {
  channelId: "channel",
  threadId: "source",
  agentId: "agent",
  projectId: "project",
  spaceId: "space",
};
const channel = {
  space_id: "space",
  id: "channel",
  kind: "agent",
  agent_id: "agent",
  project_id: "project",
  created_by_user_id: "me",
  audience: "single",
  permissions: ["messages.write"],
  participants: [{ user_id: "me" }],
  readable: true,
};
const device = {
  id: "mac",
  is_own: true,
  ready: true,
  online: true,
  owner_user_id: "me",
} as ChannelDevice;
const result = { engine_id: "codex", devices: [device] };
const scope = JSON.stringify(["me", "space", "channel", "source"]);
const sibling = JSON.stringify(["me", "space", "channel", "sibling"]);
const thread = (id: string, at: string, seq = 1) => ({
  id,
  maker_user_id: "me",
  members: ["me"],
  main: false,
  space_id: "space",
  conversation_id: "channel",
  updated_at: at,
  title: id,
  queued: 0,
  last_seq: seq,
  lease_user_id: null,
});
let rows: ReturnType<typeof thread>[];
function draft(value: string) {
  if (value) env.store.threadDrafts[scope] = value;
  else delete env.store.threadDrafts[scope];
  env.store.query = value;
  env.store.queryScope = value ? scope : "";
}
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
const ack = (nonce: string) => ({
  message: {
    id: "ok",
    sender_user_id: "me",
    thread_id: "source",
    kind: "person",
    client_nonce: nonce,
  },
});
beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(env, {
    session: 1,
    profile: "profile",
    space: "space",
    agent: "codex",
    browser: false,
    platform: "macos",
  });
  env.store.accountId = "me";
  env.store.threadDrafts = { [sibling]: "Keep this draft" };
  draft("Review this");
  useMistyDraftAttachments.setState({ accountId: "me", generation: 1, replies: {}, drafts: {} });
  useChannelDevicesStore.setState({
    localDeviceId: "mac",
    byChannel: { channel: result },
    pickedByChannel: {},
  });
  rows = [thread("sibling", "2"), thread("source", "3"), thread("last", "1")];
  env.threadStore = {
    channels: {
      channel: {
        place,
        loaded: true,
        referenceSession: { accountId: "me", generation: 1 },
        threads: rows,
      },
    },
    threads: { source: { place, loaded: true, messages: [], pending: [], queue: [], live: {} } },
  };
  env.channels.mockResolvedValue({ conversations: [channel] });
  env.list.mockImplementation(async () => ({ threads: rows }));
  vi.spyOn(channelHostingAPI, "devices").mockResolvedValue(result);
  env.send.mockImplementation(async (_place, _agent, _text, options) => ack(options.nonce));
  env.create.mockImplementation(async () => {
    const made = thread("new", "4", 0);
    rows.push(made);
    return made;
  });
  useSettingsStore.setState({
    shortcuts: hydrateShortcutsSnapshot({ path: "test", overrides: [] }),
  });
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  useSettingsStore.setState({ shortcuts: null });
  window.removeEventListener("keydown", dispatch, true);
});

type Options = {
  required?: boolean;
  shared?: boolean;
  working?: boolean;
  enabled?: boolean;
  shown?: boolean;
  settings?: string;
};
function Editor({
  required,
  working,
  enabled = true,
  shown = true,
  settings = "supervised",
}: Options) {
  const reply = useMistyDraftAttachments.getState().replies[scope];
  const text = env.store.threadDrafts[scope] ?? "";
  const send = useThreadSubmit({
    accountId: "me",
    place,
    agentId: "agent",
    canSend: true,
    hasFiles: false,
    reply,
    setReply: (text, mine) =>
      useMistyDraftAttachments.setState({ replies: { [scope]: { text, mine: !!mine } } }),
    clearDraft: () => {
      draft("");
      useMistyDraftAttachments.setState({ replies: {} });
    },
    reportError: env.error,
  });
  const advance = useComposerAdvance({
    accountId: "me",
    scope,
    agent: "Ada",
    engine: "codex",
    engineName: "Codex",
    mode: "Supervised",
    settings,
    shown,
    working: !!working,
    enabled,
    canChooseDevice: enabled,
    requiresModifier: !!required,
    text,
    prompt: composeReply(reply, text),
    send: (review) => send(undefined, undefined, review),
    reportError: env.error,
  });
  return (
    <>
      {advance.dialog}
      <MistyComposer
        value={text}
        onChange={draft}
        onSubmit={env.normal}
        onQueue={working ? env.queue : undefined}
        sendShortcut={required ? "mod-enter" : "enter"}
        onKeyDown={advance.onKeyDown}
      />
    </>
  );
}
function mounted(props: Options = {}) {
  return (
    <SideChatAccess.Provider
      value={{
        account: "me",
        origin: place,
        writable: true,
        single: !props.shared,
        openThread: env.open,
      }}
    >
      <Editor {...props} />
    </SideChatAccess.Provider>
  );
}
const key = (extra: KeyboardEventInit = {}) => {
  const field = screen.getByLabelText("Message");
  field.focus();
  return fireEvent.keyDown(field, { key: "Enter", code: "Enter", metaKey: true, ...extra });
};
const confirm = async (label = "Send and switch") =>
  fireEvent.click(await screen.findByRole("button", { name: label }));

export {
  env,
  rows,
  place,
  channel,
  device,
  result,
  scope,
  sibling,
  draft,
  ack,
  mounted,
  key,
  confirm,
};
