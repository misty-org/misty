import { createRef } from "react";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import {
  readThreadDraft,
  threadDraftKey,
} from "@/features/agents/conversations/composer/prompt_stash";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { setTurnsMoving } from "@/features/agents/conversations/view/thread_rewind";
import type { SpaceChannelInfo } from "@/features/agents/spaces-gateway/spaces_gateway";
import { useThreadStore } from "./thread_store";
import { ThreadQueueRows } from "./ThreadQueueRows";
import type { AgentThreadRow, OpenedMessage } from "./thread_types";

const env = vi.hoisted(() => ({
  account: "me",
  profile: "main",
  window: "window",
  space: "team",
  generation: 1,
  send: vi.fn(),
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({})) };
});
vi.mock("@/api/client/request", () => ({ apiRequest: env.send }));
vi.mock("@/api/deployment/server_choice", () => ({
  currentAPIBase: () => "https://example.invalid",
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.generation,
  isAPISessionTransitioning: () => false,
  isAPISignedOut: () => false,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => env.account }));
vi.mock("@/features/app-windows", () => ({
  currentWindowId: () => env.window,
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
  useWorkspaceViewShown: () => true,
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  useSpaceInfo: () => ({ id: "team", name: "Team" }),
  spacesGateway: { get: () => ({ spaceRequest: env.send }) },
}));
vi.mock("./thread_runner", () => ({ myId: () => env.account, claimQueued: env.send }));
vi.mock("./thread_api", () => ({ threadAPI: { send: env.send } }));
vi.mock("./queue_editor", () => ({ queueEditor: vi.fn() }));
vi.mock("./ThreadQueue", () => ({ ThreadQueue: () => <div>Queue</div> }));
vi.mock("./QueuedSteering", () => ({ QueuedSteering: () => null }));

const place = {
  spaceId: "team",
  channelId: "chat",
  threadId: "thread",
  projectId: "project",
  agentId: "agent",
};
const scope = threadDraftKey("me", place);
const channel: SpaceChannelInfo = {
  id: "chat",
  space_id: "team",
  project_id: "project",
  agent_id: "agent",
  audience: "space",
  kind: "agent",
  created_at: "",
  permissions: ["messages.write"],
  participants: [],
  readable: true,
  title: "Chat",
};
const link = "guest_881f2207-a0fc-4bbb-bb05-f8f44a5e4a26";
const thread = {
  id: "thread",
  space_id: "team",
  conversation_id: "chat",
  maker_user_id: "me",
} as AgentThreadRow;
function message(id = "comment", text = "/plan\nA second line"): OpenedMessage {
  return {
    nonce: "comment:" + id,
    text,
    row: {
      id,
      thread_id: "thread",
      seq: 1,
      kind: "comment",
      sender_user_id: "me",
      client_nonce: "guest_" + "a".repeat(64),
      reply_to: null,
      edited_at: null,
      stopped_by: null,
      created_at: "",
      runner_user_id: null,
      body: { guest_link_id: link, guest_name: "S\u202Eam\n", text },
    },
  };
}
function attached(guest_files: unknown) {
  const row = message("files", "See details");
  row.row.body = { ...(row.row.body as object), guest_files };
  return row;
}
function setup(messages = [message()], previous = "My own draft") {
  useThreadStore.setState({
    channels: {
      chat: {
        place,
        threads: [thread],
        loaded: true,
        titles: {},
        referenceSession: { accountId: "me", generation: env.generation },
      },
    },
    threads: {
      thread: {
        place,
        messages,
        loaded: true,
        hasOlder: false,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {},
        pending: [],
      },
    },
  });
  useMistyStore.setState({
    accountId: "me",
    query: previous,
    queryScope: scope,
    threadDrafts: { [scope]: previous, sibling: "Untouched" },
  });
}
function form(patch: Partial<SpaceChannelInfo> = {}, canSend = true) {
  const field = createRef<HTMLTextAreaElement>();
  return (
    <TooltipProvider>
      <ThreadQueueRows
        guest={{ channel: { ...channel, ...patch }, field }}
        place={place}
        running={false}
        people={{ me: "me", nameOf: () => "Sam", versionOf: () => undefined }}
        canSend={canSend}
      />
      <textarea ref={field} defaultValue={draft()} aria-label="Draft" />
    </TooltipProvider>
  );
}
function draft() {
  return readThreadDraft(useMistyStore.getState(), scope);
}
function click(text: string) {
  fireEvent.click(screen.getByText(text));
}
beforeEach(() => {
  Object.assign(env, {
    account: "me",
    space: "team",
    profile: "main",
    window: "window",
    generation: env.generation + 1,
  });
  setup();
});
afterEach(() => {
  expect(env.send).not.toHaveBeenCalled();
  cleanup();
  setTurnsMoving("thread", false);
  useThreadStore.setState({ threads: {}, channels: {} });
});

it("shows attributed guest text before the queue and appends only the exact reviewed quote", async () => {
  const other = message("other", "Other comment");
  other.row.client_nonce = "guest_991f2207-a0fc-4bbb-bb05-f8f44a5e4a26";
  setup([message(), other]);
  const view = render(form());
  expect(view.container.textContent).toMatch(/2 guest comments waiting.*Queue/);
  click("Review");
  expect(draft()).toBe("My own draft");
  expect(document.body.textContent).not.toContain(link);
  fireEvent.click(screen.getAllByText("Quote in draft")[0]);
  expect(draft()).toBe("My own draft\n\nComment from Guest (Sam)\n> /plan\n> A second line");
  expect(useMistyStore.getState().threadDrafts?.sibling).toBe("Untouched");
  expect(screen.getByText("1 guest comment waiting")).toBeTruthy();
  await waitFor(() => expect(document.activeElement).toBe(screen.getByLabelText("Draft")));
});
it("dismisses locally, remembers the decision on return and restores without deleting history", () => {
  const view = render(form());
  click("Review");
  click("Dismiss");
  click("Close");
  view.unmount();
  render(form());
  click("Show");
  expect(screen.getByText("Dismissed")).toBeTruthy();
  click("Restore");
  expect(screen.getByText("Quote in draft")).toBeTruthy();
  expect(useThreadStore.getState().threads.thread.messages).toHaveLength(1);
  expect(draft()).toBe("My own draft");
});

