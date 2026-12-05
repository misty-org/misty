import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as VitestModule from "vitest";

const made = vi.hoisted(() => ({ sessions: [] as FakeAgents[] }));
interface FakeAgents {
  key: Uint8Array;
  others: number;
  nameOf: (id: string) => string;
  list: unknown[];
  listeners: Set<() => void>;
  setKey: ReturnType<typeof VitestModule.vi.fn>;
  dispose: ReturnType<typeof VitestModule.vi.fn>;
  toggle: ReturnType<typeof VitestModule.vi.fn>;
  remove: ReturnType<typeof VitestModule.vi.fn>;
  stopTurn: ReturnType<typeof VitestModule.vi.fn>;
  subscribe: (listener: () => void) => () => void;
  agents: () => unknown[];
  publish(list: unknown[]): void;
}
vi.mock("./call_agents", async () => {
  const { vi } = await import("vitest");
  return {
    CallAgents: class {
      others = 0;
      nameOf = (id: string) => id;
      list: unknown[] = [];
      listeners = new Set<() => void>();
      setKey = vi.fn();
      dispose = vi.fn();
      toggle = vi.fn();
      remove = vi.fn();
      stopTurn = vi.fn();
      constructor(
        readonly room: unknown,
        readonly key: Uint8Array,
      ) {
        made.sessions.push(this as unknown as FakeAgents);
      }
      subscribe = (listener: () => void) => {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
      };
      agents = () => this.list;
      publish(list: unknown[]) {
        this.list = list;
        for (const listener of this.listeners) listener();
      }
    },
  };
});
const agentsFeature = vi.hoisted(() => ({ profiles: [] as { id: string; name: string }[] }));
vi.mock("@/features/agents", () => ({
  callAgents: () => agentsFeature.profiles,
  setActiveCallAgents: () => undefined,
  kitOf: () => ({ skills: [], plugins: [], mcp_servers: [], connectors: [] }),
  missingKit: () => [],
  missingKitLine: () => "",
  useComputerKit: () => null,
}));
const speech = vi.hoisted(() => ({ support: { speaking: true, recognition: true } as unknown }));
vi.mock("@/features/voice", () => ({ useSpeechSupport: () => speech.support }));

import { useCallAgent } from "./UseCallAgent";
import type { ActiveCall } from "./call_store";

const call = (state: "live" | "connecting" = "live") =>
  ({ key: new Uint8Array([1]), state, place: { kind: "dm", dmId: "d" } }) as unknown as ActiveCall;
const room = {} as never;

beforeEach(() => {
  agentsFeature.profiles = [{ id: "ag_1", name: "Scout" }];
  speech.support = { speaking: true, recognition: true };
});

afterEach(() => {
  cleanup();
  made.sessions.length = 0;
});

it("starts the agents for a room, passes on who is there and lets them go with the room", () => {
  const nameOf = (id: string) => `name ${id}`;
  const { rerender, unmount, result } = renderHook(
    ({ r, key }) => useCallAgent({ room: r, call: call(), key, others: 2, nameOf }),
    { initialProps: { r: null as never, key: undefined as Uint8Array<ArrayBuffer> | undefined } },
  );
  expect(made.sessions).toHaveLength(0);
  expect(result.current.agents).toEqual([]);
  rerender({ r: room, key: undefined });
  const session = made.sessions[0];
  expect(session.key).toEqual(new Uint8Array([1]));
  expect(session.others).toBe(2);
  expect(session.nameOf("x")).toBe("name x");
  const next = new Uint8Array([2]);
  rerender({ r: room, key: next });
  expect(session.setKey).toHaveBeenLastCalledWith(next);
  result.current.remove?.("ag_1");
  expect(session.remove).toHaveBeenCalledWith("ag_1");
  unmount();
  expect(session.dispose).toHaveBeenCalled();
});

it("shows your working agents with a way to stop them", () => {
  const { result } = renderHook(() =>
    useCallAgent({ room, call: call(), others: 0, nameOf: (id) => id }),
  );
  const session = made.sessions[0];
  act(() =>
    session.publish([
      { key: "a", name: "Scout", mine: true, state: "thinking", profile: { id: "ag_1" } },
      { key: "b", name: "Atlas", mine: true, state: "working", profile: { id: "ag_2" } },
      { key: "c", name: "Echo", mine: false, state: "working" },
      { key: "d", name: "Iris", mine: true, state: "listening" },
    ]),
  );
  render(<>{result.current.rows}</>);
  expect(screen.getByText("Thinking")).toBeTruthy();
  expect(screen.getByText("Working")).toBeTruthy();
  expect(screen.queryByText("Echo")).toBeNull();
  fireEvent.click(screen.getAllByRole("button", { name: "Stop" })[1]);
  expect(session.stopTurn).toHaveBeenCalledWith("ag_2");
});

it("offers your agents to bring into a live call", () => {
  agentsFeature.profiles = [
    { id: "ag_1", name: "Scout" },
    { id: "ag_2", name: "Atlas" },
  ];
  const { result } = renderHook(() =>
    useCallAgent({ room, call: call(), others: 0, nameOf: (id) => id }),
  );
  const session = made.sessions[0];
  act(() =>
    session.publish([
      { key: "a", name: "Scout", mine: true, state: "listening", profile: { id: "ag_1" } },
    ]),
  );
  render(<>{result.current.trigger}</>);
  fireEvent.keyDown(screen.getByRole("button", { name: "Agents" }), { key: "Enter" });
  expect(screen.getByRole("menuitemcheckbox", { name: "Scout" }).getAttribute("aria-checked")).toBe(
    "true",
  );
  fireEvent.click(screen.getByRole("menuitemcheckbox", { name: "Atlas" }));
  expect(session.toggle).toHaveBeenCalledWith({ id: "ag_2", name: "Atlas" });
});

it("offers no agents without speech, and none before the call is live", () => {
  speech.support = { speaking: true, recognition: false };
  const quiet = renderHook(() =>
    useCallAgent({ room, call: call(), others: 0, nameOf: (id) => id }),
  );
  expect(quiet.result.current.trigger).toBeNull();
  speech.support = { speaking: true, recognition: true };
  const early = renderHook(() =>
    useCallAgent({ room, call: call("connecting"), others: 0, nameOf: (id) => id }),
  );
  render(<>{early.result.current.trigger}</>);
  expect((screen.getByRole("button", { name: "Agents" }) as HTMLButtonElement).disabled).toBe(true);
});
