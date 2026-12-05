import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const notify = vi.fn();
const openUrl = vi.fn(async (_url: string) => undefined);
const points = new Map<string, (event: { payload: unknown }) => void>();
const bounds = vi.hoisted(() => ({ value: { x: 0, y: 0, width: 400, height: 300 } as unknown }));

interface FakeLink {
  mount: string;
  frame: { postMessage: () => void };
  ready: Set<() => void>;
  left: Set<() => void>;
  events: Set<(kind: string, body: unknown) => void>;
  takeBytes: ReturnType<typeof vi.fn>;
  dispose: ReturnType<typeof vi.fn>;
}
const links: FakeLink[] = [];

vi.mock("@/native", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: (url: string) => openUrl(url),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    points.set(name, handler);
    return () => points.delete(name);
  }),
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: (...args: unknown[]) => notify(...args),
}));
vi.mock("@/features/browser", () => ({
  usePresentedPageHost: () => {},
  visibleBrowserBounds: () => bounds.value,
}));
vi.mock("./native_app_link", () => ({
  createAppPageLink: (mount: string) => {
    const link: FakeLink = {
      mount,
      frame: { postMessage: () => {} },
      ready: new Set(),
      left: new Set(),
      events: new Set(),
      takeBytes: vi.fn(async () => new Uint8Array([7])),
      dispose: vi.fn(),
    };
    links.push(link);
    return {
      mount,
      frame: link.frame,
      onReady: (listener: () => void) => (
        link.ready.add(listener),
        () => link.ready.delete(listener)
      ),
      onLeft: (listener: () => void) => (link.left.add(listener), () => link.left.delete(listener)),
      onPageEvent: (listener: (kind: string, body: unknown) => void) => (
        link.events.add(listener),
        () => link.events.delete(listener)
      ),
      takeBytes: link.takeBytes,
      dispose: link.dispose,
    };
  },
}));

import { TooltipProvider } from "@misty/ui";
import { AppPageStage } from "./AppPageStage";
import { openForAgent, runningKey, useAppControl } from "./app_screen";

const last = () => links[links.length - 1]!;
const emit = (kind: string, body: unknown) =>
  act(() => last().events.forEach((fn) => fn(kind, body)));

function route(responses: Record<string, unknown>) {
  invoke.mockImplementation(async (command: string) => {
    const answer = responses[command];
    if (answer instanceof Error) throw answer;
    return answer;
  });
}

type StageProps = Parameters<typeof AppPageStage>[0];

function stage(more: Partial<Omit<StageProps, "start">> = {}) {
  const props = {
    spaceId: "s1",
    appId: "sketch",
    version: "1.0.0",
    appName: "Sketch",
    instance: "inst",
    start: vi.fn<StageProps["start"]>(),
    leave: vi.fn(),
    save: vi.fn(async () => undefined),
    onChannel: vi.fn(),
    ...more,
  };
  const view = render(
    <TooltipProvider>
      <AppPageStage {...props} />
    </TooltipProvider>,
  );
  return { ...view, props };
}

