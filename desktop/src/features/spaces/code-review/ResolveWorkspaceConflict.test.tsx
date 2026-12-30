import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ResolveWorkspaceConflict } from "./ResolveWorkspaceConflict";
const api = vi.hoisted(() => ({
  inspect: vi.fn(),
  change: vi.fn(),
  link: vi.fn(),
  dirty: vi.fn(),
  pending: vi.fn(),
  chat: vi.fn(),
  refresh: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryConflictAPI: api,
  hasPendingChatEditsIn: api.chat,
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewId: () => "tab",
  setWorkspaceFileDirty: api.dirty,
  hasOtherWorkspaceFileChanges: api.pending,
}));
vi.mock("@/shared/lib/checkout_updates", () => ({ checkoutChanged: api.refresh }));
const target = { account: "person", folder: "/linked", path: "doc/file" };
const original = {
  kind: "both_modified",
  revision: "first",
  text: "<<<<<<< HEAD\nlocal\n=======\nother\n>>>>>>> topic\n",
};
const open = (onClose = vi.fn(), pending = vi.fn()) => (
  <ResolveWorkspaceConflict
    checkout={target.folder}
    path={target.path}
    account={target.account}
    spaceId="space"
    hasPendingEdits={pending}
    onClose={onClose}
  />
);
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
beforeEach(() => {
  api.inspect.mockResolvedValue(original);
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

it("binds a reviewed save and a later explicit stage to their own revisions", async () => {
  const closed = vi.fn();
  api.change
    .mockResolvedValueOnce({ ...original, text: "local\n", revision: "second" })
    .mockResolvedValueOnce(null);
  render(open(closed));
  await screen.findByText("Use current");
  click("Use current");
  expect(api.dirty).toHaveBeenCalledWith(expect.any(String), "tab", true);
  expect(api.change).not.toHaveBeenCalled();
  click("Save file");
  await screen.findByText("Mark as resolved");
  expect(api.change).toHaveBeenCalledExactlyOnceWith(target, "first", {
    action: "save",
    content: "local\n",
  });
  expect(api.dirty).toHaveBeenLastCalledWith(expect.any(String), "tab", false);
  click("Mark as resolved");
  expect(api.change).toHaveBeenCalledTimes(1);
  click("Stage file");
  await waitFor(() => expect(closed).toHaveBeenCalledOnce());
  expect(api.change).toHaveBeenLastCalledWith(target, "second", { action: "mark_resolved" });
  expect(api.refresh).toHaveBeenCalledTimes(2);
});

it.each(["pending", "chat"] as const)(
  "retains the draft when %s edits block the write, then rejects stale saves",
  async (kind) => {
    api[kind].mockReturnValue(true);
    api.change.mockRejectedValue(
      "This conflict changed. Review the latest version before continuing.",
    );
    render(open());
    await screen.findByText("Use incoming");
    click("Use incoming");
    click("Save file");
    expect(await screen.findByText(/Save or discard other/)).toBeTruthy();
    expect(api.change).not.toHaveBeenCalled();
    api[kind].mockReturnValue(false);
    click("Save file");
    expect(await screen.findByText(/This conflict changed/)).toBeTruthy();
    expect((screen.getByLabelText("Resolution text") as HTMLTextAreaElement).value).toBe("other\n");
    expect(api.refresh).not.toHaveBeenCalled();
  },
);

it("requires explicit checkout permission and ignores an inspection that completed for another user", async () => {
  let finish!: (value: typeof original) => void;
  api.inspect
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    )
    .mockRejectedValueOnce("That workspace is no longer linked to this window.");
  api.link.mockResolvedValue(false);
  const panel = render(open());
  panel.rerender(
    <ResolveWorkspaceConflict
      checkout="/linked"
      path="doc/file"
      account="other"
      spaceId="two"
      onClose={vi.fn()}
    />,
  );
  await screen.findByText("Link folder");
  await act(async () => finish(original));
  expect(screen.queryByText("local")).toBeNull();
  expect(api.link).not.toHaveBeenCalled();
  click("Link folder");
  expect(await screen.findByText(/checkout was not linked/)).toBeTruthy();
  expect(api.link).toHaveBeenCalledExactlyOnceWith(
    { ...target, account: "other" },
    "two",
    expect.any(Function),
  );
  expect(api.change).not.toHaveBeenCalled();
});
