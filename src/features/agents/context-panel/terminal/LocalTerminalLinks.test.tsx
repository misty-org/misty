import { useState } from "react";
import type { ILink, ILinkProvider, Terminal } from "@xterm/xterm";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { FloatingTerminalPanel, TooltipProvider } from "@misty/ui";
import { ConfirmActionHost } from "@/setup/ConfirmActionHost";
import { useConfirmRequest } from "@/shared/lib/confirm_action";
import { localTerminalLinks } from "./local_links";

const open = vi.hoisted(() => vi.fn());
vi.mock("./open_target", () => ({ openTerminalUrl: open, openTerminalPath: vi.fn() }));
beforeEach(() => {
  vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
  open.mockClear();
});
afterEach(() => {
  cleanup();
  useConfirmRequest.getState().request?.answer(false);
  vi.restoreAllMocks();
});

function setup(mode: "legacy" | "herdr" | "shells", active = () => true) {
  const providers: ILinkProvider[] = [];
  const term = {
    options: {},
    registerLinkProvider: (provider: ILinkProvider) => {
      providers.push(provider);
      return { dispose: vi.fn() };
    },
    buffer: {
      active: {
        getLine: (i: number) =>
          i === 0
            ? {
                isWrapped: false,
                translateToString: () => "Open https://example.org/test",
              }
            : undefined,
      },
    },
  } as unknown as Terminal;
  localTerminalLinks(term, "/project", mode, active);
  const point = { x: 1, y: 1 };
  const activate = (url: string, modifiers: MouseEventInit = { metaKey: true }) =>
    act(() =>
      term.options.linkHandler?.activate(new MouseEvent("click", modifiers), url, {
        start: point,
        end: point,
      }),
    );
  return { providers, term, activate };
}

function Panel() {
  const [shown, setShown] = useState(true);
  return (
    <TooltipProvider>
      <FloatingTerminalPanel
        open={shown}
        onOpenChange={setShown}
        onLayoutChange={vi.fn()}
        onExpand={vi.fn()}
      >
        <div data-testid="terminal-host" />
      </FloatingTerminalPanel>
      <ConfirmActionHost />
    </TooltipProvider>
  );
}

it("keeps the floating panel open while confirming the actual OSC 8 destination", async () => {
  render(<Panel />);
  const host = screen.getByTestId("terminal-host");
  const { activate } = setup(
    "herdr",
    () => host.isConnected && !host.closest('[inert], [hidden], [aria-hidden="true"]'),
  );
  activate("https://EXAMPLE.org/document");
  expect(await screen.findByText("https://example.org/document")).toBeTruthy();
  expect(open).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await waitFor(() => expect(open).toHaveBeenCalledExactlyOnceWith("https://example.org/document"));
  expect(host.isConnected).toBe(true);
});

it("rejects unsupported or credentialed targets, unmodified clicks and stale confirmations", async () => {
  let visible = true;
  const { activate } = setup("shells", () => visible);
  for (const url of [
    "file:///tmp/a",
    "mailto:user@example.com",
    "https://a:b@example.com",
    "https://",
  ])
    activate(url);
  for (const event of [
    {},
    { ctrlKey: true },
    { ctrlKey: true, metaKey: true },
    { metaKey: true, button: 2 },
  ]) {
    activate("https://example.com/", event);
  }
  expect(useConfirmRequest.getState().request).toBeNull();
  activate("https://example.com/");
  expect(useConfirmRequest.getState().request).toBeTruthy();
  visible = false;
  useConfirmRequest.getState().request!.answer(true);
  await Promise.resolve();
  expect(open).not.toHaveBeenCalled();
});

it("adds only web links to local Herdr and leaves Ctrl-click to its native pane", async () => {
  const { providers } = setup("herdr");
  expect(providers).toHaveLength(1);
  const links = await new Promise<ILink[] | undefined>((resolve) =>
    providers[0]!.provideLinks(1, resolve),
  );
  const link = links![0]!;
  link.activate(new MouseEvent("click", { ctrlKey: true }), link.text);
  expect(open).not.toHaveBeenCalled();
  link.activate(new MouseEvent("click", { metaKey: true }), link.text);
  expect(open).toHaveBeenCalledExactlyOnceWith("https://example.org/test");
  const legacy = setup("legacy");
  expect(legacy.providers).toHaveLength(2);
  expect(legacy.term.options.linkHandler).toBeUndefined();
});
