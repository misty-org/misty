import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => new Promise(() => undefined)) }));

import { WebAddressField } from "./WebAddressField";
import { configureWebSearch } from "./web_search";
import { ensureWebTab, updateWebTab, useWebTabs } from "./web_tab_store";

let history: { url: string; title: string }[];
let remote: unknown[];

beforeEach(() => {
  history = [];
  remote = [];
  configureWebSearch({ suggestions: true });
  useWebTabs.setState({ tabs: {} });
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "browser_history_suggest") return history;
    if (command === "browser_search_suggest") return remote;
    return undefined;
  });
});

afterEach(cleanup);

function field(url = "https://www.example.com/page") {
  const props = {
    onGo: vi.fn(),
    onOpenBeside: vi.fn(),
    onSwitchTab: vi.fn(),
  };
  render(<WebAddressField tabId="web-self0000" url={url} autoFocus={false} {...props} />);
  return { ...props, input: screen.getByRole("textbox", { name: "Address" }) as HTMLInputElement };
}

async function type(input: HTMLInputElement, text: string) {
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: text } });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

const options = () => screen.queryAllByRole("option").map((option) => option.textContent);

it("shows the page's address, and nothing for a page off the web", () => {
  expect(field().input.value).toBe("https://www.example.com/page");
  cleanup();
  expect(field("about:blank").input.value).toBe("");
});

it("goes where the person typed on Enter", async () => {
  const { input, onGo } = field();
  await type(input, "best pizza");
  expect(options()[0]).toContain("Search Google");
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onGo).toHaveBeenCalledWith("best pizza");
  expect(screen.queryByRole("listbox")).toBeNull();
});

it("opens beside with the command key", async () => {
  const { input, onOpenBeside, onGo } = field();
  await type(input, "example.org");
  expect(options()[0]).toContain("Open");
  fireEvent.keyDown(input, { key: "Enter", metaKey: true });
  expect(onOpenBeside).toHaveBeenCalledWith("https://example.org/");
  expect(onGo).not.toHaveBeenCalled();
});

it("suggests open tabs, history and Google's own, and moves through them with the arrows", async () => {
  ensureWebTab("web-other000", "https://docs.example.com/");
  updateWebTab("web-other000", { title: "Example docs" });
  history = [
    { url: "https://example.com/visited", title: "Visited" },
    { url: "https://docs.example.com/", title: "Same as the tab" },
  ];
  remote = [
    { kind: "query", text: "example query" },
    { kind: "site", text: "Example site", url: "https://site.example/" },
  ];
  const { input, onSwitchTab, onGo } = field();
  await type(input, "exam");
  await waitFor(() => expect(options()).toHaveLength(5));
  expect(options()[0]).toContain("Visited");
  expect(options()[1]).toContain("exam");
  expect(options()[2]).toContain("Switch to tab");
  expect(options()[3]).toContain("Example site");
  expect(options()[4]).toContain("example query");

  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onSwitchTab).toHaveBeenCalledWith("web-other000");

  await type(input, "exam");
  await waitFor(() => expect(options()).toHaveLength(5));
  fireEvent.keyDown(input, { key: "ArrowUp" });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onGo).toHaveBeenCalledWith("example query");

  await type(input, "exam");
  await waitFor(() => expect(options()).toHaveLength(5));
  fireEvent.pointerDown(screen.getAllByRole("option")[0]!);
  expect(onGo).toHaveBeenLastCalledWith("https://example.com/visited");
});

it("leaves Google's suggestions out once they are turned off", async () => {
  configureWebSearch({ suggestions: false });
  remote = [{ kind: "query", text: "example query" }];
  const { input } = field();
  await type(input, "exam");
  expect(options()).toHaveLength(1);
  expect(invoke).not.toHaveBeenCalledWith("browser_search_suggest", expect.anything());
});

it("forgets a page from history with shift and delete", async () => {
  history = [{ url: "https://example.com/visited", title: "Visited" }];
  const { input } = field();
  await type(input, "example");
  await waitFor(() => expect(options()[0]).toContain("Visited"));
  fireEvent.keyDown(input, { key: "Delete", shiftKey: true });
  expect(invoke).toHaveBeenCalledWith("browser_history_forget", {
    request: { url: "https://example.com/visited" },
  });
  expect(options().some((text) => text?.includes("Visited"))).toBe(false);
});

it("puts the page's address back on Escape", async () => {
  const { input, onGo } = field();
  await type(input, "something");
  fireEvent.keyDown(input, { key: "Escape" });
  expect(input.value).toBe("https://www.example.com/page");
  expect(onGo).not.toHaveBeenCalled();
  fireEvent.focus(input);
  fireEvent.blur(input);
  expect(screen.queryByRole("listbox")).toBeNull();
});

it("selects the whole address on the click that focuses it, as Chrome's does", () => {
  const { input } = field();
  fireEvent.mouseDown(input, { clientX: 40, clientY: 10 });
  act(() => input.focus());
  input.setSelectionRange(5, 5);
  fireEvent.mouseUp(input, { clientX: 40, clientY: 10 });
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, input.value.length]);

  input.setSelectionRange(3, 3);
  fireEvent.mouseDown(input, { clientX: 20, clientY: 10 });
  fireEvent.mouseUp(input, { clientX: 20, clientY: 10 });
  expect([input.selectionStart, input.selectionEnd]).toEqual([3, 3]);
});

it("keeps a range dragged on the click that focuses it", () => {
  const { input } = field();
  fireEvent.mouseDown(input, { clientX: 40, clientY: 10 });
  act(() => input.focus());
  input.setSelectionRange(8, 12);
  fireEvent.mouseUp(input, { clientX: 90, clientY: 10 });
  expect([input.selectionStart, input.selectionEnd]).toEqual([8, 12]);
});
