import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => {
  const misty = { current: { conversations: [] as unknown[] } };
  const listeners = new Set<() => void>();
  return {
    misty,
    listeners,
    store: {
      getState: () => misty.current,
      setState: (patch: Record<string, unknown>) => {
        misty.current = { ...misty.current, ...patch };
        for (const listener of [...listeners]) listener();
      },
      subscribe: (listener: () => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    },
  };
});

vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: host.store,
}));
vi.mock("./companion_pictures", () => ({ withPictures: (elements: unknown[]) => elements }));

import { CursorCompanionSketch } from "./cursor_companion_sketch";

const fence = "```";
const drawing = (header: string, ids: string[], closed = true) =>
  [
    "Look.",
    fence + "misty-sketch",
    header,
    ...ids.map(
      (id, i) => `{"id":"${id}","type":"rectangle","x":${i * 100},"y":0,"width":80,"height":40}`,
    ),
    ...(closed ? [fence] : []),
  ].join("\n");

function fakeSession() {
  const changes: Record<string, unknown>[] = [];
  const s = {
    turn: 2,
    current: 2,
    state: {} as {
      sketch?: {
        id: string;
        surface: string;
        elements: { id: string }[];
        displayId?: number;
        done: boolean;
      };
    },
    captures: [
      {
        primary: true,
        screen: "screen1",
        width: 1000,
        height: 500,
        display: { id: 7, x: 100, y: 50, width: 2000, height: 1000 },
      },
    ] as Record<string, unknown>[],
    active: (turn: number) => turn === s.current,
    change: (next: Record<string, unknown>) => {
      changes.push(next);
      Object.assign(s.state, next);
    },
  };
  return { s, changes };
}

const reply = (content: string, state = "running") =>
  host.store.setState({
    conversations: [
      { id: "c", messages: [{ role: "assistant", invocationId: "inv", content, state }] },
    ],
  });

beforeEach(() => {
  host.listeners.clear();
  host.misty.current = { conversations: [] };
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

describe("CursorCompanionSketch", () => {
  it("draws a board as a task's reply streams, then clears it a while after it ends", () => {
    const { s, changes } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.follow("inv");
    expect(changes).toHaveLength(0);
    reply(drawing('{"surface":"board","title":"Gears"}', ["a"], false));
    expect(s.state.sketch).toMatchObject({
      id: "inv",
      surface: "board",
      title: "Gears",
      displayId: 7,
      done: false,
    });
    reply(drawing('{"surface":"board","title":"Gears"}', ["a"], false));
    expect(changes).toHaveLength(1);
    reply(drawing('{"surface":"board","title":"Gears"}', ["a", "b"]), "completed");
    expect(s.state.sketch!.elements.map((e) => e.id)).toEqual(["a", "b"]);
    expect(host.listeners.size).toBe(0);
    vi.advanceTimersByTime(60_000);
    expect(s.state.sketch).toBeUndefined();
  });

  it("maps marks on the screen to the display they were drawn on", () => {
    const { s } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.show(drawing('{"surface":"screen","screen":"screen1"}', ["a"]), "voice:1");
    expect(s.state.sketch).toMatchObject({ id: "voice:1", surface: "screen", displayId: 7 });
    sketch.readOut();
    vi.advanceTimersByTime(2_500);
    expect(s.state.sketch).toBeUndefined();
  });

  it("draws nothing on a screen it never saw", () => {
    const { s, changes } = fakeSession();
    s.captures = [];
    const sketch = new CursorCompanionSketch(s as never);
    sketch.show(drawing('{"surface":"screen"}', ["a"]), "voice:1");
    expect(changes).toHaveLength(0);
  });

  it("shows only the parts read out so far", () => {
    const { s } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.show(drawing('{"surface":"board"}', ["a", "b", "c"]), "voice:2", new Set(["b"]));
    expect(s.state.sketch!.elements.map((e) => e.id)).toEqual(["b"]);
    sketch.show("no drawing here", "voice:3");
    expect(s.state.sketch!.id).toBe("voice:2");
  });

  it("keeps a board up for half a minute after it was read out", () => {
    const { s } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.show(drawing('{"surface":"board"}', ["a"]), "voice:4");
    sketch.readOut();
    vi.advanceTimersByTime(29_000);
    expect(s.state.sketch).toBeDefined();
    vi.advanceTimersByTime(1_000);
    expect(s.state.sketch).toBeUndefined();
  });

  it("leaves the drawing to a newer turn", () => {
    const { s } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.show(drawing('{"surface":"board"}', ["a"]), "voice:5");
    sketch.release(1_000);
    s.current = 3;
    vi.advanceTimersByTime(1_000);
    expect(s.state.sketch).toBeDefined();
  });

  it("stops following a reply once the turn moved on", () => {
    const { s, changes } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.follow("inv");
    s.current = 9;
    reply(drawing('{"surface":"board"}', ["a"]));
    expect(changes).toHaveLength(0);
    expect(host.listeners.size).toBe(0);
  });

  it("does nothing to release or clear when nothing is drawn", () => {
    const { s, changes } = fakeSession();
    const sketch = new CursorCompanionSketch(s as never);
    sketch.release();
    sketch.clear();
    expect(changes).toHaveLength(0);
  });
});
