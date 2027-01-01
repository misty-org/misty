import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { useAgentBrowserPip } from "./agentBrowserPipStore";
import {
  addBrowserTab,
  browserTabActed,
  finishTaskViews,
  lookAtPage,
  removeBrowserTab,
  resetAgentBrowser,
  updateBrowserTab,
} from "./agentBrowserStore";
import { LINGER_MS, usePictured } from "./usePictured";

const add = (scopeId: string, view = "main") =>
  addBrowserTab(
    "chat",
    { id: view, label: view, taskId: "task" },
    {
      scopeId,
      title: "",
      url: `https://example.com/${scopeId}`,
      viewId: `agent-${scopeId}`,
      runId: "run-1",
    },
  );
const pip = () => useAgentBrowserPip.getState();
const pictured = (chosen?: string) =>
  renderHook((props: { chosen?: string }) => usePictured("chat", props.chosen), {
    initialProps: { chosen },
  });

beforeEach(() => {
  vi.useFakeTimers();
  resetAgentBrowser();
  useAgentBrowserPip.setState({ shown: {}, closed: {}, pinned: null, popped: null });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("comes by itself, follows the agent, and goes soon after the work is done", () => {
  const { result } = pictured();
  expect(result.current).toBeUndefined();
  act(() => add("a"));
  expect(result.current).toMatchObject({ scope: "a", viewId: "agent-a", working: true });
  act(() => add("b"));
  expect(result.current?.scope).toBe("b");
  act(() => browserTabActed("a"));
  expect(result.current?.scope).toBe("a");
  act(() => finishTaskViews("task"));
  expect(result.current).toMatchObject({ scope: "a", working: false });
  act(() => vi.advanceTimersByTime(LINGER_MS));
  expect(result.current).toBeUndefined();
});

it("stays with one agent while another one works in its own pages", () => {
  const { result } = pictured();
  act(() => add("a"));
  vi.advanceTimersByTime(10);
  act(() => add("b", "helper"));
  expect(result.current?.scope).toBe("a");
});

it("goes with its page, and doesn't cover the page itself", () => {
  const { result } = pictured();
  act(() => add("a"));
  let leave = () => {};
  act(() => {
    leave = lookAtPage("a");
  });
  expect(result.current).toBeUndefined();
  act(() => leave());
  expect(result.current?.scope).toBe("a");
  act(() => updateBrowserTab("a", { viewId: "" }));
  expect(result.current).toBeUndefined();
  act(() => updateBrowserTab("a", { viewId: "agent-a2" }));
  expect(result.current?.viewId).toBe("agent-a2");
  act(() => removeBrowserTab("a"));
  expect(result.current).toBeUndefined();
});

it("stays closed for the run it was closed for, unless the person floats a page again", () => {
  const { result, rerender } = pictured();
  act(() => add("a"));
  act(() => pip().close("chat", "run-1"));
  expect(result.current).toBeUndefined();
  act(() => browserTabActed("a"));
  expect(result.current).toBeUndefined();
  act(() => updateBrowserTab("a", { runId: "run-2" }));
  expect(result.current?.runId).toBe("run-2");
  act(() => pip().close("chat", "run-2"));
  act(() => pip().pin({ conversationId: "chat", scope: "a" }));
  rerender({ chosen: "a" });
  expect(result.current?.scope).toBe("a");
});

it("lets go of a page the person chose once the work on it is done, but not one they chose after", () => {
  act(() => add("a"));
  pip().pin({ conversationId: "chat", scope: "a" });
  const { rerender } = pictured("a");
  act(() => finishTaskViews("task"));
  act(() => vi.advanceTimersByTime(LINGER_MS));
  expect(pip().pinned).toBeNull();
  rerender({ chosen: undefined });
  act(() => browserTabActed("a"));
  act(() => finishTaskViews("task"));
  act(() => pip().pin({ conversationId: "chat", scope: "a" }));
  rerender({ chosen: "a" });
  act(() => vi.advanceTimersByTime(LINGER_MS));
  expect(pip().pinned?.scope).toBe("a");
});

it("goes back to the agent's page when the one the person chose closes", () => {
  act(() => add("a"));
  const { result } = pictured("a");
  act(() => add("b"));
  expect(result.current).toMatchObject({ scope: "a", working: false });
  act(() => removeBrowserTab("a"));
  expect(result.current).toMatchObject({ scope: "b", working: true });
});

it("shows a page the person chose while nobody works on it", () => {
  add("a");
  finishTaskViews("task");
  const { result } = pictured("a");
  act(() => vi.advanceTimersByTime(LINGER_MS * 2));
  expect(result.current).toMatchObject({ scope: "a", working: false });
});
