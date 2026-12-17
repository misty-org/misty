import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation, useParams } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import AgentDraftPage from "./AgentDraftPage";

const api = vi.hoisted(() => ({
  account: "alex",
  profile: "profile",
  space: "a",
  generation: 4,
  visible: true,
  invoke: vi.fn(),
  list: vi.fn(),
  channels: vi.fn(),
  computers: vi.fn(),
  create: vi.fn(),
  open: vi.fn(),
}));
vi.mock("@/features/agents", async () => {
  const drafts = await import("@/features/agents/conversations/ask/draft_records");
  return {
    ...drafts,
    useAgentAccountId: () => api.account,
    listLocalAgentDraftTargets: api.list,
    listPrivateDraftChannels: api.channels,
    listPrivateDraftComputers: api.computers,
    createLinkedPromptDraft: api.create,
    draftRequestForLocalAgent: api.open,
  };
});
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["claude", "codex"],
  ENGINE_NAMES: { claude: "Claude Code", codex: "Codex" },
}));
vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: api.space, name: "Private lab" }),
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: api.profile }),
  spaceWindow: () => ({ spaceId: api.space }),
  useProfileWindowStore: (pick: (state: unknown) => unknown) =>
    pick({ profile: { id: api.profile } }),
  useWorkspaceViewShown: () => api.visible,
}));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "invalid",
  readAPIAccountId: () => api.account,
  readAPISessionGeneration: () => api.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/native/invoke", () => ({ invoke: api.invoke }));

const id = "438626b0-eb1a-4a11-85d6-fd6a2d8d7212";
const route = "/draft/" + id;
const original = {
  id,
  revision: "3f9d4a31-c73b-4da7-9b92-eb896b469986",
  savedAt: 1740000000000,
  text: "private unsent text",
};
const owner = { account: "alex", profile: "profile", spaceId: "a" };
const target = {
  spaceId: "a",
  channelId: "c",
  threadId: "t",
  agentId: "agent",
  agentName: "Local",
  threadName: "My thread",
};
const channel = {
  spaceId: "a",
  channelId: "c",
  agentId: "agent",
  projectId: "p",
  label: "Local agent",
};
let row: typeof original | undefined;
const originalScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
const clipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const write = vi.fn();
beforeEach(() => {
  vi.resetAllMocks();
  HTMLElement.prototype.scrollIntoView = vi.fn();
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: write },
  });
  Object.assign(api, {
    account: "alex",
    profile: "profile",
    space: "a",
    generation: 4,
    visible: true,
  });
  row = { ...original };
  api.list.mockResolvedValue([target, { ...target, spaceId: "b", agentName: "Wrong" }]);
  api.channels.mockResolvedValue([channel]);
  api.invoke.mockImplementation(async (command, { owner: requested, operation }) => {
    expect(command).toBe("agent_local_drafts");
    if (JSON.stringify(requested) !== JSON.stringify(owner)) throw Error("DRAFT_MISSING");
    if (operation.action === "list")
      return row ? [{ id: row.id, preview: row.text, savedAt: row.savedAt }] : [];
    if (operation.action === "read") {
      if (!row || operation.id !== row.id) throw Error("DRAFT_MISSING");
      return row;
    }
    if (operation.action === "create") {
      row = { ...original, text: operation.text };
      return row;
    }
    if (operation.revision !== row?.revision) throw Error("DRAFT_CONFLICT");
    if (operation.action === "update") {
      row = { ...original, text: operation.text, revision: "0f470a6d-15ee-4713-9a44-9ebb14cc26ed" };
      return row;
    }
    if (operation.action === "discard") {
      row = undefined;
      return null;
    }
    throw Error("Unexpected operation");
  });
});
afterEach(() => {
  cleanup();
  if (originalScroll)
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", originalScroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
  if (clipboard) Object.defineProperty(navigator, "clipboard", clipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
});
function View() {
  const location = useLocation();
  const { draftId } = useParams();
  return (
    <>
      <output data-testid="path">{location.pathname + location.search}</output>
      <AgentDraftPage key={draftId} id={draftId} />
    </>
  );
}
const page = (path = route) => (
  <MemoryRouter initialEntries={[path]}>
    <Routes>
      <Route path="/draft/:draftId?" element={<View />} />
    </Routes>
  </MemoryRouter>
);
const button = (name: string) => screen.getByRole("button", { name });
const input = () => screen.getByRole("textbox", { name: "Prompt" }) as HTMLTextAreaElement;
const select = async (label: string, option: string) => {
  fireEvent.keyDown(await screen.findByLabelText(label), { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: option }));
};