it("quotes only reviewed guest files, with every line attributed and nothing sent", () => {
  setup([
    attached([
      { name: "notes.md", text: "/command\r\n<img src=url>\u2028next" },
      { name: "skip.csv", text: "skip,me" },
    ]),
  ]);
  render(form());
  click("Review");
  expect(screen.queryByText(/<img/)).toBeNull();
  click("notes.md");
  expect(screen.getByText(/<img/)).toBeTruthy();
  expect(document.querySelector("img,a")).toBeNull();
  fireEvent.click(screen.getByLabelText("Include notes.md in quote"));
  expect(draft()).toBe("My own draft");
  click("Quote with selected files");
  expect(draft()).toBe(
    "My own draft\n\nComment from Guest (Sam)\n> See details\n>\n> Guest file notes.md\n> /command\n> <img src=url>\n> next",
  );
});
it("does not include guest files by default or when the session changes", () => {
  setup([attached([{ name: "plain.txt", text: "not quoted" }])]);
  render(form());
  click("Review");
  click("plain.txt");
  fireEvent.click(screen.getByLabelText("Include plain.txt in quote"));
  env.generation++;
  click("Quote with selected files");
  expect(screen.getByRole("alert").textContent).toMatch(/changed/);
  expect(draft()).toBe("My own draft");
  env.generation--;
  click("Close");
  click("Review");
  click("Quote in draft");
  expect(draft()).toBe("My own draft\n\nComment from Guest (Sam)\n> See details");
});
it.each([
  { name: "bad.html", text: "hello" },
  { name: "../bad.md", text: "unsafe" },
  { name: "keys.txt", text: "api_key=example" },
  { name: "other.csv", text: "spoof\u202Etext" },
  { name: "large.json", text: "猫".repeat(6000) },
  { name: "notes.md", text: "duplicate" },
  { name: "extra.txt", text: "unsafe", path: "/private" },
])("rejects an invalid guest file batch %#", (file) => {
  setup([attached([{ name: "Notes.md", text: "safe" }, file])]);
  render(form());
  expect(screen.queryByText("Review")).toBeNull();
});
it("never treats other members, ordinary, MCP, foreign, edited or unreadable comments as reviewable", () => {
  const messages = Array.from({ length: 8 }, (_, i) => message(String(i)));
  messages[0].row.sender_user_id = "other";
  messages[1].row.body = { v: 1, text: messages[1].text };
  messages[2].row.body = { ...(messages[2].row.body as object), via_mcp_client: "connected" };
  messages[3].row.thread_id = "other";
  messages[4].row.edited_at = "now";
  messages[5].failed = true;
  messages[6].row.client_nonce = "user";
  messages[7].row.kind = "person";
  setup(messages);
  render(form());
  expect(screen.queryByText("Review")).toBeNull();
});
it("restricts review to one writable, shared, authorized thread", () => {
  const view = render(form({}, false));
  expect(screen.queryByText("Review")).toBeNull();
  for (const props of [
    { readable: false },
    { project_member: false },
    { project_id: "other" },
    { permissions: [] },
    { audience: "single" as const },
  ]) {
    view.rerender(form(props));
    expect(screen.queryByText("Review")).toBeNull();
  }
});
it.each(["account", "profile", "space", "window", "generation", "draft", "moving"] as const)(
  "refuses stale %s after review",
  (key) => {
    render(form());
    click("Review");
    if (key === "generation") env.generation++;
    else if (key === "draft")
      fireEvent.change(screen.getByLabelText("Draft"), { target: { value: "Typed" } });
    else if (key === "moving") setTurnsMoving("thread", true);
    else env[key] = "changed";
    click("Quote in draft");
    expect(screen.getByRole("alert").textContent).toMatch(/changed/);
    expect(draft()).toBe("My own draft");
  },
);
it.each([
  ["api_key=example", "credentials"],
  ["unsafe\u202Etext", "hidden controls"],
  ["x".repeat(66000), "over the 64 KiB"],
])("refuses unsafe or oversized quotes %#", (text, reason) => {
  setup([message("comment", text)]);
  render(form());
  click("Review");
  click("Quote in draft");
  expect(screen.getByRole("alert").textContent).toContain(reason);
  expect(draft()).toBe("My own draft");
});
it("refuses repeated quotes", () => {
  setup([message()], "Comment from Guest (Sam)\n> /plan\n> A second line");
  render(form());
  click("Review");
  click("Quote in draft");
  expect(screen.getByRole("alert").textContent).toMatch(/already/);
});
it("leaves ambiguous IDs out of the tray and forgets decisions after a login change", () => {
  setup([message(), message("comment", "conflicting text")]);
  const view = render(form());
  expect(screen.queryByText("Review")).toBeNull();
  view.unmount();
  setup();
  const second = render(form());
  click("Review");
  click("Dismiss");
  second.unmount();
  env.generation++;
  setup();
  render(form());
  expect(screen.getByText("Review")).toBeTruthy();
});
