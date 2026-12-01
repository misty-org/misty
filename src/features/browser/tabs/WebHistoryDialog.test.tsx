import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { WebHistoryDialog } from "./WebHistoryDialog";

const now = Date.now();
const visit = (url: string, title: string, ago = 0) => ({ url, title, lastVisit: now - ago });

beforeEach(() => {
  invoke.mockReset();
});

afterEach(cleanup);

function dialog() {
  const props = { onClose: vi.fn(), onGo: vi.fn(), onOpenBeside: vi.fn() };
  render(<WebHistoryDialog {...props} />);
  return props;
}

it("lists visits under their day and opens one", async () => {
  invoke.mockResolvedValue([
    visit("https://example.com/", "Example"),
    visit("https://old.example/", "", 86_400_000),
  ]);
  const props = dialog();
  expect(await screen.findByText("Example")).toBeTruthy();
  expect(screen.getByText("Today")).toBeTruthy();
  expect(screen.getByText("Yesterday")).toBeTruthy();
  expect(screen.getByText("old.example")).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("browser_history_list", {
    request: { query: "", before: undefined, limit: 100 },
  });
  fireEvent.click(screen.getByText("Example"));
  expect(props.onClose).toHaveBeenCalled();
  expect(props.onGo).toHaveBeenCalledWith("https://example.com/");
});

it("searches history as the person types", async () => {
  invoke.mockResolvedValue([]);
  dialog();
  expect(await screen.findByText("No history yet")).toBeTruthy();
  fireEvent.change(screen.getByRole("searchbox", { name: "Search history" }), {
    target: { value: " pizza " },
  });
  expect(await screen.findByText("Nothing matches")).toBeTruthy();
  expect(invoke).toHaveBeenLastCalledWith("browser_history_list", {
    request: { query: "pizza", before: undefined, limit: 100 },
  });
});

it("shows more from before the last visit", async () => {
  const page = Array.from({ length: 100 }, (_, index) =>
    visit(`https://example.com/${index}`, `Page ${index}`, index * 1000),
  );
  invoke
    .mockResolvedValueOnce(page)
    .mockResolvedValueOnce([visit("https://later.example/", "Later", 200_000)]);
  dialog();
  fireEvent.click(await screen.findByRole("button", { name: "Show more" }));
  expect(await screen.findByText("Later")).toBeTruthy();
  expect(invoke).toHaveBeenLastCalledWith("browser_history_list", {
    request: { query: "", before: now - 99_000, limit: 100 },
  });
  expect(screen.queryByRole("button", { name: "Show more" })).toBeNull();
});

it("says history couldn't load and tries again", async () => {
  invoke.mockRejectedValueOnce(new Error("no")).mockResolvedValue([visit("https://a.com/", "A")]);
  dialog();
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  expect(await screen.findByText("A")).toBeTruthy();
});

it("removes a page from history and opens one beside", async () => {
  invoke.mockImplementation(async (command: string) =>
    command === "browser_history_list"
      ? [visit("https://a.com/", "A"), visit("https://b.com/", "B")]
      : undefined,
  );
  const props = dialog();
  await screen.findByText("A");
  fireEvent.contextMenu(screen.getByText("A"));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Remove from history" }));
  await waitFor(() => expect(screen.queryByText("A")).toBeNull());
  expect(invoke).toHaveBeenCalledWith("browser_history_forget", {
    request: { url: "https://a.com/" },
  });
  fireEvent.contextMenu(screen.getByText("B"));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Open beside" }));
  expect(props.onOpenBeside).toHaveBeenCalledWith("https://b.com/");
});
