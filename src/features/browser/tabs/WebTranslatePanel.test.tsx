import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { WebTranslatePanel, type WebTranslator } from "./WebTranslatePanel";

const page = { title: "Bonjour", lang: "fr", text: "Bonjour le monde" };

beforeEach(() => {
  invoke.mockReset().mockResolvedValue(page);
});

afterEach(cleanup);

const translator = (translate: WebTranslator["translate"]): WebTranslator => ({
  translate,
  render: (text, streaming) => <p>{`${text}${streaming ? " …" : ""}`}</p>,
});

it("translates the page's text as it streams in", async () => {
  let push: (text: string) => void = () => undefined;
  let finish: (text: string) => void = () => undefined;
  const translate = vi.fn((_page, onText: (text: string) => void) => {
    push = onText;
    return new Promise<string>((resolve) => {
      finish = resolve;
    });
  });
  render(
    <WebTranslatePanel
      viewId="page-1"
      url="https://a.fr/"
      translator={translator(translate)}
      onClose={vi.fn()}
    />,
  );
  await waitFor(() => expect(translate).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("browser_webview_page_text", { request: { id: "page-1" } });
  expect(translate.mock.calls[0]![0]).toEqual(page);
  push("Hello");
  expect(await screen.findByText("Hello …")).toBeTruthy();
  finish("Hello world");
  expect(await screen.findByText("Hello world")).toBeTruthy();
});

it("says the page couldn't be translated and tries again", async () => {
  const translate = vi
    .fn()
    .mockRejectedValueOnce(new Error("Engine is busy"))
    .mockResolvedValueOnce("Hello world");
  render(
    <WebTranslatePanel
      viewId="page-1"
      url="https://a.fr/"
      translator={translator(translate)}
      onClose={vi.fn()}
    />,
  );
  expect(await screen.findByText("Engine is busy")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByText("Hello world")).toBeTruthy();
});

it("stops translating a page that went away and closes", async () => {
  const signals: AbortSignal[] = [];
  const translate = vi.fn((_page, _onText, signal: AbortSignal) => {
    signals.push(signal);
    return new Promise<string>(() => undefined);
  });
  const onClose = vi.fn();
  const { rerender } = render(
    <WebTranslatePanel
      viewId="page-1"
      url="https://a.fr/"
      translator={translator(translate)}
      onClose={onClose}
    />,
  );
  await waitFor(() => expect(signals).toHaveLength(1));
  rerender(
    <WebTranslatePanel
      viewId="page-1"
      url="https://a.fr/next"
      translator={translator(translate)}
      onClose={onClose}
    />,
  );
  await waitFor(() => expect(signals).toHaveLength(2));
  expect(signals[0]!.aborted).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: /Close/ }));
  expect(onClose).toHaveBeenCalled();
});

it("waits for a page before asking for its text", () => {
  render(<WebTranslatePanel viewId="" url="" translator={translator(vi.fn())} onClose={vi.fn()} />);
  expect(invoke).not.toHaveBeenCalled();
});
