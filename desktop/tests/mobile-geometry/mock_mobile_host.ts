import type { Page, Route } from "@playwright/test";
import { IPHONE_17_PRO_VIEWPORT } from "./geometry_assertions";

export interface MockMobileHostOptions {
  /** Whether the user starts signed in (default: true). */
  signedIn?: boolean;
  work?: boolean;
  tasks?: boolean;
  chats?: boolean;
  livekit?: { token: string; url: string };
  /** Whether an online computer with remote control enabled is available (default: true). */
  onlineComputer?: boolean;
  /** Safe-area top inset in CSS px (default: 59). */
  insetTop?: number;
  /** Safe-area bottom inset in CSS px (default: 34). */
  insetBottom?: number;
  /** Initial keyboard height in CSS px (default: 0). */
  keyboardHeight?: number;
}

export const MOCK_API_BASE = "https://dev-api.mistysys.com/v1";

export const MOCK_USER = {
  id: "usr_ava",
  username: "ava",
  email: "ava@mistysys.com",
  avatar_version: 0,
  two_factor_enabled: false,
  has_password: true,
  created_at: "2026-01-10T12:00:00Z",
};

export const MOCK_SPACES = [
  {
    id: "spc_studio",
    name: "Misty Studio",
    personal: false,
    role: "owner",
    permissions: [
      "administrator",
      "space.rename",
      "space.invite",
      "space.leave",
      "channels.manage",
      "channels.create_single",
      "direct.start",
      "roles.manage",
      "messages.write",
      "agents.approve",
    ],
    member_count: 3,
    unread_count: 0,
    mention_count: 0,
    avatar_version: 0,
    created_at: "2026-02-01T10:00:00Z",
  },
  {
    id: "spc_personal",
    name: "Personal",
    personal: true,
    role: "owner",
    permissions: ["administrator", "messages.write", "channels.manage"],
    member_count: 1,
    unread_count: 0,
    mention_count: 0,
    avatar_version: 0,
    created_at: "2026-01-10T12:00:00Z",
  },
];

export const MOCK_CATEGORIES = [
  {
    id: "cat_general",
    space_id: "spc_studio",
    name: "Channels",
    position: 0,
    default: true,
  },
  {
    id: "cat_agents",
    space_id: "spc_studio",
    name: "Agents",
    position: 1,
    default: false,
  },
];

export const MOCK_CONVERSATIONS = [
  {
    id: "conv_general",
    space_id: "spc_studio",
    kind: "channel",
    title: "general",
    category_id: "cat_general",
    position: 0,
    readable: true,
    writable: true,
    permissions: ["messages.write", "channels.manage"],
    unread_count: 0,
    mention_count: 0,
    last_seq: 2,
    read_seq: 2,
    participants: [],
    created_at: "2026-02-01T10:00:00Z",
  },
  {
    id: "conv_design",
    space_id: "spc_studio",
    kind: "channel",
    title: "design-crit",
    category_id: "cat_general",
    position: 1,
    readable: true,
    writable: true,
    permissions: ["messages.write", "channels.manage"],
    unread_count: 0,
    mention_count: 0,
    last_seq: 0,
    read_seq: 0,
    participants: [],
    created_at: "2026-02-05T10:00:00Z",
  },
  {
    id: "conv_agent_coder",
    space_id: "spc_studio",
    kind: "agent",
    title: "iOS Builder",
    agent_id: "agt_builder",
    category_id: "cat_agents",
    position: 0,
    readable: true,
    writable: true,
    permissions: ["messages.write", "channels.manage", "agents.approve"],
    unread_count: 0,
    mention_count: 0,
    participants: [],
    created_at: "2026-03-01T10:00:00Z",
  },
];

