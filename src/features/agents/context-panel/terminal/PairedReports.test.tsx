import { act, cleanup, render, waitFor } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { apiMocks, resizeMocks } from "./terminal_view.fixture";
import * as loader from "@/shared/lib/terminal/xterm_loader";
import { TerminalView } from "./TerminalView";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

// Preserve xterm's actual parser, buffer, and input callbacks. No canvas or real machine.
async function viewer() {
  vi.stubGlobal("ResizeObserver", resizeMocks.FakeResizeObserver);
  const view: { term?: Terminal } = {};
  let key!: (event: KeyboardEvent) => boolean;
  const modules = await loader.loadXterm();
  vi.spyOn(loader, "loadXterm").mockResolvedValue({
    ...modules,
    Terminal: class extends Terminal {
      override open(host: HTMLElement) {
        view.term = this;
        host.getClientRects = () => [new DOMRect(0, 0, 800, 400)] as unknown as DOMRectList;
      }
      override focus() {}
      override attachCustomKeyEventHandler(handler: (event: KeyboardEvent) => boolean) {
        key = handler;
        super.attachCustomKeyEventHandler(handler);
      }
    },
    FitAddon: class {
      activate() {}
      fit() {}
      dispose() {}
      proposeDimensions() {
        return { cols: 80, rows: 24 };
      }
    } as unknown as typeof modules.FitAddon,
    ImageAddon: null,
  });
  let approve!: () => void;
  const input = vi.fn(async (_data: string) => {});
  const peer = {
    input,
    ready: new Promise<void>((resolve) => {
      approve = resolve;
    }),
    release: vi.fn(),
    resize: vi.fn(async () => {}),
  };
  const connect = vi.fn((_write: (bytes: Uint8Array, reset: boolean) => void) => peer);
  const { container } = render(
    <TerminalView
      id={"tui-paired-" + "a".repeat(32) + "-herdr-" + "b".repeat(32)}
      cwd=""
      attachOnly
      pairedHerdr
      connectPeer={connect}
      onCloseTab={() => {}}
    />,
  );
  await waitFor(() => expect(connect).toHaveBeenCalledOnce());
  const stream = async (text: string, reset = false) => {
    connect.mock.calls[0]![0](new TextEncoder().encode(text), reset);
    await new Promise<void>((done) => view.term!.write("", done));
  };
  const hide = (hidden: boolean) =>
    act(async () => {
      if (hidden) container.setAttribute("aria-hidden", "true");
      else container.removeAttribute("aria-hidden");
    });
  const arrow = (type: string) =>
    act(async () => {
      key(new KeyboardEvent(type, { key: "ArrowDown", code: "ArrowDown", cancelable: true }));
    });
  return { approve: () => act(async () => approve()), stream, hide, input, arrow };
}

it("replies only on visible approval and drops appearance requests on reset or unsubscribe", async () => {
  const { approve, stream, hide, input } = await viewer();
  const ask = "\x1b[?2031h\x1b[?996n";
  await stream(ask, true);
  expect(input).not.toHaveBeenCalled();
  await hide(true);
  await approve();
  expect(input).not.toHaveBeenCalled();
  await stream(ask + ask);
  await hide(false);
  await waitFor(() => expect(input).toHaveBeenCalledOnce());
  expect(["\x1b[?997;1n", "\x1b[?997;2n"]).toContain(input.mock.calls[0]![0]);
  input.mockClear();
  await hide(true);
  await stream(ask + "\x1b[?2031l");
  await hide(false);
  await hide(true);
  await stream(ask);
  await stream("fresh snapshot", true);
  await hide(false);
  expect(input).not.toHaveBeenCalled();
  expect(apiMocks.write).not.toHaveBeenCalled();
});

it("drops an old key release across a hidden pane while keeping the current negotiated mode", async () => {
  const { approve, stream, hide, input, arrow } = await viewer();
  await stream("\x1b[?1049h\x1b[>7u", true);
  await approve();
  await arrow("keydown");
  expect(input).toHaveBeenCalledExactlyOnceWith("\x1b[1;1:1B");
  input.mockClear();
  await hide(true);
  await hide(false);
  await arrow("keyup");
  expect(input).not.toHaveBeenCalled();
  await arrow("keydown");
  await arrow("keyup");
  expect(input.mock.calls.flat()).toEqual(["\x1b[1;1:1B", "\x1b[1;1:3B"]);
  expect(apiMocks.write).not.toHaveBeenCalled();
});