it("creates, links, edits and resumes an unsent draft without any agent or server action", async () => {
  row = undefined;
  const first = render(page("/draft"));
  await screen.findByText("No saved drafts in this Space.");
  fireEvent.change(input(), { target: { value: original.text } });
  fireEvent.keyDown(input(), { key: "Enter" });
  expect(api.invoke).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(input(), { key: "s", metaKey: true });
  await screen.findByRole("button", { name: "Copy local draft link" });
  expect(screen.getByTestId("path").textContent).toBe(route);
  expect(api.invoke).toHaveBeenCalledWith("agent_local_drafts", {
    owner,
    operation: { action: "create", text: original.text },
  });
  fireEvent.click(button("Copy local draft link"));
  await waitFor(() => expect(write).toHaveBeenCalledExactlyOnceWith("misty://open" + route));
  await waitFor(() => expect(input().disabled).toBe(false));
  fireEvent.change(input(), { target: { value: "A changed prompt" } });
  expect(button("Copy local draft link").hasAttribute("disabled")).toBe(true);
  fireEvent.click(button("Save changes"));
  await waitFor(() => expect(row?.text).toBe("A changed prompt"));
  first.unmount();
  render(page());
  await screen.findByDisplayValue("A changed prompt");
  expect(api.open).not.toHaveBeenCalled();
  expect(api.list).not.toHaveBeenCalled();
  expect(api.create).not.toHaveBeenCalled();
  expect(api.channels).not.toHaveBeenCalled();
});

it("requires a private selection and explicit confirmation before promoting into a new empty thread", async () => {
  render(page());
  fireEvent.click(await screen.findByRole("button", { name: "New private thread" }));
  await screen.findByLabelText("Private agent");
  expect(api.create).not.toHaveBeenCalled();
  expect(button("Create empty thread").hasAttribute("disabled")).toBe(true);
  await select("Private agent", "Local agent");
  expect(api.create).not.toHaveBeenCalled();
  fireEvent.click(button("Create empty thread"));
  await waitFor(() =>
    expect(api.create).toHaveBeenCalledExactlyOnceWith(
      channel,
      original.text,
      expect.any(Function),
    ),
  );
  expect(api.open).not.toHaveBeenCalled();
  expect(row).toEqual(original);
});

it("starts blank, then filters approved private agents by local CLI and checks the chosen computer only on demand", async () => {
  const codex = { ...channel, engine: "codex", channelId: "codex-agent" };
  api.channels.mockResolvedValue([
    { ...channel, label: "Other provider", engine: "claude" },
    codex,
    { ...channel, spaceId: "elsewhere", label: "Other Space", engine: "codex" },
  ]);
  api.computers.mockResolvedValue([{ value: "studio", label: "Office Mac" }]);
  render(page("/draft"));
  fireEvent.click(await screen.findByRole("button", { name: "New private thread" }));
  await select("Local CLI", "Codex");
  fireEvent.keyDown(await screen.findByLabelText("Private agent"), { key: "Enter" });
  expect(screen.queryByRole("option", { name: /Other/ })).toBeNull();
  fireEvent.click(await screen.findByRole("option", { name: "Local agent" }));
  expect(api.computers).not.toHaveBeenCalled();
  fireEvent.click(button("Choose computer"));
  await select("Approved computer", "Office Mac");
  expect(api.computers).toHaveBeenCalledExactlyOnceWith(codex, expect.any(Function));
  expect(button("Create empty thread").hasAttribute("disabled")).toBe(true);
  fireEvent.change(input(), { target: { value: "Plan privately" } });
  expect(api.create).not.toHaveBeenCalled();
  fireEvent.click(button("Create empty thread"));
  await waitFor(() =>
    expect(api.create).toHaveBeenCalledExactlyOnceWith(
      codex,
      "Plan privately",
      expect.any(Function),
      undefined,
      "studio",
    ),
  );
  expect(api.invoke).toHaveBeenCalledExactlyOnceWith("agent_local_drafts", {
    owner,
    operation: { action: "list" },
  });
  expect(input().value).toBe("Plan privately");
});

