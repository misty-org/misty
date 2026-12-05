import { cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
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
import type { ReactNode } from "react";
import type { EngineModel } from "@/features/agents/engines/engines_api";
import {
  BrowserChip,
  captureRegionFile,
  engineModeItem,
  modelEffortItem,
  useEngineModels,
  vimItem,
} from "./ComposerControls";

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

describe("captureRegionFile", () => {
  it("turns a captured region into a picture file, or nothing when cancelled", async () => {
    m.invoke.mockResolvedValueOnce(null);
    expect(await captureRegionFile()).toBeNull();
    m.invoke.mockResolvedValueOnce({ dataUrl: "data:image/png;base64,x", width: 4, height: 2 });
    m.capture.mockResolvedValue({ dataUrl: `data:image/png;base64,${btoa("abc")}` });
    const file = await captureRegionFile();
    expect(m.invoke).toHaveBeenCalledWith("misty_capture_region");
    expect(file!.name).toBe("Screen capture.jpg");
    expect(file!.type).toBe("image/png");
    expect(file!.size).toBe(3);
  });
});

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
      teaching: true,
    })!;
    render(<>{item.render!("full")}</>);
    openTrigger(/Mode/);
    fireEvent.click(await screen.findByRole("menuitemradio", { name: "Auto" }));
    expect(m.chooseMode).toHaveBeenCalledWith("c1", modes[1], true);
  });

  it("shows as an icon when the bar is short of room", () => {
    const item = engineModeItem({ modes, current: modes[1] })!;
    render(<>{item.render!("icon")}</>);
    expect(screen.getByRole("button", { name: "Mode: Auto" })).toBeTruthy();
  });
});

describe("vimItem", () => {
  it("shows the Vim mode and turns Vim keys off", async () => {
    expect(vimItem({ on: false, mode: "normal" })).toBeNull();
    render(<>{vimItem({ on: true, mode: "insert" })!.render!("full")}</>);
    expect(screen.getByText("Insert")).toBeTruthy();
    openTrigger(/Vim/);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Turn off Vim keys" }));
    expect(m.vimToggle).toHaveBeenCalledWith(false);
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

describe("BrowserChip", () => {
  it("removes Misty's browser from the message", () => {
    const onRemove = vi.fn();
    render(<BrowserChip onRemove={onRemove} />);
    fireEvent.click(screen.getByRole("button", { name: "Remove Misty's browser" }));
    expect(onRemove).toHaveBeenCalled();
  });
});
