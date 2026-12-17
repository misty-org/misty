import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useStartConversation } from "./use_start_conversation";

const env = vi.hoisted(() => ({
  owner: "me:1",
  side: "personal",
  open: vi.fn(),
  create: vi.fn(),
  refresh: vi.fn(),
  notify: vi.fn(),
}));
vi.mock("@misty/ui", () => ({ notify: env.notify }));
vi.mock("@/features/app-windows", () => ({ spaceWindow: () => ({ key: env.side }) }));
vi.mock("@/features/spaces/messages", () => ({
  socialAPI: { create: env.create },
  refreshDirectory: env.refresh,
  useDirectory: { getState: () => ({ owner: env.owner }) },
}));

afterEach(cleanup);
beforeEach(() => {
  vi.resetAllMocks();
  env.owner = "me:1";
  env.side = "personal";
  env.create.mockResolvedValue({ id: "group/one" });
});

it("starts a DM or group only once and opens its encoded route after refreshing", async () => {
  const { result } = renderHook(() => useStartConversation(env.owner, env.open));
  await act(async () => {
    const start = result.current.create;
    await Promise.all([start(["a", "b"], "Project", true), start(["a", "b"], "Project", true)]);
  });
  expect(env.create).toHaveBeenCalledExactlyOnceWith(["a", "b"], "Project", true);
  expect(env.refresh).toHaveBeenCalledOnce();
  expect(env.open).toHaveBeenCalledExactlyOnceWith("/home/messages/group%2Fone");
  expect(result.current.busy).toBe(false);
});

it.each([{ owner: "other:1" }, { owner: "me:2" }, { side: "design" }])(
  "does not refresh or open a delayed conversation after switching context %s",
  async (next) => {
    const { result } = renderHook(() => useStartConversation(env.owner, env.open));
    await act(async () => {
      const pending = result.current.create(["a"], "", false);
      Object.assign(env, next);
      await pending;
    });
    expect(env.create).toHaveBeenCalledOnce();
    expect(env.refresh).not.toHaveBeenCalled();
    expect(env.open).not.toHaveBeenCalled();
    expect(env.notify).not.toHaveBeenCalled();
    expect(result.current.busy).toBe(false);
  },
);

it("does not redirect an unrelated page if the picker closes during refresh", async () => {
  const { result, unmount } = renderHook(() => useStartConversation(env.owner, env.open));
  env.refresh.mockImplementation(() => unmount());
  await act(() => result.current.create(["a"], "", false));
  expect(env.refresh).toHaveBeenCalledOnce();
  expect(env.open).not.toHaveBeenCalled();
});