export const MOCK_MEMBERS = [
  {
    user_id: "usr_ava",
    username: "ava",
    name: "Ava Lin",
    role: "owner",
    role_ids: ["role_owner"],
    avatar_version: 0,
    joined_at: "2026-02-01T10:00:00Z",
  },
  {
    user_id: "usr_kai",
    username: "kai",
    name: "Kai Chen",
    role: "member",
    role_ids: ["role_member"],
    avatar_version: 0,
    joined_at: "2026-02-02T10:00:00Z",
  },
  {
    user_id: "usr_mira",
    username: "mira",
    name: "Mira Patel",
    role: "member",
    role_ids: ["role_member"],
    avatar_version: 0,
    joined_at: "2026-02-03T10:00:00Z",
  },
];

export const MOCK_MESSAGES = [
  {
    id: "msg_1",
    seq: 1,
    space_id: "spc_studio",
    conversation_id: "conv_general",
    sender_user_id: "usr_kai",
    sender_name: "Kai Chen",
    sender_kind: "person",
    content: [{ type: "text", text: "Safe-area insets look sharp on iPhone 17 Pro." }],
    created_at: "2026-12-13T08:00:00Z",
    reactions: [],
    attachments: [],
  },
  {
    id: "msg_2",
    seq: 2,
    space_id: "spc_studio",
    conversation_id: "conv_general",
    sender_user_id: "usr_ava",
    sender_name: "Ava Lin",
    sender_kind: "person",
    content: [
      {
        type: "text",
        text: "Verified header clearance and bottom sheet spacing with the keyboard up.",
      },
    ],
    created_at: "2026-12-13T08:05:00Z",
    reactions: [],
    attachments: [],
  },
];

export const MOCK_AGENTS = [
  {
    agent_id: "agt_builder",
    space_id: "spc_studio",
    space_name: "Misty Studio",
    agent_name: "iOS Builder",
    description: "Builds and verifies Misty iOS layouts",
    role: "Engineer",
    instructions: "Verify iOS safe areas and layout geometry.",
    engine_id: "claude",
    engine_model: "claude-sonnet-4-6",
    owner_user_id: "usr_ava",
    owner_name: "Ava Lin",
    added_at: "2026-03-01T10:00:00Z",
    revision: 1,
    updated_at: "2026-03-01T10:00:00Z",
    can_edit: true,
    allow_wake: true,
    project_member: true,
  },
];

export const MOCK_AGENT_THREADS = [
  {
    id: "thr_main",
    space_id: "spc_studio",
    conversation_id: "conv_agent_coder",
    title: "Main",
    main: true,
    open: true,
    created_by: "usr_ava",
    created_at: "2026-03-01T10:00:00Z",
    updated_at: "2026-12-13T08:00:00Z",
    last_seq: 2,
    read_seq: 2,
    lease_user_id: null,
  },
];

export const MOCK_AGENT_THREAD_MESSAGES = [
  {
    id: "tmsg_1",
    seq: 1,
    thread_id: "thr_main",
    kind: "person",
    sender_id: "usr_ava",
    client_nonce: "nonce_1",
    turn_nonce: "nonce_1",
    body: { v: 1, text: "Check mobile safe-area insets across all screens." },
    created_at: "2026-12-13T08:00:00Z",
  },
  {
    id: "tmsg_2",
    seq: 2,
    thread_id: "thr_main",
    kind: "agent",
    sender_id: "agt_builder",
    client_nonce: "nonce_1",
    turn_nonce: "nonce_1",
    body: {
      v: 2,
      invocationId: "inv_1",
      message: {
        role: "assistant",
        content: "All top and bottom insets align with the iPhone 17 Pro safe area.",
      },
      items: [
        {
          id: "inv_1:answer",
          threadId: "thr_main",
          turnId: "inv_1",
          ordinal: 1,
          status: "completed",
          type: "assistant_message",
          text: "All top and bottom insets align with the iPhone 17 Pro safe area.",
          streaming: false,
        },
      ],
      liveSeq: 1,
      done: true,
    },
    created_at: "2026-12-13T08:01:00Z",
  },
];

