import { cleanup, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as EnginesApiModule from "@/features/agents/engines/engines_api";

const m = vi.hoisted(() => ({
  invoke: vi.fn(),
  capture: vi.fn(),
  chooseMode: vi.fn(),
  choose: vi.fn(),
  remember: vi.fn(),
  vimToggle: vi.fn(),
  engineModels: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: m.invoke }));
vi.mock("@/features/agents/runs/invocations/capture_attachment", () => ({
  captureAttachmentFromDataUrl: m.capture,
}));
vi.mock("@/features/agents/conversations/view/engine/EngineFastItem", () => ({
  EngineFastItem: () => null,
}));
vi.mock("@/features/agents/plans/permission_mode", () => ({ chooseEngineMode: m.chooseMode }));
vi.mock("./composer_choices", () => ({
  useComposerChoices: { getState: () => ({ choose: m.choose }) },
  useModelEfforts: { getState: () => ({ remember: m.remember }) },
  rememberedEffort: () => undefined,
}));
vi.mock("./composer_vim", () => ({
  useComposerVim: { getState: () => ({ toggle: m.vimToggle }) },
}));
vi.mock("@/features/agents/engines/engines_api", async (actual) => ({
  ...(await actual<typeof EnginesApiModule>()),
  engineModels: m.engineModels,
}));

import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from "@misty/ui";
import type { ReactElement, ReactNode } from "react";
import type { EngineModel } from "@/features/agents/engines/engines_api";
import { engineModeItem, modelEffortItem, useEngineModels } from "./ComposerControls";

const Menu = (props: { children: ReactNode }) => (
  <DropdownMenu open>
    <DropdownMenuTrigger>Menu</DropdownMenuTrigger>
    <DropdownMenuContent>{props.children}</DropdownMenuContent>
  </DropdownMenu>
);

const openTrigger = (name: RegExp) =>
  fireEvent.pointerDown(screen.getByRole("button", { name }), { button: 0, pointerType: "mouse" });

const models: EngineModel[] = [
  {
    id: "big",
    label: "Big model",
    default: true,
    efforts: [
      { id: "low", name: "Quick" },
      { id: "high", name: "Careful" },
    ],
    defaultEffort: "high",
  },
  { id: "small", label: "Small model", default: false, section: "more" },
];

beforeEach(() => {
  for (const fn of Object.values(m)) fn.mockReset();
});
afterEach(cleanup);

describe("engineModeItem", () => {
  const modes = [
    { id: "default", label: "Ask first", kind: "asks" },
    { id: "auto", label: "Auto", kind: "no_asking" },
  ] as never[];

  it("offers no mode picker with fewer than two modes", () => {
    expect(engineModeItem({ modes: modes.slice(0, 1), current: modes[0] })).toBeNull();
    expect(engineModeItem({ modes, current: undefined })).toBeNull();
  });

  it("switches the chat's mode", async () => {
    const item = engineModeItem({
      conversationId: "c1",
      modes,
      current: modes[0],
    })!;
    render(<>{item.render!("full")}</>);
    openTrigger(/Mode/);
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "Auto" }));
    expect(m.chooseMode).toHaveBeenCalledWith("c1", modes[1]);
  });

  it("shows as an icon when the bar is short of room", () => {
    const item = engineModeItem({ modes, current: modes[1] })!;
    render(<>{item.render!("icon")}</>);
    expect(screen.getByRole("button", { name: "Mode: Auto" })).toBeTruthy();
  });
});

describe("useEngineModels", () => {
  it("lists an outside engine's models and none for Misty", async () => {
    m.engineModels.mockResolvedValue(models);
    const { result, rerender } = renderHook(({ engine }) => useEngineModels(engine), {
      initialProps: { engine: "claude" as string | undefined },
    });
    await vi.waitFor(() => expect(result.current).toEqual(models));
    rerender({ engine: "misty" });
    expect(result.current).toBeUndefined();
  });
});

describe("modelEffortItem", () => {
  const base = {
    accountId: "acct",
    conversationId: "c1",
    engine: "claude",
    choices: { model: "", effort: "" },
  };

  it("offers nothing for Misty itself", () => {
    expect(modelEffortItem({ ...base, engine: "misty" })).toBeNull();
    expect(modelEffortItem({ ...base, engine: undefined })).toBeNull();
  });

  it("names the default model and its effort, and picks another model from its menu", async () => {
    const item = modelEffortItem({ ...base, models })!;
    expect(item.label).toBe("Big model, Careful");
    render(<Menu>{item.menu}</Menu>);
    expect(screen.getByText("Quick")).toBeTruthy();
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Small model" }));
    expect(m.choose).toHaveBeenCalledWith("acct", "c1", { model: "small", effort: "" });
  });

  it("adds to the current model and restores a single choice on deselection", () => {
    const onModelsChange = vi.fn();
    const toggle = (selectedModels?: string[]) => {
      const item = modelEffortItem({ ...base, models, selectedModels, onModelsChange })!;
      const picker = item.render!("full") as ReactElement<{ onToggleModel(id: string): void }>;
      return picker.props.onToggleModel;
    };
    toggle()("small");
    expect(onModelsChange).toHaveBeenCalledWith(["big", "small"]);
    expect(m.choose).not.toHaveBeenCalled();
    toggle(["big", "small"])("big");
    expect(onModelsChange).toHaveBeenLastCalledWith([]);
    expect(m.choose).toHaveBeenCalledWith("acct", "c1", { model: "small", effort: "" });
  });

  it("sets the effort for the current model and remembers it", async () => {
    const item = modelEffortItem({ ...base, models, choices: { model: "big", effort: "low" } })!;
    expect(item.label).toBe("Big model, Quick");
    render(<Menu>{item.menu}</Menu>);
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Careful" }));
    expect(m.choose).toHaveBeenCalledWith("acct", "c1", { effort: "high" });
    expect(m.remember).toHaveBeenCalledWith("claude", "big", "high");
  });

  it("keeps a chosen model the engine didn't list, and says Default model with none", () => {
    expect(
      modelEffortItem({ ...base, models, choices: { model: "claude-custom-1", effort: "" } })!
        .label,
    ).toMatch(/custom/i);
    expect(modelEffortItem({ ...base, models: [] })!.label).toBe("Default model");
  });

  it("draws the model picker in the bar", () => {
    const item = modelEffortItem({ ...base, models })!;
    const view = render(<>{item.render!("full")}</>);
    expect(view.container.textContent).toContain("Big model");
  });
});

const owner = vi.hoisted(() => ({ account: "acct", generation: 1, platform: "macos" }));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPIAccountId: () => owner.account,
  readAPISessionGeneration: () => owner.generation,
}));
vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => owner.platform,
}));
