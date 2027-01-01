import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act } from "react";
import { dispatchShortcutEvent, invokeShortcutCommand } from "@features/settings/shortcuts";
import { PullRequestOverview } from "./PullRequestOverview";
const write = vi.fn();
vi.mock("@shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
vi.mock("@features/agents", () => ({ MistyMarkdown: () => null }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: vi.fn(),
}));

const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
beforeEach(() => {
  vi.resetAllMocks();
  write.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: write },
  });
  vi.spyOn(HTMLElement.prototype, "getClientRects").mockReturnValue([
    new DOMRect(0, 0, 10, 10),
  ] as unknown as DOMRectList);
  window.addEventListener("keydown", dispatch, true);
});
afterEach(() => {
  cleanup();
  window.removeEventListener("keydown", dispatch, true);
  vi.restoreAllMocks();
  Reflect.deleteProperty(navigator, "clipboard");
});
it("reveals and focuses folded checks only for the focused pull request", () => {
  render(<Overview number={12} />);
  const heading = screen.getByRole("button", { name: /Checks \(1\)/ });
  fireEvent.click(heading);
  expect(heading.getAttribute("aria-expanded")).toBe("false");
  expect(invokeShortcutCommand("workspace.show_checks")).toBe(false);
  heading.focus();
  act(() => {
    expect(invokeShortcutCommand("workspace.show_checks")).toBe(true);
  });
  expect(heading.getAttribute("aria-expanded")).toBe("true");
  expect(document.activeElement).toBe(heading);
});
function Overview({ number, loading = false }: { number: number; loading?: boolean }) {
  return (
    <PullRequestOverview
      activePr={{
        number,
        title: "Review",
        checks: [{ name: "Unit tests", status: "success" }],
        state: "OPEN",
        headRef: "feature",
        baseRef: "main",
        author: "test",
        url: "https://example.com/" + number,
        isDraft: false,
      }}
      loading={loading}
      repoLabel="Demo"
      actionBusy={false}
      checkoutBranch={vi.fn()}
      setReviewDialog={vi.fn()}
      setPendingAction={vi.fn()}
      load={vi.fn()}
      onReviewersActive={vi.fn()}
      forge="github"
      commentText=""
      setCommentText={vi.fn()}
      commenting={false}
      submitComment={vi.fn()}
      descOpen={false}
      setDescOpen={vi.fn()}
      activityOpen={false}
      setActivityOpen={vi.fn()}
    />
  );
}
const key = (element: HTMLElement, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(element, {
    key: "K",
    code: "KeyK",
    metaKey: true,
    altKey: true,
    shiftKey: true,
    ...extra,
  });
it("copies only the focused pull request number, leaving links, comments, other panes and hidden tabs intact", () => {
  render(
    <>
      <Overview number={89} />
      <Overview number={35} />
    </>,
  );
  const field = screen.getAllByPlaceholderText("Leave a comment")[1];
  field.focus();
  key(field);
  const refresh = screen.getAllByRole("button", { name: "Refresh pull request" })[1];
  refresh.focus();
  key(refresh, { isComposing: true });
  key(refresh, { repeat: true });
  const parent = refresh.closest("[role=toolbar]")!.parentElement!.parentElement!;
  parent.dataset.tabKept = "";
  key(refresh);
  delete parent.dataset.tabKept;
  expect(write).not.toHaveBeenCalled();
  key(refresh);
  expect(write).toHaveBeenCalledExactlyOnceWith("#35");
  fireEvent.click(screen.getAllByRole("button", { name: "Copy pull request number" })[0]);
  expect(write).toHaveBeenLastCalledWith("#89");
});
it("declines an invalid or refreshing number", () => {
  const { rerender } = render(<Overview number={0} />);
  const button = screen.getByRole("button", { name: "Refresh pull request" });
  button.focus();
  key(button);
  rerender(<Overview number={42} loading />);
  key(button);
  expect(write).not.toHaveBeenCalled();
});