export const MOCK_ROLES = [
  {
    id: "role_owner",
    space_id: "spc_studio",
    name: "Owner",
    position: 0,
    permissions: ["administrator"],
    system: true,
  },
  {
    id: "role_member",
    space_id: "spc_studio",
    name: "Member",
    position: 1,
    permissions: ["messages.write"],
    system: true,
  },
];

function makeDevices(onlineComputer: boolean) {
  return [
    {
      id: "dev_macbook",
      name: "Ava's MacBook Pro",
      platform: "macos",
      is_main: true,
      online: onlineComputer,
      remote_control: onlineComputer,
      last_seen_at: "2026-12-13T08:00:00Z",
    },
    {
      id: "dev_workstation",
      name: "Studio Workstation",
      platform: "windows",
      is_main: false,
      online: false,
      remote_control: true,
      last_seen_at: "2026-12-12T22:15:00Z",
    },
    {
      id: "dev_iphone",
      name: "iPhone 17 Pro",
      platform: "ios",
      is_main: false,
      online: true,
      remote_control: false,
      last_seen_at: "2026-12-13T08:10:00Z",
    },
  ];
}

function makeSessions() {
  return [
    {
      id: "ses_iphone",
      device_id: "dev_iphone",
      name: "iPhone 17 Pro",
      platform: "ios",
      current: true,
      created_at: "2026-12-01T10:00:00Z",
      last_seen_at: "2026-12-13T08:10:00Z",
    },
    {
      id: "ses_macbook",
      device_id: "dev_macbook",
      name: "Ava's MacBook Pro",
      platform: "macos",
      current: false,
      created_at: "2026-11-20T09:00:00Z",
      last_seen_at: "2026-12-13T08:00:00Z",
    },
  ];
}

/**
 * Installs mocked native iOS/Tauri internals, device safe-area CSS variables,
 * offline WebSocket stub, and HTTP route mocks so the real mobile app renders
 * deterministically without touching any live server.
 */