it("clears the computer choice when changing the CLI or Space", async () => {
  api.channels.mockResolvedValue([
    { ...channel, label: "Planner", engine: "claude" },
    { ...channel, label: "Reviewer", channelId: "other", engine: "codex" },
  ]);
  api.computers.mockResolvedValue([{ value: "office", label: "Office Mac" }]);
  const view = render(page());
  fireEvent.click(await screen.findByRole("button", { name: "New private thread" }));
  await select("Private agent", "Planner / Claude Code");
  fireEvent.click(button("Choose computer"));
  await select("Approved computer", "Office Mac");
  await select("Local CLI", "Codex");
  expect(screen.queryByLabelText("Approved computer")).toBeNull();
  expect(button("Create empty thread").hasAttribute("disabled")).toBe(true);
  await select("Private agent", "Reviewer");
  api.space = "other";
  view.rerender(page());
  await waitFor(() => expect(screen.queryByLabelText("Private agent")).toBeNull());
  expect(api.create).not.toHaveBeenCalled();
});

it("opens a copy in an existing private composer and preserves it when the destination has a draft", async () => {
  api.open.mockRejectedValueOnce(Error("Finish or stash the existing draft first."));
  render(page());
  fireEvent.click(await screen.findByRole("button", { name: "Choose private thread" }));
  await select("Private thread", "Local / My thread");
  expect(api.open).not.toHaveBeenCalled();
  fireEvent.click(button("Open unsent draft"));
  await screen.findByText(/Finish or stash/);
  expect(api.open).toHaveBeenCalledExactlyOnceWith(target, original.text, expect.any(Function));
  expect(input().value).toBe(original.text);
  expect(api.create).not.toHaveBeenCalled();
});

it("refuses stale promotion and concurrent edits without losing typed input", async () => {
  render(page());
  fireEvent.click(await screen.findByRole("button", { name: "Choose private thread" }));
  await select("Private thread", "Local / My thread");
  row = { ...original, text: "Other window", revision: "0f470a6d-15ee-4713-9a44-9ebb14cc26ed" };
  fireEvent.click(button("Open unsent draft"));
  await screen.findByText(/saved draft changed/);
  expect(api.open).not.toHaveBeenCalled();
  fireEvent.change(input(), { target: { value: "local edits" } });
  fireEvent.click(button("Save changes"));
  await screen.findByText(/Save a copy to keep/);
  expect(input().value).toBe("local edits");
  expect(row.text).toBe("Other window");
});

it("requires confirmation before discarding the selected revision", async () => {
  render(page());
  fireEvent.click(await screen.findByRole("button", { name: "Discard local draft" }));
  const dialog = within(await screen.findByRole("alertdialog"));
  expect(row).toBeDefined();
  fireEvent.click(dialog.getByRole("button", { name: "Discard" }));
  await waitFor(() => expect(row).toBeUndefined());
  await screen.findByText("No saved drafts in this Space.");
  expect(screen.getByTestId("path").textContent).toBe("/draft");
});
it.each(["account", "profile", "space"] as const)(
  "does not expose late reads after switching %s",
  async (field) => {
    let finish!: (value: unknown) => void;
    api.invoke.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    const { rerender } = render(page());
    api[field] = "other";
    rerender(page());
    await act(async () => finish(original));
    await screen.findByText(/unavailable in this Space/);
    expect(screen.queryByDisplayValue(original.text)).toBeNull();
  },
);
it("does not expose host errors or save a plaintext fallback when secure storage is unavailable", async () => {
  api.invoke.mockRejectedValueOnce(Error("sensitive host output"));
  render(page());
  await screen.findByText(/Couldn’t access encrypted drafts/);
  expect(screen.queryByText(/sensitive host/)).toBeNull();
  expect(api.invoke).toHaveBeenCalledTimes(1);
});
