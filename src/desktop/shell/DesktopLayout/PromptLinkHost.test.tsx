import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { routeForMistyDeepLink } from "@/routing/deep_links";
import { usePromptReview } from "@/shared/lib/prompt_review";
import { PromptLinkHost } from "./PromptLinkHost";
const env = vi.hoisted(() => ({
  account: "me",
  session: 1,
  space: "space",
  profile: "personal",
  list: vi.fn(),
  models: vi.fn(),
  create: vi.fn(),
  save: vi.fn(),
  suspend: vi.fn(),
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
  setBrowserWebviewsSuspended: env.suspend,
}));
vi.mock("@/features/agents", () => ({
  listPrivateDraftChannels: env.list,
  listPrivateDraftModels: env.models,
  createLinkedPromptDraft: env.create,
  saveAndShowLocalDraft: env.save,
}));
vi.mock("@/features/account", () => ({}));
vi.mock("@/features/settings", () => ({}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.session,
  isAPISessionTransitioning: () => false,
}));
const view = () => (
  <PromptLinkHost account={env.account} space={{ id: env.space, name: "Test Space" }} />
);
const open = (url: string) =>
  routeForMistyDeepLink(
    url,
    () => true,
    () => "/auth",
  );
beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  vi.resetAllMocks();
  Object.assign(env, { account: "me", session: 1, space: "space", profile: "personal" });
  env.list.mockResolvedValue([{ channelId: "c", label: "My agent" }]);
  env.create.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  usePromptReview.setState({ pending: undefined });
});
it("reviews sanitized text without starting a run, looking up agents or routing the prompt", () => {
  expect(open("misty://new?prompt=read%E2%80%8B%20this&repo=team/repo&provider=codex")).toBeNull();
  render(view());
  expect(screen.getByRole("textbox", { name: "Draft" })).toHaveProperty("value", "read this");
  expect(screen.getByText(/Removed one hidden/)).toBeTruthy();
  expect(screen.getByText("https://github.com/team/repo")).toBeTruthy();
  expect(env.list).not.toHaveBeenCalled();
  expect(env.create).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(usePromptReview.getState().pending).toBeUndefined();
  expect(env.suspend).toHaveBeenLastCalledWith(false, "incoming-prompt");
});
it("requires both a chosen destination and explicit creation with edited text", async () => {
  open("misty://open/new?pr=team/repo/13");
  render(view());
  const input = screen.getByRole("textbox", { name: "Draft" });
  expect(input).toHaveProperty("value", "https://github.com/team/repo/pull/13");
  fireEvent.change(input, { target: { value: "edited prompt" } });
  fireEvent.click(screen.getByRole("button", { name: "Choose agent" }));
  const create = await screen.findByRole("button", { name: "Create draft" });
  expect(create).toHaveProperty("disabled", true);
  const picker = screen.getByRole("combobox");
  fireEvent.keyDown(picker, { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "My agent" }));
  expect(env.create).not.toHaveBeenCalled();
  fireEvent.click(create);
  await waitFor(() =>
    expect(env.create).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ channelId: "c" }),
      "edited prompt",
      expect.any(Function),
    ),
  );
  expect(usePromptReview.getState().pending).toBeUndefined();
});
it.each(["account", "space", "profile", "session"] as const)(
  "discards a prompt on %s change",
  (key) => {
    open("misty://new?prompt=test");
    const { rerender } = render(view());
    if (key === "session") env.session++;
    else env[key] = "other";
    rerender(view());
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(usePromptReview.getState().pending).toBeUndefined();
  },
);
it("rejects malformed routes or credentials and leaves ordinary tab creation alone", () => {
  for (const url of ["misty://new", "misty://me:new@new?prompt=bad", "misty://%XZ?prompt=bad"])
    expect(open(url)).toBeNull();
  expect(usePromptReview.getState().pending).toBeUndefined();
});

it("saves only the reviewed text on request before choosing or creating a thread", async () => {
  open("misty://new?prompt=Incoming");
  render(view());
  expect(env.save).not.toHaveBeenCalled();
  fireEvent.change(screen.getByRole("textbox", { name: "Draft" }), {
    target: { value: "Edited locally" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Save local draft" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(env.save).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      account: "me",
      profile: "personal",
      spaceId: "space",
      generation: 1,
    }),
    "Edited locally",
    expect.any(Function),
  );
  expect(env.create).not.toHaveBeenCalled();
  expect(env.list).not.toHaveBeenCalled();
});

async function select(label: string, option: string) {
  fireEvent.keyDown(screen.getByRole("combobox", { name: label }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: option }));
}

