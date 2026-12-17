import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { libraryShareLink } from "@/shared/lib/library_share_route";
import { MyLibrary } from "./MyLibrary";
import { FileSharing } from "./PersonalFileSharing";
import { useNamedGrants } from "./use_named_grants";
import { copyArtifactLink, expiringSoon } from "./artifact_links";
import type { NamedGrant } from "./personal_library";
import type { Artifact } from "./artifact_types";

const mock = vi.hoisted(() => ({
  account: "recipient",
  epoch: 1,
  get: vi.fn(),
  blob: vi.fn(),
  clip: vi.fn(),
  events: new Set<(event: { action: string }) => void>(),
}));
vi.mock("@/api/client", () => ({
  APIRequestError: class extends Error {},
  readAPISessionGeneration: () => mock.epoch,
  assertStableAPISession: (expected: number) => {
    if (mock.epoch !== expected) throw Error("changed");
  },
}));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => mock.epoch,
  readAPIAccountId: () => mock.account,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
  apiSessionInvalidEvent: "test:signout",
}));
vi.mock("@/api/realtime/realtime_extras", () => ({
  onRealtimeMessage: (_name: string, handle: (event: { action: string }) => void) => {
    mock.events.add(handle);
    return () => mock.events.delete(handle);
  },
  onRealtimeConnection: () => () => {},
}));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: mock.get }));
vi.mock("@/features/spaces/api/artifacts", () => ({}));
vi.mock("@/features/spaces/api/protected_download", () => ({ fetchProtectedBlob: mock.blob }));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({ useSpacesStore: vi.fn() }));
vi.mock("./LibraryZipButton", () => ({ LibraryZipButton: () => null }));
vi.mock("./artifact_events", () => ({}));
vi.mock("@/shared/lib/file_pick", () => ({ pickFile: vi.fn() }));

const id = "f12e6d5b-b2be-45ab-ad27-8b61f0d41184";
const row: NamedGrant = {
  id,
  name: "planning.txt",
  mime: "text/plain",
  size: 12,
  owner_id: "owner",
  recipient_id: "recipient",
  owner_name: "ana",
  recipient_name: "lee",
  pinned: true,
  version: 2,
};
const file = { id: "owner-file", name: "planning.txt", current_version: 2 } as Artifact;
let rows: NamedGrant[];
const button = (name: string) => screen.getByRole("button", { name });
const renderLibrary = () =>
  render(
    <TooltipProvider>
      <MyLibrary initialGrant={id} />
    </TooltipProvider>,
  );
