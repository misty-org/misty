import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { SourceControlSection } from "./SourceControlSection";
import { saveInstructions } from "./source_instructions";

const fixture = vi.hoisted(() => ({
  account: "alex",
  profile: "p1",
  space: "s1",
  list: vi.fn(),
  invoke: vi.fn(),
}));
vi.mock("@/features/agents", () => ({ listLocalAgentDraftTargets: fixture.list }));
vi.mock("@/native/invoke", () => ({ invoke: fixture.invoke }));
vi.mock("@/features/account/core", () => ({
  useUserStore: (read: (s: unknown) => unknown) => read({ me: { id: fixture.account } }),
}));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: (read: (s: unknown) => unknown) =>
    read({ identity: { spaceId: fixture.space } }),
  useProfileWindowStore: (read: (s: unknown) => unknown) =>
    read({ profile: { id: fixture.profile } }),
}));
const button = (name: string) => screen.getByRole("button", { name });
const section = (git: Record<string, unknown> = {}, save = vi.fn()) => (
  <SourceControlSection document={{ git }} working={false} onSettingChange={save} />
);
beforeEach(() => {
  fixture.account = "alex";
  fixture.profile = "p1";
  fixture.invoke.mockReset();
  fixture.list.mockReset();
  fixture.space = "s1";
});
const originalScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
afterEach(() => {
  cleanup();
  if (originalScroll)
    Object.defineProperty(HTMLElement.prototype, "scrollIntoView", originalScroll);
  else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
});

it("checks the host only on request, redacts failure output and never assumes signed out", async () => {
  fixture.invoke.mockRejectedValueOnce(Error("private raw response")).mockResolvedValueOnce({
    git: "available",
    github: "verified",
    gitlab: "unverified",
    output: "private raw response",
  });
  // Review guides read their instructions, which has nothing to do with the tools.
  const { rerender } = render(section({ review_guides: false }));
  expect(fixture.invoke).not.toHaveBeenCalled();
  fireEvent.click(button("Check local tools"));
  await screen.findByText(/Couldn’t check local tools/);
  expect(fixture.invoke).toHaveBeenCalledExactlyOnceWith("repo_source_control_status");
  expect(screen.queryByText(/private raw/)).toBeNull();
  fireEvent.click(button("Check local tools"));
  await screen.findByText("Verified");
  expect(screen.getByText("Unverified")).toBeTruthy();
  expect(screen.queryByText(/private raw/)).toBeNull();
  fixture.account = "other";
  rerender(section({ review_guides: false }));
  expect(screen.queryByText("Verified")).toBeNull();
});

it("stages device settings and saves only account/profile instructions in a separate local record", async () => {
  const change = vi.fn();
  const { rerender } = render(section({}, change));
  fireEvent.click(screen.getByRole("switch", { name: "Create draft pull requests" }));
  fireEvent.click(screen.getByRole("switch", { name: "Review guides" }));
  expect(change.mock.calls).toEqual([
    ["git", "draft", true],
    ["git", "review_guides", false],
  ]);
  fixture.invoke.mockResolvedValue({
    revision: 3,
    state: { writing: "My style", guide: "Focus on tests" },
  });
  rerender(section({ writing_style: "custom" }, change));
  await screen.findByDisplayValue("My style");
  fireEvent.change(screen.getByLabelText("Writing instructions"), {
    target: { value: "Use plain English" },
  });
  fireEvent.click(button("Save instructions"));
  await waitFor(() =>
    expect(fixture.invoke).toHaveBeenCalledWith("settings_session_commit", {
      scope: 'git-instructions.v1:["alex","p1"]',
      revision: 3,
      document: { writing: "Use plain English", guide: "Focus on tests" },
    }),
  );
  expect(change).toHaveBeenCalledTimes(2);
  fixture.profile = "p2";
  fixture.invoke.mockResolvedValue({ revision: 0, state: null });
  rerender(section({ writing_style: "custom" }, change));
  expect(screen.queryByDisplayValue("Use plain English")).toBeNull();
  await waitFor(() =>
    expect(fixture.invoke).toHaveBeenLastCalledWith("settings_session_state", {
      scope: 'git-instructions.v1:["alex","p2"]',
    }),
  );
});

it("does not overwrite concurrent changes to the same instructions", async () => {
  fixture.invoke.mockResolvedValue({ revision: 4, state: { writing: "Other window" } });
  await expect(saveInstructions("profile", "writing", "Initial", "Overwritten")).rejects.toThrow(
    "changed",
  );
  expect(fixture.invoke).toHaveBeenCalledTimes(1);
});
