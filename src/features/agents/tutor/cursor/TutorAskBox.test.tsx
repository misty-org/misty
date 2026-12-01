import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  closed: [] as Record<string, unknown>[],
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  stopped: 0,
}));

vi.mock("@/styles/styles.css", () => ({}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (_command: string, args: Record<string, unknown>) => {
    host.closed.push(args);
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, listener: (event: { payload: unknown }) => void) => {
    host.listeners.set(name, listener);
    return () => {
      host.stopped++;
    };
  }),
}));

import { TutorAskBox } from "./TutorAskBox";

const mount = () =>
  render(
    <TooltipProvider>
      <TutorAskBox />
    </TooltipProvider>,
  );

const shot = (dataUrl: string) =>
  act(() => host.listeners.get("misty://tutor-ask-shot")!({ payload: { dataUrl } }));

beforeEach(() => {
  host.closed = [];
  host.listeners.clear();
  host.stopped = 0;
});
afterEach(cleanup);

describe("TutorAskBox", () => {
  it("sends a typed question with the pictures taken for it", async () => {
    mount();
    const field = screen.getByRole("textbox", { name: "Ask Misty" });
    expect(document.activeElement).toBe(field);
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
    await vi.waitFor(() => expect(host.listeners.has("misty://tutor-ask-shot")).toBe(true));
    shot("data:one");
    shot("data:two");
    expect(screen.getByText("Image 1")).toBeTruthy();
    expect(screen.getByText("Image 2")).toBeTruthy();
    fireEvent.change(field, { target: { value: "  What is this?  " } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(host.closed).toEqual([{ text: "What is this?", images: ["data:one", "data:two"] }]);
    expect((field as HTMLInputElement).value).toBe("");
    expect(screen.queryByText(/^Image/)).toBeNull();
  });

  it("keeps the last four pictures and lets one be taken off", async () => {
    mount();
    await vi.waitFor(() => expect(host.listeners.has("misty://tutor-ask-shot")).toBe(true));
    for (const n of [1, 2, 3, 4, 5]) shot(`data:${n}`);
    expect(screen.getAllByText(/^Image \d$/)).toHaveLength(4);
    fireEvent.click(screen.getAllByRole("button", { name: /remove/i })[0]!);
    expect(screen.getAllByText(/^Image \d$/)).toHaveLength(3);
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Go" } });
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
    expect(host.closed[0]).toEqual({ text: "Go", images: ["data:3", "data:4", "data:5"] });
  });

  it("closes without asking on Escape, when the window loses focus, and sends nothing empty", async () => {
    const view = mount();
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
    expect(host.closed).toEqual([]);
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "Escape" });
    fireEvent.blur(window);
    expect(host.closed).toEqual([
      { text: "", images: [] },
      { text: "", images: [] },
    ]);
    await vi.waitFor(() => expect(host.listeners.size).toBe(2));
    act(() => host.listeners.get("misty://tutor-ask-open")!({ payload: null }));
    expect(document.activeElement).toBe(screen.getByRole("textbox"));
    view.unmount();
    await vi.waitFor(() => expect(host.stopped).toBe(2));
  });
});
