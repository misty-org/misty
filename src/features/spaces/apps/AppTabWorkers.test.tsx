import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { useAppTabWorkers } from "./AppTabWorkers";
import { noteRunningApp, useAppControl } from "./app_screen";

let stop = () => {};

beforeEach(() => {
  useAppControl.setState({ agents: {}, crew: {}, held: {}, fast: {} });
  stop = noteRunningApp({
    instance: "inst",
    spaceId: "s 1",
    appId: "sketch",
    appName: "Sketch",
    screen: {} as never,
    frame: () => null,
  });
});

afterEach(() => stop());

describe("useAppTabWorkers", () => {
  it("lists the agents working in an app's tab", () => {
    const { result } = renderHook(() => useAppTabWorkers());
    expect(result.current("/spaces/s%201/app/sketch")).toBeUndefined();
    act(() =>
      useAppControl
        .getState()
        .point("inst", { agentId: "ag", name: "Scout", x: 0, y: 0, doing: "Drawing" }),
    );
    expect(result.current("/spaces/s%201/app/sketch?file=1")).toEqual([
      expect.objectContaining({ id: "ag", name: "Scout", doing: "Drawing" }),
    ]);
  });

  it("lists nobody while the person holds control, for other tabs or apps not running", () => {
    const { result } = renderHook(() => useAppTabWorkers());
    act(() => useAppControl.getState().point("inst", { agentId: "ag", name: "Scout", x: 0, y: 0 }));
    expect(result.current(undefined)).toBeUndefined();
    expect(result.current("/spaces/s%201/chat")).toBeUndefined();
    expect(result.current("/spaces/s%201/app/other")).toBeUndefined();
    act(() => useAppControl.getState().takeBack("inst"));
    expect(result.current("/spaces/s%201/app/sketch")).toBeUndefined();
  });
});
