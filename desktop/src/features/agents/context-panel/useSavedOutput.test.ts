import { renderHook } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { useSavedOutput } from "./useSavedOutput";

const context = vi.hoisted(() => ({
  account: "me",
  space: "s1",
  generation: 1,
  outputs: vi.fn(),
  open: vi.fn(),
  notify: vi.fn(),
}));
vi.mock("@misty-ui/desktop", () => ({ notify: context.notify }));
vi.mock("@/api/client/session", () => ({ readAPISessionGeneration: () => context.generation }));
vi.mock("@/features/agents/personal/agentAccount", () => ({
  useAgentAccountId: () => context.account,
  agentAccountId: () => context.account,
}));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: () => context.space,
  spaceWindow: () => ({ spaceId: context.space }),
}));
vi.mock("@/shared/lib/openRoute", () => ({ requestOpenRoute: context.open }));
vi.mock("./chatActivityApi", () => ({ chatActivityAPI: { outputs: context.outputs } }));
const output = {
  name: "chart.html",
  path: "chart.html",
  absolute: "/private/chart.html",
  size: 7,
  modifiedMs: 100,
  artifact: "art_1",
  version: 2,
};
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(context, { account: "me", space: "s1", generation: 1 });
  context.outputs.mockResolvedValue([output]);
});
it("opens exactly the linked version in another tab after rechecking the conversation", async () => {
  const { result, unmount } = renderHook(() => useSavedOutput("chat1", "s1"));
  expect(result.current({ ...output, version: null })).toBeUndefined();
  expect(result.current({ ...output, version: 0 })).toBeUndefined();
  expect(result.current({ ...output, artifact: null })).toBeUndefined();
  const open = result.current(output);
  expect(context.outputs).not.toHaveBeenCalled();
  await open?.();
  expect(context.outputs).toHaveBeenCalledExactlyOnceWith("chat1");
  expect(context.open).toHaveBeenCalledExactlyOnceWith(
    "/spaces/s1/artifacts?artifact=art_1&version=2",
    true,
  );
  unmount();
  await open?.();
  expect(context.outputs).toHaveBeenCalledTimes(1);
});
it.each([
  "account",
  "space",
  "session",
  "chat",
  "close",
  "removed",
  "newer",
  "duplicate",
  "failure",
])("doesn't follow a stale or disallowed reference after %s", async (reason) => {
  const { result, rerender, unmount } = renderHook((chat: string) => useSavedOutput(chat, "s1"), {
    initialProps: "chat1",
  });
  if (reason === "removed") context.outputs.mockResolvedValue([]);
  if (reason === "duplicate") context.outputs.mockResolvedValue([output, output]);
  if (reason === "newer") context.outputs.mockResolvedValue([{ ...output, version: 3 }]);
  if (reason === "failure") context.outputs.mockRejectedValue(new Error(output.absolute));
  const waiting = result.current(output)?.();
  if (reason === "space") context.space = "s2";
  if (reason === "account") context.account = "other";
  if (reason === "session") context.generation++;
  if (reason === "chat") rerender("chat2");
  if (reason === "close") unmount();
  await waiting;
  expect(context.outputs).toHaveBeenCalledTimes(1);
  expect(context.open).not.toHaveBeenCalled();
  expect(JSON.stringify(context.notify.mock.calls)).not.toContain(output.absolute);
  if (reason !== "close") unmount();
});