beforeEach(() => {
  links.length = 0;
  points.clear();
  invoke.mockReset();
  notify.mockReset();
  openUrl.mockClear();
  bounds.value = { x: 0, y: 0, width: 400, height: 300 };
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) =>
    window.setTimeout(() => callback(0), 0),
  );
  vi.stubGlobal("cancelAnimationFrame", (id: number) => window.clearTimeout(id));
  useAppControl.setState({ agents: {}, crew: {}, held: {}, fast: {} });
  route({
    space_app_page_open: { channel: true },
    space_app_page_place: true,
    space_app_page_hide: undefined,
    space_app_page_close: undefined,
    space_app_page_lower: undefined,
    space_app_page_permission_answer: undefined,
    agent_run_cancel: undefined,
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const opened = () =>
  waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("space_app_page_open", {
      request: expect.objectContaining({ appId: "sketch", version: "1.0.0", spaceId: "s1" }),
    }),
  );

describe("AppPageStage", () => {
  it("opens the app's page where its stage is and starts the app once the page is ready", async () => {
    const { props } = stage();
    await opened();
    const request = invoke.mock.calls.find(([name]) => name === "space_app_page_open")![1] as {
      request: Record<string, unknown>;
    };
    expect(request.request).toMatchObject({ x: 0, y: 0, width: 400, height: 300 });
    expect(String(request.request.mount)).toMatch(/^sketch-[0-9a-f]{24}$/);
    await waitFor(() => expect(props.onChannel).toHaveBeenCalledWith(true));
    act(() => last().ready.forEach((fn) => fn()));
    expect(props.start).toHaveBeenCalledWith(
      last().frame,
      expect.any(HTMLElement),
      expect.objectContaining({ mount: last().mount }),
    );
    act(() => last().left.forEach((fn) => fn()));
    expect(props.leave).toHaveBeenCalled();
  });

  it("passes on where an agent points in the page", async () => {
    const { props } = stage();
    await opened();
    act(() => last().ready.forEach((fn) => fn()));
    const page = props.start.mock.calls[0]![2] as {
      mount: string;
      onPoint(listener: (spot: unknown) => void): () => void;
    };
    const listener = vi.fn();
    const stop = page.onPoint(listener);
    await waitFor(() => expect(points.has("misty://app-page-point")).toBe(true));
    const point = points.get("misty://app-page-point")!;
    point({ payload: { mount: "other", agent: "a", x: 1, y: 1 } });
    point({ payload: { mount: page.mount, agent: "a", x: 0.5, y: 0.25 } });
    expect(listener).toHaveBeenCalledTimes(1);
    expect(listener).toHaveBeenCalledWith({ mount: page.mount, agent: "a", x: 0.5, y: 0.25 });
    stop();
  });

  it("asks before the app uses the camera and microphone and passes on the answer", async () => {
    stage();
    await opened();
    emit("permission", { id: "q1", kinds: ["camera", "microphone", "geolocation"] });
    expect(
      await screen.findByText("Let Sketch use your camera, microphone and location?"),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Allow" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_permission_answer", {
        mount: last().mount,
        id: "q1",
        allow: true,
      }),
    );
  });

  it("refuses a permission when the person declines and says when the answer fails", async () => {
    route({
      space_app_page_open: { channel: false },
      space_app_page_permission_answer: new Error("gone"),
    });
    stage();
    await opened();
    emit("permission", { id: "q2", kinds: ["microphone"] });
    expect(await screen.findByText("Let Sketch use your microphone?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Don't allow" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_permission_answer", {
        mount: last().mount,
        id: "q2",
        allow: false,
      }),
    );
    await waitFor(() => expect(notify).toHaveBeenCalledWith({ message: "gone", tone: "error" }));
  });

  it("offers to open an outside address the app tried to go to, a few times at most", async () => {
    stage();
    await opened();
    emit("navigation-refused", { url: "https://example.com/a", host: "example.com" });
    emit("navigation-refused", { url: "https://example.com/b", host: "example.com" });
    emit("navigation-refused", { url: "ftp://files.example", host: "files.example" });
    emit("navigation-refused", { url: "https://x.example", host: "" });
    expect(notify).toHaveBeenCalledTimes(1);
    const notice = notify.mock.calls[0]![0] as {
      message: string;
      action: { label: string; onSelect(): void };
    };
    expect(notice.message).toBe("Sketch tried to open example.com.");
    notice.action.onSelect();
    expect(openUrl).toHaveBeenCalledWith("https://example.com/a");
    emit("navigation-refused", { url: "https://b.example", host: "b.example" });
    emit("navigation-refused", { url: "https://c.example", host: "c.example" });
    emit("navigation-refused", { url: "https://d.example", host: "d.example" });
    expect(notify).toHaveBeenCalledTimes(3);
  });

  it("says when an outside address didn't open", async () => {
    openUrl.mockRejectedValueOnce(new Error("no browser"));
    stage();
    await opened();
    emit("navigation-refused", { url: "mailto:a@b.c", host: "b.c" });
    (notify.mock.calls[0]![0] as { action: { onSelect(): void } }).action.onSelect();
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({
        message: "b.c didn't open: no browser",
        tone: "error",
      }),
    );
  });

  it("saves what the app downloads into Files", async () => {
    const { props } = stage();
    await opened();
    emit("download", { reference: "r1", name: "pic.png", mime: "image/png" });
    await waitFor(() => expect(notify).toHaveBeenCalledWith({ message: "Saved pic.png to Files" }));
    expect(last().takeBytes).toHaveBeenCalledWith("r1");
    expect(props.save).toHaveBeenCalledWith({
      name: "pic.png",
      mime: "image/png",
      data: new Uint8Array([7]),
    });
  });

  it("says when a download couldn't be saved or failed in the app", async () => {
    const save = vi.fn(async () => {
      throw new Error("full");
    });
    stage({ save });
    await opened();
    emit("download", { reference: "r1", name: "blob" });
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({
        message: "blob wasn't saved to Files: full",
        tone: "error",
      }),
    );
    expect(save).toHaveBeenCalledWith(
      expect.objectContaining({ mime: "application/octet-stream" }),
    );
    emit("download-failed", { message: "Too big" });
    expect(notify).toHaveBeenCalledWith({ message: "Too big", tone: "error" });
    emit("download", "not a record");
    expect(notify).toHaveBeenCalledTimes(2);
  });

  it("shows the failure with Try again, which opens a fresh page", async () => {
    route({ space_app_page_open: new Error("WebKit crashed"), space_app_page_close: undefined });
    stage();
    expect(await screen.findByText("WebKit crashed")).toBeTruthy();
    const first = last().mount;
    route({ space_app_page_open: { channel: true }, space_app_page_close: undefined });
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(last().mount).not.toBe(first));
    expect(invoke).toHaveBeenCalledWith("space_app_page_close", { request: { mount: first } });
    expect(links[0]!.dispose).toHaveBeenCalled();
  });

  it("moves the page as its stage moves, hides it when hidden and closes it when gone", async () => {
    const { unmount } = stage();
    await opened();
    bounds.value = { x: 10, y: 0, width: 400, height: 300 };
    act(() => window.dispatchEvent(new Event("resize")));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_place", {
        request: { mount: last().mount, x: 10, y: 0, width: 400, height: 300 },
      }),
    );
    bounds.value = null;
    act(() => window.dispatchEvent(new Event("resize")));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_hide", {
        request: { mount: last().mount },
      }),
    );
    const mount = last().mount;
    unmount();
    expect(invoke).toHaveBeenCalledWith("space_app_page_close", { request: { mount } });
  });

  it("says the app closed when its page is gone on a move", async () => {
    stage();
    await opened();
    route({ space_app_page_place: false });
    bounds.value = { x: 20, y: 0, width: 400, height: 300 };
    act(() => window.dispatchEvent(new Event("resize")));
    expect(await screen.findByText("Sketch closed.")).toBeTruthy();
  });

  it("opens a hidden page for an agent that asked for the app, then keeps it hidden", async () => {
    bounds.value = null;
    const { props } = stage();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(invoke).not.toHaveBeenCalledWith("space_app_page_open", expect.anything());
    act(() => openForAgent(runningKey("s1", "sketch")));
    await opened();
    const request = invoke.mock.calls.find(([name]) => name === "space_app_page_open")![1] as {
      request: Record<string, unknown>;
    };
    expect(request.request).toMatchObject({ x: 0, y: 0, width: 1280, height: 800 });
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_hide", {
        request: { mount: last().mount },
      }),
    );
    expect(props.onChannel).toHaveBeenCalledWith(true);
  });

  it("lowers the page under the work cover while an agent drives it, and Stop ends its runs", async () => {
    stage();
    await opened();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_lower", {
        request: { mount: last().mount, lowered: false },
      }),
    );
    act(() =>
      useAppControl.getState().point("inst", {
        agentId: "ag",
        name: "Scout",
        runId: "run-1",
        x: 0.5,
        y: 0.5,
        doing: "Drawing",
      }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("space_app_page_lower", {
        request: { mount: last().mount, lowered: true },
      }),
    );
    const stop = await screen.findByRole("button", { name: "Stop" });
    fireEvent.click(stop);
    expect(invoke).toHaveBeenCalledWith("agent_run_cancel", { runId: "run-1" });
    expect(useAppControl.getState().agents.inst).toBeUndefined();
  });
});