const renderOwner = () => {
  mock.account = "owner";
  render(
    <TooltipProvider>
      <FileSharing item={file} version={2} />
    </TooltipProvider>,
  );
};
beforeEach(() => {
  vi.clearAllMocks();
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};
  mock.epoch = 1;
  mock.account = "recipient";
  mock.events.clear();
  rows = [row];
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText: mock.clip },
    configurable: true,
  });
  mock.blob.mockResolvedValue(new Blob(["private text"]));
  mock.get.mockImplementation(async (path: string, opts: RequestInit) => {
    if (opts.method === "DELETE") return { revoked: true };
    if (opts.method === "PATCH" && path === "/library/grants/" + id) {
      const ttl = JSON.parse(String(opts.body)).ttl_seconds;
      const grant = {
        ...row,
        expires_at: ttl === 0 ? null : new Date(Date.now() + ttl * 1000).toISOString(),
      };
      rows = [grant];
      return grant;
    }
    if (path.startsWith("/library/personal?")) return { artifacts: [] };
    if (path === "/library/shared" || path === "/library/personal/owner-file/grants") return rows;
    if (path === "/library/personal/owner-file/grants/expiring" && opts.method === "POST")
      return { ...row, expires_at: new Date(Date.now() + 604800000).toISOString() };
    throw Error("Unexpected route");
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  Reflect.deleteProperty(navigator, "clipboard");
});
it("resolves only the current recipient’s active share before preview and drops it on revocation", async () => {
  renderLibrary();
  expect(await screen.findByText("private text")).toBeTruthy();
  expect(mock.blob).toHaveBeenCalledExactlyOnceWith("/library/shared/" + id + "/content", {
    signal: expect.any(AbortSignal),
    cache: "no-store",
  });
  expect(mock.clip).not.toHaveBeenCalled();
  fireEvent.click(button("Copy private link for planning.txt"));
  await waitFor(() =>
    expect(mock.clip).toHaveBeenCalledExactlyOnceWith("misty://open/home/library?share=" + id),
  );
  rows = [];
  act(() => mock.events.forEach((event) => event({ action: "library.changed" })));
  await screen.findByText(/This link expired/);
  expect(screen.queryByText("private text")).toBeNull();
  expect(mock.blob).toHaveBeenCalledOnce();
});
it.each([
  { recipient_id: "different" },
  { id: "f12e6d5b-b2be-45ab-ad27-8b61f0d41185" },
  { expires_at: "bad" },
  { expires_at: "2001-01-01T00:00:00Z" },
])("leaves an unmatched or inactive share closed (%j)", async (override) => {
  rows = [{ ...row, ...override }];
  renderLibrary();
  await screen.findByText(/This link expired/);
  expect(mock.blob).not.toHaveBeenCalled();
  expect(mock.clip).not.toHaveBeenCalled();
});
it("invalidates even a displayed version when switching accounts", async () => {
  renderLibrary();
  await screen.findByText("private text");
  mock.epoch++;
  act(() => window.dispatchEvent(new Event("test:signout")));
  expect(screen.queryByText("private text")).toBeNull();
  expect(mock.blob.mock.calls[0][1].signal.aborted).toBe(true);
});
it("aborts the current preview exactly at expiration, even while refresh is pending", async () => {
  vi.useFakeTimers();
  rows = [{ ...row, expires_at: new Date(Date.now() + 1300).toISOString() }];
  const result = renderHook(() => useNamedGrants("received"));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const signal = result.result.current.snapshot?.signal;
  expect(signal?.aborted).toBe(false);
  mock.get.mockImplementationOnce(() => new Promise(() => {}));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1299);
  });
  expect(signal?.aborted).toBe(false);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1);
  });
  expect(signal?.aborted).toBe(true);
  expect(result.result.current.snapshot).toBeUndefined();
});
it("does not copy malformed, stale or foreign grant IDs", async () => {
  const gate = new AbortController();
  expect(libraryShareLink(id + "?api_key=bad")).toBeUndefined();
  await expect(copyArtifactLink(row, 1, gate.signal, true)).rejects.toThrow();
  await expect(copyArtifactLink(row, 0, gate.signal, false)).rejects.toThrow();
  gate.abort();
  await expect(copyArtifactLink(row, 1, gate.signal, false)).rejects.toThrow();
  expect(mock.clip).not.toHaveBeenCalled();
});
it("retains the donor's inclusive seven-day window without treating permanent grants as expiring", () => {
  for (const ms of [-1, 0, 1, 604800000, 604800001]) {
    expect(expiringSoon({ ...row, expires_at: new Date(ms).toISOString() }, 0)).toBe(
      ms > 0 && ms <= 604800000,
    );
  }
  expect(expiringSoon(row)).toBe(false);
});
it("requires a recipient and share action, defaults to seven days and does not copy or post", async () => {
  rows = [];
  renderOwner();
  await screen.findByText("Only you have access");
  expect(button("Share").hasAttribute("disabled")).toBe(true);
  fireEvent.change(screen.getByLabelText("Recipient username"), { target: { value: "@lee" } });
  fireEvent.click(button("Share"));
  await waitFor(() =>
    expect(mock.get).toHaveBeenCalledWith("/library/personal/owner-file/grants/expiring", {
      method: "POST",
      body: JSON.stringify({ username: "lee", pinned_version: 2, ttl_seconds: 604800 }),
    }),
  );
  expect(mock.clip).not.toHaveBeenCalled();
  expect(mock.get.mock.calls.filter(([, init]) => init.method === "POST")).toHaveLength(1);
});
it("gives the owner copy and confirmed revoke for only this recipient", async () => {
  renderOwner();
  fireEvent.click(await screen.findByRole("button", { name: "Copy private link for @lee" }));
  expect(mock.clip).toHaveBeenCalledExactlyOnceWith(libraryShareLink(id));
  fireEvent.click(button("Revoke"));
  const dialog = await screen.findByRole("alertdialog");
  expect(mock.get.mock.calls.some(([, init]) => init.method === "DELETE")).toBe(false);
  fireEvent.click(within(dialog).getByRole("button", { name: "Revoke" }));
  await waitFor(() =>
    expect(mock.get).toHaveBeenCalledWith("/library/grants/" + id, { method: "DELETE" }),
  );
});

it("saves a different duration for a reviewed grant and refreshes the row", async () => {
  renderOwner();
  fireEvent.click(await screen.findByRole("button", { name: "Edit expiration for @lee" }));
  const dialog = within(screen.getByRole("dialog"));
  fireEvent.keyDown(dialog.getByRole("combobox", { name: "Link expires" }), { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("option", { name: "1 day" }));
  expect(mock.get.mock.calls.some(([, init]) => init.method === "PATCH")).toBe(false);
  fireEvent.click(dialog.getByRole("button", { name: "Save expiration" }));
  await waitFor(() =>
    expect(mock.get).toHaveBeenCalledWith("/library/grants/" + id, {
      method: "PATCH",
      body: JSON.stringify({ ttl_seconds: 86400 }),
    }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await screen.findByText(/Version 2. Expires/);
});
it("does not revoke a recipient's access from a pending dialog after an account change", async () => {
  renderOwner();
  fireEvent.click(await screen.findByRole("button", { name: "Revoke" }));
  const dialog = await screen.findByRole("alertdialog");
  mock.epoch++;
  fireEvent.click(within(dialog).getByRole("button", { name: "Revoke" }));
  await screen.findByRole("alert");
  expect(mock.get.mock.calls.some(([, init]) => init.method === "DELETE")).toBe(false);
});
