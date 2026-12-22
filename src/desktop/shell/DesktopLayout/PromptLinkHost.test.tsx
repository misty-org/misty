import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { routeForMistyDeepLink } from "@/routing/deep_links";
import { usePromptReview } from "@/shared/lib/prompt_review";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import { PromptLinkHost } from "./PromptLinkHost";
const env = vi.hoisted(() => ({
  account: "me",
  session: 1,
  space: "space",
  profile: "personal",
  list: vi.fn(),
  open: vi.fn(),
  suspend: vi.fn(),
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  spaceWindow: () => ({ spaceId: env.space }),
  setBrowserWebviewsSuspended: env.suspend,
}));
vi.mock("@/features/spaces", async () => import("@/features/spaces/tasks/WorkDraftDialog"));
vi.mock("@/features/account", () => ({}));
vi.mock("@/features/settings", () => ({}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.session,
  isAPISessionTransitioning: () => false,
}));
const view = () => <PromptLinkHost account={env.account} spaceId={env.space} />;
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
  env.list.mockReturnValue([
    { id: "w1", name: "Launch" },
    { id: "w2", name: "Website" },
  ]);
  workDraftPort.provide({ targets: env.list, open: env.open });
});
afterEach(() => {
  cleanup();
  usePromptReview.setState({ pending: undefined });
});
it("reviews sanitized text without opening it anywhere", () => {
  expect(open("misty://new?prompt=read%E2%80%8B%20this&repo=team/repo&provider=codex")).toBeNull();
  render(view());
  expect(screen.getByRole("textbox", { name: "Draft" })).toHaveProperty("value",
    "read this\n\nhttps://github.com/team/repo",
  );
  expect(screen.getByText(/Removed 1 hidden/)).toBeTruthy();
  expect(env.open).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(usePromptReview.getState().pending).toBeUndefined();
  expect(env.suspend).toHaveBeenLastCalledWith(false, "incoming-prompt");
});
it("requires a chosen workspace and opens the edited text", async () => {
  open("misty://open/new?pr=team/repo/13");
  render(view());
  const input = screen.getByRole("textbox", { name: "Draft" });
  expect(input).toHaveProperty("value", "https://github.com/team/repo/pull/13");
  fireEvent.change(input, { target: { value: "edited prompt" } });
  const submit = screen.getByRole("button", { name: "Open draft" });
  expect(submit).toHaveProperty("disabled", true);
  fireEvent.keyDown(screen.getByRole("combobox", { name: "Workspace" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("option", { name: "Website" }));
  expect(env.open).not.toHaveBeenCalled();
  fireEvent.click(submit);
  await waitFor(() =>
    expect(env.open).toHaveBeenCalledExactlyOnceWith("w2", "edited prompt"),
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
