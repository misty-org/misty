import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useRef } from "react";
import { BrowserElementPicker } from "@misty/ui";
import { useBrowserPicker } from "./use_browser_picker";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  tab: { viewId: "agent-1", busy: 0, byPerson: true },
  write: vi.fn(),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({ agentTab: () => host.tab }));
const selector = "body > :nth-child(2) > :nth-child(1)";
const props = {
  owner: "personal",
  page: "agent-1",
  scopeId: "person-1",
  url: "https://example.invalid/one",
  enabled: true,
};
function Frame({ source = props }: { source?: typeof props }) {
  const section = useRef<HTMLElement>(null);
  const picker = useBrowserPicker({ ...source, section });
  return (
    <section ref={section} data-browser-shortcuts={source.page}>
      <button disabled={!picker.start} onClick={() => picker.start?.("annotate")}>
        Begin
      </button>
      {picker.panel && <BrowserElementPicker key={picker.token} {...picker.panel} />}
    </section>
  );
}
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
beforeEach(() => {
  host.tab = { viewId: "agent-1", busy: 0, byPerson: true };
  host.invoke.mockReset().mockResolvedValue(selector);
  host.write.mockReset().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText: host.write },
    configurable: true,
  });
});
afterEach(() => {
  cleanup();
  Reflect.deleteProperty(navigator, "clipboard");
  vi.restoreAllMocks();
});

it("only copies on request and revalidates the same element without sending the note to the page", async () => {
  render(<Frame />);
  click("Begin");
  const note = await screen.findByRole("textbox", { name: "Element note" });
  fireEvent.change(note, { target: { value: " Change this button " } });
  expect(host.write).not.toHaveBeenCalled();
  click("Copy note and selector");
  await waitFor(() =>
    expect(host.write).toHaveBeenCalledExactlyOnceWith("Change this button\n" + selector),
  );
  const request = host.invoke.mock.calls[0]![1].request;
  expect(request).toEqual({
    id: props.page,
    scopeId: props.scopeId,
    token: expect.any(String),
    operation: "start",
  });
  expect(host.invoke.mock.calls).toEqual(
    ["start", "verify", "cancel"].map((operation) => [
      "browser_webview_pick_element",
      { request: { ...request, operation } },
    ]),
  );
});

it("refuses detached or replaced elements and retains the private note", async () => {
  render(<Frame />);
  click("Begin");
  const note = await screen.findByRole("textbox", { name: "Element note" });
  fireEvent.change(note, { target: { value: "Check" } });
  host.invoke.mockResolvedValueOnce("body > :nth-child(3)");
  await act(async () => {
    click("Copy note and selector");
  });
  expect(host.write).not.toHaveBeenCalled();
  expect((note as HTMLTextAreaElement).value).toBe("Check");
  host.tab.busy = 1;
  click("Copy note and selector");
  expect(host.invoke).toHaveBeenCalledTimes(2);
});

it.each([
  { owner: "different profile" },
  { page: "agent-2" },
  { url: "https://example.invalid/two" },
  { enabled: false },
  { scopeId: "person-2" },
])(
  "cancels stale results and never presents a previous pick after changes to %o",
  async (change) => {
    let done!: (value: string) => void;
    host.invoke.mockReturnValueOnce(
      new Promise<string>((resolve) => {
        done = resolve;
      }),
    );
    const frame = render(<Frame />);
    click("Begin");
    frame.rerender(<Frame source={{ ...props, ...change }} />);
    await act(async () => done(selector));
    expect(host.invoke.mock.calls[1]![1].request.operation).toBe("cancel");
    expect(screen.queryByText(selector)).toBeNull();
    expect(host.write).not.toHaveBeenCalled();
  },
);

it("ignores non-person tabs, malformed data and an explicit cancellation", async () => {
  const frame = render(<Frame />);
  host.tab.byPerson = false;
  click("Begin");
  expect(host.invoke).not.toHaveBeenCalled();
  host.tab.byPerson = true;
  host.invoke.mockResolvedValueOnce("input[value='private']");
  await act(async () => {
    click("Begin");
  });
  expect(screen.queryByText(/private/)).toBeNull();
  host.invoke.mockReturnValueOnce(new Promise(() => {}));
  click("Begin");
  click("Cancel element selection");
  expect(host.invoke.mock.calls.at(-1)![1].request.operation).toBe("cancel");
  frame.unmount();
});