export async function installMockMobileHost(
  page: Page,
  options: MockMobileHostOptions = {},
): Promise<void> {
  const signedIn = options.signedIn ?? true;
  const onlineComputer = options.onlineComputer ?? true;
  const insetTop = options.insetTop ?? IPHONE_17_PRO_VIEWPORT.insetTop;
  const insetBottom = options.insetBottom ?? IPHONE_17_PRO_VIEWPORT.insetBottom;
  const keyboardHeight = options.keyboardHeight ?? 0;

  await page.addInitScript(
    ({ signedIn, insetTop, insetBottom, keyboardHeight, mockUser, mockApiBase, work }) => {
      // 1. Mark iOS touch environment & initial device frame before React mounts.
      const w = window as unknown as Record<string, unknown>;
      w.__mistyTouch = true;
      w.__mistyPlatform = "ios";
      w.__mistyFrame = {
        seq: 1,
        top: insetTop,
        right: 0,
        bottom: insetBottom,
        left: 0,
        keyboard: keyboardHeight,
        keyboardMs: 0,
        keyboardCurve: "ios",
        gestureLeft: 0,
        gestureRight: 0,
        boldText: false,
        contrast: "standard",
        crossFade: false,
        reduceMotion: true,
        longPressMs: 400,
        osMajor: 19,
        push: "ready",
      };

      const applyRootVars = () => {
        const root = document.documentElement;
        if (!root) return;
        root.style.setProperty("--inset-top", `${insetTop}px`);
        root.style.setProperty("--inset-bottom", `${insetBottom}px`);
        root.style.setProperty("--inset-left", "0px");
        root.style.setProperty("--inset-right", "0px");
        root.style.setProperty("--keyboard-h", `${keyboardHeight}px`);
      };
      applyRootVars();
      document.addEventListener("DOMContentLoaded", applyRootVars);

      // 2. Seed or clear persisted auth session in localStorage.
      const mockVaultSession = {
        account: {
          id: mockUser.id,
          username: mockUser.username,
          email: mockUser.email,
          avatarVersion: mockUser.avatar_version,
          accountCreatedAt: mockUser.created_at,
          lastUsedAt: "2026-12-13T08:00:00Z",
        },
        token: `cookie-session:${mockUser.id}`,
      };
      let storedVaultPayload: string | null = signedIn
        ? JSON.stringify({
            version: 1,
            activeAccountId: mockUser.id,
            sessions: [mockVaultSession],
          })
        : null;

      try {
        window.localStorage.clear();
        window.localStorage.setItem("misty_theme_mode", "dark");
        if (signedIn) {
          window.localStorage.setItem(
            "misty_user:hosted",
            JSON.stringify({
              id: mockUser.id,
              username: mockUser.username,
              email: mockUser.email,
              avatarVersion: mockUser.avatar_version,
              accountCreatedAt: mockUser.created_at,
            }),
          );
          window.localStorage.setItem("misty:active-account-id:hosted", mockUser.id);
          window.localStorage.setItem(
            "misty:account-sessions:hosted",
            JSON.stringify([mockVaultSession.account]),
          );
          window.localStorage.setItem("misty:account-auth-token:file-present", "1");
        }
      } catch {}

      // 3. Stub WebSocket to avoid live realtime connection errors.
      const NativeWebSocket = window.WebSocket;
      class MockWebSocket extends EventTarget {
        static CONNECTING = 0;
        static OPEN = 1;
        static CLOSING = 2;
        static CLOSED = 3;
        CONNECTING = 0;
        OPEN = 1;
        CLOSING = 2;
        CLOSED = 3;
        readyState = 1;
        url: string;
        protocol = "";
        extensions = "";
        bufferedAmount = 0;
        binaryType: BinaryType = "blob";
        onopen: ((ev: Event) => void) | null = null;
        onmessage: ((ev: MessageEvent) => void) | null = null;
        onerror: ((ev: Event) => void) | null = null;
        onclose: ((ev: CloseEvent) => void) | null = null;

        constructor(url: string | URL) {
          super();
          this.url = String(url);
          queueMicrotask(() => {
            const ev = new Event("open");
            this.onopen?.(ev);
            this.dispatchEvent(ev);
            if (work) this.receive({ type: "replay", connection_id: "work-test", events: [] });
          });
        }
        receive(payload: object) {
          const ev = new MessageEvent("message", { data: JSON.stringify(payload) });
          this.onmessage?.(ev);
          this.dispatchEvent(ev);
        }
        send(payload: string) {
          if (!work) return;
          const req = JSON.parse(payload);
          if (req.type === "voice")
            queueMicrotask(() =>
              this.receive({
                type: "voice",
                space_id: req.space_id,
                channels: req.channel_id
                  ? [{ channel_id: req.channel_id, people: [{ user_id: mockUser.id }] }]
                  : [],
              }),
            );
          if (req.type === "host.request" && req.op === "host.subscribe") {
            queueMicrotask(() =>
              this.receive({
                type: "host.answer",
                ok: true,
                request_id: req.request_id,
                stream_id: req.request_id,
                result: {
                  status: {
                    folders: ["/projects/misty"],
                    running: 1,
                    waiting: 1,
                    terminals: 0,
                    engines: 2,
                  },
                  runs: {
                    runs: [],
                    engines: [
                      {
                        session: "one",
                        run_id: "a",
                        engine: "Codex",
                        waiting: ["req1"],
                        request: "Review changes",
                      },
                      {
                        session: "two",
                        run_id: "b",
                        engine: "Claude",
                        waiting: [],
                        open_turn: "turn2",
                      },
                    ],
                  },
                  terminals: [],
                },
              }),
            );
          }
        }
        close() {
          this.readyState = 3;
          const ev = new CloseEvent("close", { wasClean: true, code: 1000 });
          this.onclose?.(ev);
          this.dispatchEvent(ev);
        }
      }
      w.WebSocket = function (url: string | URL, protocols?: string | string[]) {
        const s = String(url);
        if (s.includes("127.0.0.1") || s.includes("localhost")) {
          return new NativeWebSocket(url, protocols);
        }
        return new MockWebSocket(url);
      };
      Object.assign(w.WebSocket as object, {
        CONNECTING: 0,
        OPEN: 1,
        CLOSING: 2,
        CLOSED: 3,
      });

      // 4. Mock Tauri internals so nativeAccountFetch routes through window.fetch (-> page.route).
      let callbackId = 1;
      const callbacks = new Map<number, (data: unknown) => void>();
      const pendingHttpBodies = new Map<string, Uint8Array | null>();

      w.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { label: "main", windowLabel: "main" },
        },
        convertFileSrc: (filePath: string) => filePath,
        transformCallback: (callback?: (data: unknown) => void) => {
          const id = callbackId++;
          if (callback) callbacks.set(id, callback);
          return id;
        },
        unregisterCallback: (id: number) => {
          callbacks.delete(id);
        },
        invoke: async (
          cmd: string,
          args?: Record<string, unknown> | Uint8Array,
          options?: { headers?: Record<string, string> },
        ) => {
          if (cmd === "server_configured_url") return mockApiBase;
          if (cmd === "vault_retrieve") return storedVaultPayload;
          if (cmd === "vault_store") {
            storedVaultPayload = String((args as { value?: string } | undefined)?.value ?? "");
            return null;
          }
          if (cmd === "vault_remove") {
            storedVaultPayload = null;
            return null;
          }
          if (cmd === "settings_session_state") return { revision: 1, state: null };
          if (cmd === "settings_session_commit") return null;
          if (cmd === "auth_session_restore") return signedIn;
          if (cmd === "auth_session_capture" || cmd === "auth_session_forget") return null;
          if (cmd === "plugin:deep-link|get_current") return [];
          if (cmd === "plugin:event|listen") return 1;
          if (cmd === "plugin:event|unlisten") return null;
          if (cmd === "plugin:opener|open_url") return null;
          if (cmd === "auth_http_cancel") {
            const reqId = (args as { requestId?: string } | undefined)?.requestId;
            if (reqId) pendingHttpBodies.delete(reqId);
            return null;
          }
          if (cmd === "auth_http_start") {
            const encoded = options?.headers?.["X-Misty-Request"] ?? "";
            const meta = JSON.parse(decodeURIComponent(encoded)) as {
              requestId: string;
              url: string;
              method: string;
              headers: [string, string][];
              hasBody: boolean;
            };
            const reqHeaders = new Headers(meta.headers);
            const bodyBytes =
              meta.hasBody && args instanceof Uint8Array && args.byteLength > 0 ? args : undefined;
            const res = await window.fetch(meta.url, {
              method: meta.method,
              headers: reqHeaders,
              body: bodyBytes,
            });
            const buf = new Uint8Array(await res.arrayBuffer());
            pendingHttpBodies.set(meta.requestId, buf.byteLength > 0 ? buf : null);
            return {
              status: res.status,
              headers: Array.from(res.headers.entries()),
              url: res.url || meta.url,
            };
          }
          if (cmd === "auth_http_read") {
            const reqId = (args as { requestId?: string } | undefined)?.requestId ?? "";
            const chunk = pendingHttpBodies.get(reqId) ?? null;
            pendingHttpBodies.delete(reqId);
            return chunk ? chunk.buffer : null;
          }
          if (cmd.startsWith("push_")) return null;
          if (cmd.startsWith("haptic")) return null;
          return null;
        },
      };
    },
    {
      signedIn,
      insetTop,
      insetBottom,
      keyboardHeight,
      work: options.work,
      mockUser: MOCK_USER,
      mockApiBase: MOCK_API_BASE,
    },
  );

  // 5. Intercept all API requests to the mock server via Playwright page.route.
  await page.route("https://dev-api.mistysys.com/**", async (route: Route) => {
    const req = route.request();
    const url = new URL(req.url());
    const path = url.pathname.replace(/^\/v1/, "");
    const method = req.method().toUpperCase();

    const json = (body: unknown, status = 200) =>
      route.fulfill({
        status,
        contentType: "application/json",
        body: JSON.stringify(body),
      });

    if (path === "/dms")
      return json({
        conversations: options.chats
          ? [
              {
                id: "direct_1",
                kind: "direct",
                title: "",
                members: [
                  { user_id: "usr_ava", username: "ava", avatar_version: 0 },
                  { user_id: "usr_eli", username: "Eli", avatar_version: 0 },
                ],
                last_seq: 1,
                read_seq: 1,
              },
            ]
          : [],
      });
    if (path === "/dms/direct_1/messages")
      return json({
        messages: [
          {
            id: "m_1",
            seq: 1,
            sender_user_id: "usr_eli",
            body: "Check the layout",
            created_at: "2026-12-10T12:00:00Z",
          },
        ],
      });
    if (path === "/calls/config")
      return json({ enabled: !!options.livekit, max_people: 8, url: options.livekit?.url });
    if (options.livekit && path.startsWith("/calls/") && path.endsWith("/token"))
      return json({ ...options.livekit, room: "space:spc_studio:voice:voice_1" });
    // Auth & account endpoints
    if (path === "/auth/google") return json({ enabled: true });
    if (path === "/health") return json({ ok: true });
    if (path === "/server/alerts") return json({ alerts: [] });
    if (path === "/me") {
      if (!signedIn) return json({ code: "not_authenticated" }, 401);
      return json(MOCK_USER);
    }
    if (path === "/me/work-sync" && method === "GET")
      return json({
        revision: 1,
        workspaces: [
          { id: "local-11111111-1111-1111-1111-111111111111", name: "misty-ui" },
          { id: "local-22222222-2222-2222-2222-222222222222", name: "misty-server" },
        ],
      });
    if (path === "/me/devices") return json({ devices: makeDevices(onlineComputer) });
    if (path === "/me/sessions") return json({ sessions: makeSessions() });
    if (path === "/me/status") {
      return json({ chosen: "online", text: "", expires_at: null });
    }
    if (path === "/me/blocked") return json({ blocked: [] });
    if (path === "/me/space-people") return json({ people: [] });
    if (path === "/me/avatar" || path === "/me/banner") return route.fulfill({ status: 404 });
    if (path === "/logout" && method === "POST") return json({ ok: true });
    if (path === "/realtime/tickets" && method === "POST") {
      return json({ ticket: "mock_ticket", expires_in: 60 });
    }

    // Spaces snapshot
    if (path === "/spaces" && method === "GET") {
      return json({
        spaces: MOCK_SPACES,
        invitations: [],
        join_requests: [],
      });
    }

    // Space-scoped endpoints
    const spaceMatch = path.match(/^\/spaces\/([^/]+)(\/.*)?$/);
    if (spaceMatch) {
      const spaceId = decodeURIComponent(spaceMatch[1]!);
      const rest = spaceMatch[2] ?? "";

      if (rest === "/conversations" && method === "GET") {
        return json({
          conversations:
            spaceId === "spc_studio"
              ? options.chats
                ? [
                    ...MOCK_CONVERSATIONS.slice(1),
                    {
                      ...MOCK_CONVERSATIONS[0],
                      kind: "voice",
                      title: "Studio audio",
                      id: "voice_1",
                      position: 4,
                    },
                  ]
                : MOCK_CONVERSATIONS
              : [],
          categories: spaceId === "spc_studio" ? MOCK_CATEGORIES : [],
        });
      }
      if (rest === "/threads" && method === "GET") return json({ threads: [] });
      if (rest === "/members" && method === "GET") {
        return json({ members: MOCK_MEMBERS, join_requests: [] });
      }
      if (rest === "/invitations" && method === "GET") return json({ invitations: [] });
      if (rest === "/roles" && method === "GET") return json({ roles: MOCK_ROLES });
      if (rest === "/agents" && method === "GET") {
        return json({ agents: spaceId === "spc_studio" ? MOCK_AGENTS : [] });
      }
      if (options.tasks && method === "GET" && spaceId === "spc_studio") {
        const project = {
          id: "project_1",
          space_id: spaceId,
          key: "UI",
          name: "Design",
          role: "admin",
          can_manage: true,
        };
        const task = {
          id: "task_1",
          space_id: spaceId,
          project_id: project.id,
          key: "UI-1",
          title: "Check mobile spacing",
          description: "Verify the safe area",
          status: "todo",
          priority: "high",
          label_ids: [],
          can_manage: true,
          updated_at: "2026-12-12T12:00:00Z",
          created_at: "2026-12-10T12:00:00Z",
        };
        if (rest === "/projects") return json({ projects: [project] });
        if (rest === "/tasks/search")
          return json({
            hits:
              url.searchParams.get("q") === "spacing"
                ? [{ task, excerpt: "Verify spacing on mobile", where: "title" }]
                : [],
          });
        if (rest === "/tasks") return json({ tasks: [task] });
        if (rest === "/tasks/task_1")
          return json({
            task,
            comments: [],
            activity: [],
            relations: [],
            links: [],
            attachments: [],
            ancestors: [],
            subtasks: [],
          });
      }
      if (rest === "/tasks" && method === "GET") return json({ tasks: [] });
      if (rest === "/projects" && method === "GET") return json({ projects: [] });
      if (rest === "/pins" && method === "GET") return json({ pins: [] });
      if (rest === "/nodes" && method === "GET") return json({ nodes: [] });
      if (rest === "/voice/presence" && method === "GET") return json({ channels: [] });
      if (rest === "/messages/search")
        return json({
          messages:
            spaceId === "spc_studio" && url.searchParams.get("q") === "safe-area"
              ? [{ ...MOCK_MESSAGES[0], conversation_id: "conv_design" }]
              : [],
        });
      if (rest === "/search" && method === "GET") {
        return json({
          messages: [
            {
              id: "msg_1",
              conversation_id: "conv_general",
              title: "#general",
              text: "Safe-area insets look sharp on iPhone 17 Pro.",
              updated_at: "2026-12-13T08:00:00Z",
            },
          ],
          tasks: [],
        });
      }

      // Conversation messages & read receipts
      if (/^\/conversations\/[^/]+\/messages/.test(rest)) {
        if (method === "GET") return json({ messages: MOCK_MESSAGES });
        return json({ message: MOCK_MESSAGES[MOCK_MESSAGES.length - 1] });
      }
      if (/^\/conversations\/[^/]+\/read$/.test(rest)) return json({ ok: true });
      if (/^\/conversations\/[^/]+\/pins$/.test(rest)) return json({ pins: [] });
      if (/^\/conversations\/[^/]+\/memory/.test(rest)) return json({ files: [] });

      // Agent threads & thread messages / queue
      if (/^\/conversations\/[^/]+\/agent-threads$/.test(rest)) {
        return json({ threads: MOCK_AGENT_THREADS });
      }
      if (/^\/conversations\/[^/]+\/agent-threads\/[^/]+\/messages/.test(rest)) {
        return json({ messages: MOCK_AGENT_THREAD_MESSAGES });
      }
      if (/^\/conversations\/[^/]+\/agent-threads\/[^/]+\/queue/.test(rest)) {
        return json({ entries: [] });
      }
      if (/^\/conversations\/[^/]+\/agent-threads\/[^/]+\/read$/.test(rest)) {
        return json({ ok: true });
      }
      if (rest.startsWith("/avatar")) return route.fulfill({ status: 404 });
    }

    // Default safe JSON fallback for any auxiliary GET/POST
    return json({});
  });
}
