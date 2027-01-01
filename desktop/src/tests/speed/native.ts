// Stands in for Misty's native side and its server, so the real app runs in an ordinary browser page.
import type { InvokeOptions } from "@tauri-apps/api/core";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import * as world from "./world";

// oxlint-disable-next-line typescript/no-explicit-any -- each command takes its own arguments
type Args = Record<string, any>;

const settings = new Map<string, unknown>([
  ["first-run-setup", { welcomed: true }],
  [
    "shell.build-threads.v1",
    { '["me","personal","global"]': { threads: world.threads, lastEngine: "claude" } },
  ],
  ["shell.local-repositories.v1", { '["me","personal","global"]': [world.repository] }],
]);

/** What was asked and isn't known here. The app gets `null` or a 404 and carries on. */
export const unanswered = new Set<string>();

const commands: Record<string, (args: Args) => unknown> = {
  server_configured_url: () => "http://127.0.0.1:9/v1",
  vault_retrieve: () =>
    JSON.stringify({
      version: 1,
      activeAccountId: "hosted:me",
      sessions: [{ account: world.account, token: "cookie-session:me" }],
    }),
  auth_session_restore: () => true,
  settings_session_state: ({ scope }) => ({ revision: 0, state: settings.get(scope) ?? null }),
  settings_session_commit: ({ scope, document }) => {
    settings.set(scope, document);
    return { revision: 1 };
  },
  engines_list: () => world.engines,
  engine_models: () => [{ id: "opus", label: "Opus", default: true }],
  sessions_list: () => world.sessions,
  bots_list: () => [world.bot],
  conversation_turns_page: ({ conversation }) => ({
    turns: world.turnsOf(conversation).map((turn) => JSON.stringify(turn)),
    hasOlder: false,
  }),
  conversation_turns_unfinished: () => [],
  conversation_sent_ids: () => [],
  conversation_turns_save: () => true,
  agent_run_follow: () => ({ state: "running", events: [] }),
  chat_commands: () => [],
  engine_catalog: () => ({ commands: [], skills: [] }),
  threads_ask: ({ about }) =>
    about.ask === "open"
      ? { account: world.account.id, tickets: [] }
      : about.ask === "agents"
        ? []
        : null,
  "plugin:window|inner_size": () => ({ width: innerWidth, height: innerHeight }),
  host_git_info: () => ({
    repo_root: world.folder,
    repo_name: "shop",
    branch: "main",
    bare: false,
    linked_worktree: false,
    ahead: 0,
    behind: 0,
  }),
};

const answers: [RegExp, () => unknown][] = [
  [
    /^\/me\/sessions$/,
    () => ({ sessions: [{ id: "session-1", device_id: "local", current: true }] }),
  ],
  [/^\/me$/, () => ({ ...world.account, created_at: "2026-01-01T00:00:00Z" })],
  [
    /^\/spaces$/,
    () => ({
      spaces: [world.space],
      invitations: [],
      entitlements: {},
      owner_storage: { spaces: [] },
    }),
  ],
  [/^\/spaces\/[^/]+\/messages$/, () => ({ messages: world.messages })],
  [/^\/spaces\/[^/]+\/members$/, () => ({ members: world.members })],
  [/^\/spaces\/[^/]+\/conversations$/, () => ({ conversations: [], categories: [] })],
  [
    /^\/me\/bot-conversations/,
    () => ({
      conversations: [
        {
          id: world.bot.sessionId,
          bot_id: world.bot.botId,
          title: "Scout",
          created_at: "2026-12-01T09:00:00Z",
        },
      ],
    }),
  ],
  [
    /\/bconv_scout\/turns$/,
    () => ({
      turns: world
        .turnsOf(world.bot.sessionId)
        .map((document, change) => ({ document, change: change + 1 })),
    }),
  ],
];

const bodies = new Map<string, Uint8Array>();

function serve(request: { requestId: string; url: string; method: string }) {
  const path = new URL(request.url).pathname.replace(/^\/v1/, "");
  const found = request.method === "GET" && answers.find(([pattern]) => pattern.test(path));
  if (!found) unanswered.add(`${request.method} ${path}`);
  bodies.set(
    request.requestId,
    new TextEncoder().encode(JSON.stringify(found ? found[1]() : { error: "not here" })),
  );
  return {
    status: found ? 200 : 404,
    headers: [["Content-Type", "application/json"]],
    url: request.url,
  };
}

/** Puts the stand-in where the app looks for its native side. */
export function installNative() {
  Object.assign(window, {
    __MISTY_PLATFORM__: { platform: "macos", arch: "aarch64", version: "26" },
  });
  mockWindows("main");
  mockIPC(
    (command, args) => {
      const known = commands[command];
      if (!known) unanswered.add(command);
      return known ? known(args as Args) : null;
    },
    { shouldMockEvents: true },
  );
  // The mock leaves out a call's headers, which is where a request to the server says what it is.
  type Invoke = (command: string, args: Args, options?: InvokeOptions) => Promise<unknown>;
  const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } })
    .__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = async (command, args, options) => {
    if (command === "auth_http_start")
      return serve(
        JSON.parse(decodeURIComponent(new Headers(options?.headers).get("X-Misty-Request")!)),
      );
    if (command === "auth_http_read") {
      const body = bodies.get(args.requestId);
      bodies.delete(args.requestId);
      return body?.buffer ?? null;
    }
    return invoke(command, args, options);
  };
}
