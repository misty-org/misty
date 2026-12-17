import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { GuestLinksController } from "./GuestLinksController";
import { createGuestSession, guestTarget } from "./guest_links";
import type { AgentThreadRow } from "./thread_types";

const env = vi.hoisted(() => ({
  request: vi.fn(),
  copy: vi.fn(),
  account: "me",
  profile: "main",
  windowId: "window",
  space: "team",
  epoch: 1,
  base: "https://workspace.example.org/v1",
  enabled: true,
}));
vi.mock("@/api/client/request", () => ({ apiRequest: env.request }));
vi.mock("@/api/deployment/server_choice", () => ({
  currentAPIBase: () => env.base,
  useServerChoice: { subscribe: () => () => {} },
}));
vi.mock("@/features/app-windows", () => ({
  currentWindowId: () => env.windowId,
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.epoch,
  isAPISessionTransitioning: () => false,
  apiSessionInvalidEvent: "invalid-session",
}));
const scope = {
  spaceId: "team",
  channelId: "chat",
  threadId: "thread",
  account: "me",
  administrator: false,
};
const endpoint = "/spaces/team/conversations/chat/agent-threads/thread/guest-links";
const listing = endpoint + "?browser_view=1";
const settings = "/spaces/team/guest-links/settings";
const token = "view_" + "a".repeat(43);
const url = "https://workspace.example.org/guest#" + token;
const options = { label: "QA", scope: "read", expiresInSeconds: 3600 } as const;
function link() {
  return {
    id: "guest_link",
    space_id: "team",
    conversation_id: "chat",
    thread_id: "thread",
    created_by: "me",
    created_at: new Date().toISOString(),
    label: "QA",
    scope: "read",
    expires_at: new Date(Date.now() + 3600000).toISOString(),
    use_count: 0,
  };
}
const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
const clipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const button = (name: string) => screen.getByRole("button", { name });
function dialog(administrator = false) {
  return render(
    <GuestLinksController
      target={{ ...scope, administrator }}
      spaceName="Team"
      threadName="Release"
      onClose={vi.fn()}
    />,
  );
}
beforeEach(() => {
  vi.resetAllMocks();
  HTMLElement.prototype.scrollIntoView = vi.fn();
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: env.copy },
  });
  Object.assign(env, {
    account: "me",
    profile: "main",
    windowId: "window",
    space: "team",
    epoch: 1,
    base: "https://workspace.example.org/v1",
    enabled: true,
  });
  env.request.mockImplementation(async (path: string, init: RequestInit) => {
    if (path === listing && init.method === "GET") return { links: [], browser_view: true };
    if (path === settings && init.method === "GET") return { enabled: env.enabled };
    if (path === settings && init.method === "PUT") {
      const { enabled } = JSON.parse(String(init.body));
      env.enabled = enabled;
      return { enabled };
    }
    if (path === endpoint && init.method === "POST") {
      const { scope, label, expires_in_seconds } = JSON.parse(String(init.body));
      return {
        link: {
          ...link(),
          scope,
          label,
          expires_at: new Date(Date.now() + expires_in_seconds * 1000).toISOString(),
        },
        token,
      };
    }
    if (path === endpoint + "/guest_link" && init.method === "DELETE") return;
    throw Error("Unexpected API");
  });
  env.copy.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  if (scroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", scroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
  if (clipboard) Object.defineProperty(navigator, "clipboard", clipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
  for (const [path, init] of env.request.mock.calls) {
    expect(init.cache).toBe("no-store");
    expect(JSON.stringify([path, init])).not.toContain(token);
  }
});
async function choose(name: string, label: string) {
  fireEvent.keyDown(screen.getByLabelText(name), { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: label }));
}
it("offers guest links only to the maker and Space administrators with access to shared agent threads", () => {
  const space = { id: "team", name: "Team" };
  const channel = {
    id: "chat",
    space_id: "team",
    audience: "space" as const,
    kind: "agent",
    agent_id: "agent",
    participants: [],
    created_at: "",
    title: "Chat",
    permissions: ["messages.write"],
    readable: true,
  };
  const thread = {
    id: "thread",
    conversation_id: "chat",
    space_id: "team",
    maker_user_id: "me",
  } as AgentThreadRow;
  expect(guestTarget("me", space, channel, thread)).toEqual(scope);
  expect(guestTarget("other", space, channel, thread)).toBeUndefined();
  expect(guestTarget("other", { ...space, role: "owner" }, channel, thread)?.administrator).toBe(
    true,
  );
  expect(
    guestTarget("other", { ...space, permissions: ["administrator"] }, channel, thread)
      ?.administrator,
  ).toBe(true);
  expect(guestTarget("me", { ...space, is_personal: true }, channel, thread)).toBeUndefined();
  expect(guestTarget("me", undefined, channel, thread)).toBeUndefined();
  for (const patch of [
    { audience: "single" as const },
    { audience: "direct" as const },
    { space_id: "other" },
    { project_member: false },
    { permissions: [] },
    { archived_at: "now" },
    { readable: false },
    { id: "personal_agent_X" },
  ])
    expect(guestTarget("me", space, { ...channel, ...patch }, thread)).toBeUndefined();
  for (const patch of [
    { imported: true },
    { importing: true },
    { space_id: "other" },
    { conversation_id: "elsewhere" },
    { id: "agent_mention_x" },
  ])
    expect(guestTarget("me", space, channel, { ...thread, ...patch })).toBeUndefined();
});
it("creates only after review, copies manually and revokes only after confirmation", async () => {
  dialog();
  await screen.findByRole("button", { name: "Review link" });
  expect(env.request.mock.calls.map((call) => call[0])).toEqual([listing, settings]);
  expect(screen.queryByRole("button", { name: "Disable links for Space" })).toBeNull();
  await choose("Guest access", "Read and comment");
  await choose("Expires after", "7 days");
  fireEvent.change(screen.getByRole("textbox", { name: "Link name (optional)" }), {
    target: { value: "QA" },
  });
  fireEvent.click(button("Review link"));
  expect(screen.getByText("Read and comment for 7 days")).toBeTruthy();
  expect(screen.getByText(/Comments never start/)).toBeTruthy();
  expect(env.request).toHaveBeenCalledTimes(2);
  fireEvent.click(button("Back"));
  expect(env.request).toHaveBeenCalledTimes(2);
  fireEvent.click(button("Review link"));
  fireEvent.click(button("Create link"));
  const copy = await screen.findByRole("button", { name: "Copy guest link" });
  expect(env.request).toHaveBeenCalledTimes(3);
  expect(env.request).toHaveBeenLastCalledWith(
    endpoint,
    expect.objectContaining({
      method: "POST",
      body: JSON.stringify({
        browser_view: true,
        label: "QA",
        scope: "comment",
        expires_in_seconds: 604800,
      }),
    }),
  );
  expect(env.copy).not.toHaveBeenCalled();
  expect(document.body.innerHTML).not.toContain(token);
  fireEvent.click(copy);
  await screen.findByText("Guest link copied");
  expect(env.copy).toHaveBeenCalledExactlyOnceWith(url);
  fireEvent.click(button("Revoke QA"));
  expect(env.request).toHaveBeenCalledTimes(3);
  fireEvent.click(button("Revoke link"));
  await screen.findByText(/Read and comment \/ Revoked/);
  expect(env.request).toHaveBeenLastCalledWith(
    endpoint + "/guest_link",
    expect.objectContaining({ method: "DELETE" }),
  );
  expect(screen.queryByRole("button", { name: /Copy/ })).toBeNull();
});
it("requires an administrator to review both Space changes independently", async () => {
  env.enabled = false;
  const view = dialog();
  await screen.findByText(/Space administrator can enable/);
  expect(screen.queryByRole("button", { name: "Enable links for Space" })).toBeNull();
  view.unmount();
  dialog(true);
  fireEvent.click(await screen.findByRole("button", { name: "Enable links for Space" }));
  expect(env.enabled).toBe(false);
  fireEvent.click(button("Enable links"));
  await screen.findByRole("button", { name: "Review link" });
  expect(env.enabled).toBe(true);
  fireEvent.click(button("Disable links for Space"));
  expect(screen.getByText(/permanently revokes/)).toBeTruthy();
  expect(env.enabled).toBe(true);
  fireEvent.click(button("Disable links"));
  await screen.findByRole("button", { name: "Enable links for Space" });
  expect(env.enabled).toBe(false);
  expect(
    env.request.mock.calls.filter(([, init]) => init.method === "PUT").map(([, init]) => init.body),
  ).toEqual(['{"enabled":true}', '{"enabled":false}']);
});
it("withholds confirmation from an older server or denied environment and never reflects server data", async () => {
  env.request.mockResolvedValueOnce({ links: [] });
  env.request.mockRejectedValueOnce(Error(token));
  dialog(true);
  await screen.findByText(/Update the Misty server/);
  fireEvent.click(button("Try again"));
  await screen.findByText(/Restricted threads/);
  expect(document.body.innerHTML).not.toContain(token);
  expect(screen.queryByRole("button", { name: "Review link" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Enable links for Space" })).toBeNull();
  expect(env.request.mock.calls.map((call) => call[0])).toEqual([listing, listing]);
});
it("only permits active owned links and rejects unsanctioned settings and expiry changes", async () => {
  const session = createGuestSession(scope);
  env.request.mockResolvedValueOnce({
    browser_view: true,
    links: [{ ...link(), created_by: "admin" }],
  });
  const state = await session.load();
  expect(state.links[0]?.canRevoke).toBe(false);
  await expect(session.revoke("guest_link")).rejects.toThrow();
  await expect(session.revoke("guest_other")).rejects.toThrow();
  await expect(session.setEnabled(false)).rejects.toThrow();
  await expect(session.create({ ...options, expiresInSeconds: 0 })).rejects.toThrow();
  await expect(session.copy()).rejects.toThrow();
  expect(env.request).toHaveBeenCalledTimes(2);
});
it.each([
  { thread_id: "other" },
  { space_id: "other" },
  { conversation_id: "other" },
  { created_by: "other" },
  { scope: "comment" },
  { expires_at: "" },
  { expires_at: new Date(Date.now() + 604800000).toISOString() },
])("rejects the wrong response %o", async (patch) => {
  const session = createGuestSession(scope);
  await session.load();
  env.request.mockResolvedValueOnce({ link: { ...link(), ...patch }, token });
  await expect(session.create(options)).rejects.toThrow();
  await expect(session.copy()).rejects.toThrow();
  expect(env.copy).not.toHaveBeenCalled();
});
it.each(["view_/fragment", "other_" + token, token + "?extra"])(
  "refuses a malformed bearer fragment",
  async (wrong) => {
    const session = createGuestSession(scope);
    await session.load();
    env.request.mockResolvedValueOnce({ link: link(), token: wrong });
    await expect(session.create(options)).rejects.toThrow();
    await expect(session.copy()).rejects.toThrow();
  },
);
it.each([
  { account: "another" },
  { space: "other" },
  { epoch: 2 },
  { profile: "other" },
  { windowId: "other" },
  { base: "https://other.example/v1" },
])("drops a late create result after %o", async (patch) => {
  const session = createGuestSession(scope);
  await session.load();
  env.request.mockImplementationOnce(async () => {
    Object.assign(env, patch);
    return { link: link(), token };
  });
  await expect(session.create(options)).rejects.toThrow();
  await expect(session.copy()).rejects.toThrow();
  expect(env.copy).not.toHaveBeenCalled();
});
it("refuses insecure and credential-bearing base URLs", async () => {
  for (const base of [
    "http://example.org",
    "https://bad@host.example",
    "javascript:void(0)",
    "https://example.org/v1?token=abc",
  ]) {
    env.base = base;
    await expect(createGuestSession(scope).load()).rejects.toThrow();
  }
  expect(env.request).not.toHaveBeenCalled();
});
it("does not retain a secret across sessions and allows explicit retries after clipboard failure", async () => {
  const session = createGuestSession(scope);
  await session.load();
  await session.create(options);
  env.copy.mockRejectedValueOnce(Error(token));
  await expect(session.copy()).rejects.toThrow(/Check clipboard/);
  await session.copy();
  session.dispose();
  await expect(session.copy()).rejects.toThrow();
  const other = createGuestSession(scope);
  env.request.mockResolvedValueOnce({ browser_view: true, links: [link()] });
  await other.load();
  await expect(other.copy()).rejects.toThrow();
  expect(env.copy).toHaveBeenCalledTimes(2);
});
