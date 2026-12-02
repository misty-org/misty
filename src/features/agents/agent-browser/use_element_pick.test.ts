import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ invoke: vi.fn(), setQuery: vi.fn(), query: "" }));
vi.mock("@/native/invoke", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => ({ query: m.query, setQuery: m.setQuery }) },
}));
vi.mock("@/features/agents/context-panel/project_api", () => ({
  errorText: (reason: Error) => reason.message,
}));

import { useElementPick } from "./use_element_pick";

const element = { selector: "#buy", tag: "button", text: "Buy", url: "http://localhost:3000/" };

beforeEach(() => {
  m.invoke.mockReset().mockResolvedValue(undefined);
  m.setQuery.mockReset();
  m.query = "Fix this";
});

const local = "http://localhost:3000/";

describe("useElementPick", () => {
  it("is off for pages that aren't on this computer", () => {
    const { result } = renderHook(() => useElementPick("page", "https://example.com", false));
    expect(result.current.local).toBe(false);
    act(() => result.current.toggle());
    expect(result.current.picking).toBe(false);
    expect(m.invoke).not.toHaveBeenCalledWith("browser_page_pick", expect.anything());
  });

  it("watches a loaded local page, picks an element and sends it to the composer", async () => {
    m.invoke.mockImplementation(async (command: string) =>
      command === "browser_page_pick" ? { element, image: "data:image/png;base64,AA" } : undefined,
    );
    const { result } = renderHook(() => useElementPick("page", local, false));
    expect(m.invoke).toHaveBeenCalledWith("browser_page_watch", { id: "page" });
    act(() => result.current.toggle());
    expect(result.current.picking).toBe(true);
    await vi.waitFor(() => expect(result.current.pick?.element.selector).toBe("#buy"));
    expect(result.current.picking).toBe(false);
    expect(result.current.pick?.image).toBe("data:image/png;base64,AA");
    act(() => result.current.send());
    expect(m.setQuery).toHaveBeenCalledWith(expect.stringContaining("Fix this"));
    expect(m.setQuery.mock.calls[0]![0]).toContain("#buy");
    expect(result.current.sent).toBe(true);
    act(() => result.current.clear());
    expect(result.current.pick).toBeNull();
    expect(result.current.sent).toBe(false);
    act(() => result.current.send());
    expect(m.setQuery).toHaveBeenCalledTimes(1);
  });

  it("cancels a pick in progress when toggled again or when the page changes", async () => {
    let finish: (value: unknown) => void = () => undefined;
    m.invoke.mockImplementation((command: string) =>
      command === "browser_page_pick"
        ? new Promise((resolve) => (finish = resolve))
        : Promise.resolve(),
    );
    const { result, rerender } = renderHook(({ page }) => useElementPick(page, local, false), {
      initialProps: { page: "a" },
    });
    act(() => result.current.toggle());
    act(() => result.current.toggle());
    expect(m.invoke).toHaveBeenCalledWith("browser_page_cancel_pick", { id: "a" });
    rerender({ page: "b" });
    expect(m.invoke).toHaveBeenCalledWith("browser_page_cancel_pick", { id: "a" });
    await act(async () => finish({ element }));
    expect(result.current.pick).toBeNull();
  });

  it("shows why a pick failed and lets it be dismissed", async () => {
    m.invoke.mockImplementation(async (command: string) => {
      if (command === "browser_page_pick") throw new Error("Page went away");
    });
    const { result } = renderHook(() => useElementPick("page", local, true));
    expect(m.invoke).not.toHaveBeenCalledWith("browser_page_watch", expect.anything());
    act(() => result.current.toggle());
    await vi.waitFor(() => expect(result.current.error).toBe("Page went away"));
    act(() => result.current.dismissError());
    expect(result.current.error).toBe("");
  });

  it("keeps nothing when the pick comes back empty", async () => {
    m.invoke.mockImplementation(async (command: string) =>
      command === "browser_page_pick" ? null : undefined,
    );
    const { result } = renderHook(() => useElementPick("page", local, false));
    act(() => result.current.toggle());
    await vi.waitFor(() => expect(result.current.picking).toBe(false));
    expect(result.current.pick).toBeNull();
  });
});
