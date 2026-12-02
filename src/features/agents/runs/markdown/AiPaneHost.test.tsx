import { act, cleanup, render, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";

const host = vi.hoisted(() => ({ account: "acct" }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  useAgentAccountId: () => host.account,
}));
vi.mock("@/features/agents/runs/invocations/store", async () => {
  const { create } = await import("zustand");
  return {
    useAiSurfaceStore: create(() => ({
      registerPane: vi.fn(),
      updatePaneAdapter: vi.fn(),
      summon: vi.fn(),
      setContextBoundary: vi.fn(),
      submit: vi.fn(),
      dismiss: vi.fn(),
      decideArtifact: vi.fn(),
      companion: {} as Record<string, unknown>,
    })),
  };
});

import { AiPaneHost, useAiSurfaceActions, useAiSurfaceAdapter } from "./AiPaneHost";
import { useAiSurfaceStore } from "@/features/agents/runs/invocations/store";

type Store = {
  registerPane: Mock;
  updatePaneAdapter: Mock;
  summon: Mock;
  setContextBoundary: Mock;
  submit: Mock;
  dismiss: Mock;
  decideArtifact: Mock;
  companion: Record<string, unknown>;
};
const store = () => (useAiSurfaceStore as unknown as { getState: () => Store }).getState();
const setStore = (patch: Partial<Store>) =>
  (useAiSurfaceStore as unknown as { setState: (p: object) => void }).setState(patch);

const adapter = (
  context: { privacy: string; spaceId?: string }[],
  extra: Record<string, unknown> = {},
) =>
  ({
    surfaceId: "notes",
    label: "Notes",
    getContext: () => context,
    ...extra,
  }) as never;

const unregister = vi.fn();

beforeEach(() => {
  host.account = "acct";
  unregister.mockReset();
  setStore({
    registerPane: vi.fn(() => unregister),
    updatePaneAdapter: vi.fn(),
    summon: vi.fn(),
    setContextBoundary: vi.fn(),
    submit: vi.fn(async () => "submitted"),
    dismiss: vi.fn(),
    decideArtifact: vi.fn(async () => "decided"),
    companion: {},
  });
});
afterEach(cleanup);

describe("AiPaneHost", () => {
  it("registers the pane with its default adapter and the narrowest context boundary", () => {
    const view = render(
      <AiPaneHost
        paneId="pane"
        defaultAdapter={adapter([
          { privacy: "shared", spaceId: "b" },
          { privacy: "shared", spaceId: "a" },
        ])}
      >
        <p>content</p>
      </AiPaneHost>,
    );
    expect(view.getByText("content")).toBeTruthy();
    expect(store().setContextBoundary).toHaveBeenCalledWith("acct", "pane", "shared:a,b");
    expect(store().registerPane).toHaveBeenCalledWith(
      expect.objectContaining({ accountId: "acct", paneId: "pane" }),
    );
    view.unmount();
    expect(unregister).toHaveBeenCalled();
  });

  it.each([
    [[{ privacy: "device" }], "private"],
    [[{ privacy: "provider" }], "provider"],
    [[], "surface:notes"],
  ])("sets the boundary for %j to %s", (context, boundary) => {
    render(
      <AiPaneHost paneId="pane" defaultAdapter={adapter(context)}>
        x
      </AiPaneHost>,
    );
    expect(store().setContextBoundary).toHaveBeenCalledWith("acct", "pane", boundary);
  });

  it("treats a context that can't be read as none", () => {
    render(
      <AiPaneHost
        paneId="pane"
        defaultAdapter={
          {
            surfaceId: "x",
            getContext: () => {
              throw new Error("no");
            },
          } as never
        }
      >
        x
      </AiPaneHost>,
    );
    expect(store().setContextBoundary).toHaveBeenCalledWith("acct", "pane", "none");
  });

  it("registers nothing while inactive or signed out", () => {
    render(
      <AiPaneHost paneId="pane" active={false} defaultAdapter={adapter([])}>
        x
      </AiPaneHost>,
    );
    host.account = "";
    render(
      <AiPaneHost paneId="pane2" defaultAdapter={adapter([])}>
        x
      </AiPaneHost>,
    );
    expect(store().registerPane).not.toHaveBeenCalled();
  });
});

describe("pane hooks", () => {
  const wrapper = (props: { children: ReactNode }) => (
    <AiPaneHost paneId="pane">{props.children}</AiPaneHost>
  );

  it("takes a feature's adapter, updates it, and drops it when the feature goes", () => {
    const first = adapter([{ privacy: "private" }]);
    const { rerender, unmount, result } = renderHook(
      ({ value }) => {
        useAiSurfaceAdapter(value);
        return useAiSurfaceActions();
      },
      { wrapper, initialProps: { value: first } },
    );
    expect(result.current.available).toBe(true);
    expect(store().updatePaneAdapter).toHaveBeenCalledWith("acct", "pane", first);
    const second = adapter([{ privacy: "provider" }]);
    rerender({ value: second });
    expect(store().updatePaneAdapter).toHaveBeenLastCalledWith("acct", "pane", second);
    expect(store().setContextBoundary).toHaveBeenCalledWith("acct", "pane", "provider");
    unmount();
  });

  it("summons the companion and runs actions for the pane", async () => {
    const plain = adapter([]);
    const { result } = renderHook(
      () => {
        useAiSurfaceAdapter(plain);
        return useAiSurfaceActions();
      },
      { wrapper },
    );
    act(() => result.current.open());
    act(() => result.current.summon());
    expect(store().summon).toHaveBeenCalledWith("acct", "pane");
    await expect(result.current.runAction({ id: "go" } as never)).resolves.toBe("submitted");
    await expect(result.current.decideProposal("accept")).resolves.toBeUndefined();
  });

  it("decides a proposal waiting in this pane and says when it is stale", async () => {
    setStore({
      companion: { accountId: "acct", paneId: "pane", approval: { artifact: { id: "art" } } },
    });
    const stale = adapter([], { canApply: () => false });
    const { result } = renderHook(
      () => {
        useAiSurfaceAdapter(stale);
        return useAiSurfaceActions();
      },
      { wrapper },
    );
    expect(result.current.proposal).toEqual({ id: "art" });
    expect(result.current.proposalStale).toBe(true);
    await expect(result.current.decideProposal("reject")).resolves.toBe("decided");
    expect(store().decideArtifact).toHaveBeenCalledWith(
      "acct",
      "pane",
      expect.anything(),
      { id: "art" },
      "reject",
    );
  });

  it("is unavailable outside a pane", async () => {
    const { result } = renderHook(() => useAiSurfaceActions());
    expect(result.current.available).toBe(false);
    expect(result.current.proposal).toBeUndefined();
    await expect(result.current.runAction({ id: "x" } as never)).resolves.toBeUndefined();
  });
});
