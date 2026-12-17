import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import ChangesPane from "./ChangesPane";
const api = vi.hoisted(() => ({
  commitAndPush: vi.fn(),
  commits: vi.fn(),
  reload: vi.fn(),
  roots: ["/client/src", "/server/src"],
}));
vi.mock("@/features/agents/context-panel/repository_forge_api", () => ({
  repositoryForgeAPI: api,
}));
vi.mock("@/features/agents/context-panel/files/files_api", () => ({ filesAPI: {} }));
vi.mock("@/features/settings/diff_display", () => ({
  useDiffDisplay: () => ({ filesCollapsed: true }),
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: () => undefined,
}));
vi.mock("@/features/agents/context-panel/ChatActivity", () => ({
  placeName: ({ root }: { root: string }) => root,
  openInFilesPane: vi.fn(),
}));
vi.mock("@/features/agents/context-panel/chat_activity_api", () => ({
  useChatChanges: () => ({
    data: {
      turns: [],
      places: api.roots.map((root) => ({
        root,
        kind: "lent",
        files: [{ relative: "main.ts", path: root + "/main.ts", added: 1, removed: 0 }],
      })),
    },
    reload: api.reload,
  }),
}));
const scroll = HTMLElement.prototype.scrollIntoView;
beforeEach(() => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  api.roots = ["/client/src", "/server/src"];
  api.commitAndPush.mockResolvedValue(undefined);
  api.commits.mockResolvedValue([]);
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  HTMLElement.prototype.scrollIntoView = scroll;
});
async function choose(name: string) {
  fireEvent.keyDown(screen.getByLabelText("Review checkout"), { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("option", { name }));
}
const message = () => screen.getByLabelText("Commit message") as HTMLInputElement;
it("requires the specific checkout before writing and restores its draft even if the repository order changes", async () => {
  const view = render(<ChangesPane conversationId="thread" />);
  expect(screen.queryByLabelText("Commit message")).toBeNull();
  await choose("/server/src");
  fireEvent.change(message(), { target: { value: "Fix API" } });
  await choose("/client/src");
  expect(message().value).toBe("");
  fireEvent.change(message(), { target: { value: "Fix UI" } });
  await choose("/server/src");
  api.roots.reverse();
  view.rerender(<ChangesPane conversationId="thread" />);
  expect(message().value).toBe("Fix API");
  fireEvent.click(screen.getByRole("button", { name: "Commit" }));
  await waitFor(() =>
    expect(api.commitAndPush).toHaveBeenCalledExactlyOnceWith("/server/src", "Fix API", false),
  );
  await choose("/client/src");
  expect(message().value).toBe("Fix UI");
  fireEvent.click(screen.getByRole("tab", { name: "Commits" }));
  await waitFor(() => expect(api.commits).toHaveBeenCalledWith("/client/src", 100));
  fireEvent.click(screen.getByRole("tab", { name: "Diffs" }));
  expect(message().value).toBe("Fix UI");
});
it("subscribes to every matching Workbench checkout and drops obsolete listeners", () => {
  const view = render(<ChangesPane conversationId="thread" />);
  act(() => {
    checkoutChanged("/client/src");
    checkoutChanged("/server/src");
    checkoutChanged("/other/src");
  });
  expect(api.reload).toHaveBeenCalledTimes(2);
  view.unmount();
  checkoutChanged("/client/src");
  expect(api.reload).toHaveBeenCalledTimes(2);
});
it("retains T3's immediate single-checkout controls", () => {
  api.roots = ["/client/src"];
  render(<ChangesPane conversationId="thread" />);
  expect(screen.queryByLabelText("Review checkout")).toBeNull();
  expect(message()).toBeTruthy();
});