it("offers project matches and supported models as suggestions, with no automatic selection or creation", async () => {
  open("misty://new?prompt=Review&repo=team/repo&provider=codex&model=local");
  const repository = { host: "github.com", path: "team/repo", url: "https://github.com/team/repo" };
  const agent = {
    channelId: "private",
    engine: "codex",
    label: "Scout",
    matchedRepository: repository,
  };
  env.list.mockResolvedValue([agent]);
  env.models.mockResolvedValue([{ id: "local", label: "Local model" }]);
  render(view());
  fireEvent.click(screen.getByRole("button", { name: "Choose agent" }));
  expect(await screen.findByText(/matching projects appear first/)).toBeTruthy();
  expect(env.list).toHaveBeenCalledExactlyOnceWith("space", repository);
  const create = screen.getByRole("button", { name: "Create draft" });
  expect(create).toHaveProperty("disabled", true);
  await select("Private agent", "Matches repo / Scout");
  expect(env.models).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Choose local model" }));
  const picker = await screen.findByRole("combobox", { name: "Model for this thread" });
  expect(picker.textContent).toContain("Keep agent settings");
  await select("Model for this thread", "Local model (suggested)");
  expect(env.create).not.toHaveBeenCalled();
  fireEvent.click(create);
  await waitFor(() =>
    expect(env.create).toHaveBeenCalledExactlyOnceWith(
      agent,
      "Review",
      expect.any(Function),
      "local",
    ),
  );
});

it("resets model choices when the private destination changes and preserves text-only local save", async () => {
  open("misty://new?prompt=Review&pr=https://gitlab.com/org/nested/repo/-/merge_requests/27");
  env.list.mockResolvedValue([
    { channelId: "a", engine: "codex", label: "One" },
    { channelId: "b", engine: "claude", label: "Two" },
  ]);
  env.models.mockResolvedValue([{ id: "fine", label: "Fine" }]);
  render(view());
  fireEvent.click(screen.getByRole("button", { name: "Choose agent" }));
  await screen.findByRole("combobox", { name: "Private agent" });
  expect(env.list).toHaveBeenCalledExactlyOnceWith(
    "space",
    expect.objectContaining({ host: "gitlab.com", path: "org/nested/repo" }),
  );
  await select("Private agent", "One");
  fireEvent.click(screen.getByRole("button", { name: "Choose local model" }));
  await screen.findByRole("combobox", { name: "Model for this thread" });
  await select("Model for this thread", "Fine");
  await select("Private agent", "Two");
  expect(screen.queryByRole("combobox", { name: "Model for this thread" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Save local draft" }));
  await waitFor(() =>
    expect(env.save).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ spaceId: "space" }),
      "Review\n\nhttps://gitlab.com/org/nested/repo/-/merge_requests/27",
      expect.any(Function),
    ),
  );
  expect(env.create).not.toHaveBeenCalled();
});

it("does not adopt a suggested model just because a CLI is available", async () => {
  open("misty://new?prompt=text&model=local&provider=claudeagent");
  const agent = { channelId: "a", engine: "claude", label: "One" };
  env.list.mockResolvedValue([agent]);
  env.models.mockResolvedValue([{ id: "local", label: "Supported" }]);
  render(view());
  fireEvent.click(screen.getByRole("button", { name: "Choose agent" }));
  await screen.findByRole("combobox", { name: "Private agent" });
  await select("Private agent", "One");
  fireEvent.click(screen.getByRole("button", { name: "Choose local model" }));
  await screen.findByRole("combobox", { name: "Model for this thread" });
  expect(env.create).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Create draft" }));
  await waitFor(() =>
    expect(env.create).toHaveBeenCalledExactlyOnceWith(agent, "text", expect.any(Function)),
  );
});

it("does not accept or disclose late model results after a profile switch", async () => {
  open("misty://new?prompt=draft");
  env.list.mockResolvedValue([{ channelId: "a", engine: "codex", label: "One" }]);
  env.models.mockImplementationOnce(async () => {
    env.profile = "other";
    return [{ id: "id", label: "private model" }];
  });
  render(view());
  fireEvent.click(screen.getByRole("button", { name: "Choose agent" }));
  await screen.findByRole("combobox", { name: "Private agent" });
  await select("Private agent", "One");
  fireEvent.click(screen.getByRole("button", { name: "Choose local model" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.queryByText("private model")).toBeNull();
  expect(env.create).not.toHaveBeenCalled();
  expect(env.save).not.toHaveBeenCalled();
});
