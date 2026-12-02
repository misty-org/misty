import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ rows: vi.fn(), picture: vi.fn() }));
vi.mock("./browser_log_api", () => ({ browserLogAPI: api }));

import { BrowserLog } from "./BrowserLog";
import { BROWSER_LOG_EVENT } from "./record_browser_log";

const row = (seq: number, extra: Record<string, unknown> = {}) => ({
  seq,
  at: 1000 + seq * 1000,
  callId: "call-1",
  scopeId: "s",
  operation: "browser.click",
  target: `Button ${seq}`,
  url: "https://www.example.com/page",
  title: "",
  verdict: "",
  state: "completed",
  error: "",
  note: "",
  durationMs: 10,
  nested: false,
  picture: "",
  ...extra,
});

const rows = [
  row(1, {
    operation: "browser.navigate",
    target: "https://www.example.com",
    picture: "p1.png",
    verdict: "navigated",
  }),
  row(2, { picture: "p2.png", note: "took a while" }),
  row(3, { state: "failed", error: "Element not found", callId: "call-2" }),
  row(4, { picture: "p4.png", callId: "call-2", nested: true }),
];

beforeEach(() => {
  api.rows.mockReset().mockResolvedValue(rows);
  api.picture
    .mockReset()
    .mockImplementation(async (_run: string, picture: string) => `blob:${picture}`);
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("BrowserLog", () => {
  it("says what will show when the agent has done nothing yet", async () => {
    api.rows.mockResolvedValue([]);
    render(<BrowserLog runId="run-empty" />);
    expect(await screen.findByText(/Each action the agent takes/)).toBeTruthy();
  });

  it("lists every action and shows the newest one's page", async () => {
    render(<BrowserLog runId="run-a" />);
    expect(await screen.findByText("Opened example.com")).toBeTruthy();
    expect(screen.getByText("example.com, went to a new page")).toBeTruthy();
    expect(screen.getByText("example.com, took a while")).toBeTruthy();
    expect(screen.getByText("Element not found")).toBeTruthy();
    expect(screen.getByText("4 of 4")).toBeTruthy();
    const picture = await screen.findByRole("img");
    expect(picture.getAttribute("src")).toBe("blob:p4.png");
    expect(picture.getAttribute("alt")).toBe("The page after: Clicked Button 4");
  });

  it("shows an action's page, or the last one before it, when picked", async () => {
    render(<BrowserLog runId="run-b" />);
    await screen.findByText("Opened example.com");
    const list = screen.getByRole("list");
    fireEvent.click(within(list).getByText("Clicked Button 3").closest("button")!);
    expect(screen.getByText("3 of 4")).toBeTruthy();
    await vi.waitFor(() => expect(screen.getByRole("img").getAttribute("src")).toBe("blob:p2.png"));
    expect(
      within(list).getByText("Clicked Button 3").closest("button")!.getAttribute("aria-current"),
    ).toBe("step");
  });

  it("opens at the first action of the step it was opened from", async () => {
    render(<BrowserLog runId="run-c" callId="call-2" openedAt={1} />);
    await vi.waitFor(() => expect(screen.getByText("3 of 4")).toBeTruthy());
  });

  it("plays the pictured actions back from the start and stops at the end", async () => {
    render(<BrowserLog runId="run-d" />);
    await screen.findByText("Opened example.com");
    vi.useFakeTimers();
    fireEvent.click(screen.getByRole("button", { name: "Play back" }));
    expect(screen.getByText("1 of 4")).toBeTruthy();
    act(() => vi.advanceTimersByTime(1200));
    expect(screen.getByText("2 of 4")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    act(() => vi.advanceTimersByTime(2400));
    expect(screen.getByText("2 of 4")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Play back" }));
    act(() => vi.advanceTimersByTime(1200));
    expect(screen.getByText("4 of 4")).toBeTruthy();
    act(() => vi.advanceTimersByTime(1200));
    expect(screen.getByRole("button", { name: "Play back" })).toBeTruthy();
  });

  it("reads the log again once new actions are recorded", async () => {
    render(<BrowserLog runId="run-e" />);
    await screen.findByText("4 of 4");
    api.rows.mockResolvedValue([...rows, row(5, { operation: "browser.find", target: "Price" })]);
    vi.useFakeTimers();
    act(() => {
      window.dispatchEvent(new Event(BROWSER_LOG_EVENT));
      vi.advanceTimersByTime(300);
    });
    vi.useRealTimers();
    expect(await within(screen.getByRole("list")).findByText("Looked for “Price”")).toBeTruthy();
  });

  it("keeps an empty log when the rows can't be read", async () => {
    api.rows.mockRejectedValue(new Error("nope"));
    render(<BrowserLog runId="run-f" />);
    expect(await screen.findByText(/Each action the agent takes/)).toBeTruthy();
  });
});
