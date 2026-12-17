import { Cpu } from "lucide-react";
import { useRef } from "react";
import { MenuItem } from "@misty/ui";
import { dispatchShortcutEvent, registerShortcutHandler } from "@/features/shortcuts";
import { useComposerControlsShortcuts } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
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
import {
  composerPicker,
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

describe("BrowserChip", () => {
  it("removes Misty's browser from the message", () => {
    const onRemove = vi.fn();
    render(<BrowserChip onRemove={onRemove} />);
    fireEvent.click(screen.getByRole("button", { name: "Remove Misty's browser" }));
    expect(onRemove).toHaveBeenCalled();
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

const refresh = vi.fn();
function Composer({
  enabled = true,
  locked = false,
  multi = false,
  id = "active",
  workspace,
}: {
  workspace?: (action: string) => void;
  enabled?: boolean;
  locked?: boolean;
  multi?: boolean;
  id?: string;
}) {
  const field = useRef<HTMLTextAreaElement>(null);
  useComposerControlsShortcuts(field, "acct", enabled, undefined, workspace);
  const args = {
    engine: "claude",
    accountId: "acct",
    conversationId: id,
    models,
    choices: { model: "big", effort: "low" },
    disabled: locked,
    selectedModels: multi ? ["big", "small"] : undefined,
  };
  const model = modelEffortItem(args);
  const device = composerPicker({
    id: "device",
    name: "Device",
    icon: Cpu,
    value: "Here",
    priority: 4,
    onOpen: refresh,
    rows: <MenuItem label="This computer" />,
  });
  const modes = [
    { id: "plan", label: "Plan", kind: "plans" as const },
    { id: "ask", label: "Ask", kind: "asks" as const },
  ];
  const mode = engineModeItem({ modes, current: modes[0], conversationId: id });
  return (
    <div data-slot="message-composer">
      <textarea ref={field} aria-label={id} defaultValue="prompt" />
      <div data-measure="inert" aria-hidden>
        {modelEffortItem({ ...args, conversationId: "inert" })?.render?.("full")}
      </div>
      {model?.render?.("full")}
      {mode?.render?.("full")}
      {device.render?.("full")}
    </div>
  );
}
const key = (field: HTMLElement, code: string, extra: KeyboardEventInit = {}) =>
  fireEvent.keyDown(field, { code, key: code, metaKey: true, shiftKey: true, ...extra });
const active = () => {
  const field = screen.getByLabelText("active") as HTMLTextAreaElement;
  field.focus();
  return field;
};
const ctrl = { metaKey: false, ctrlKey: true };
const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
describe("T3 composer menu shortcuts", () => {
  beforeEach(() => {
    Object.assign(owner, { account: "acct", generation: 1, platform: "macos" });
    refresh.mockReset();
    Element.prototype.scrollIntoView = () => {};
    window.addEventListener("keydown", dispatch, true);
  });
  afterEach(() => {
    window.removeEventListener("keydown", dispatch, true);
    delete document.documentElement.dataset.shortcutCapture;
  });
  it.each(["macos", "windows"] as const)(
    "routes only the focused private draft to workspace choices on %s",
    (platform) => {
      owner.platform = platform;
      const workspace = vi.fn();
      const alt = platform === "macos" ? {} : ctrl;
      const view = render(<Composer workspace={workspace} />);
      const field = active();
      for (const extra of [{ isComposing: true }, { repeat: true }, { keyCode: 229 }])
        expect(key(field, "KeyX", { ...alt, ...extra })).toBe(true);
      field.className = "xterm";
      expect(key(field, "KeyX", alt)).toBe(true);
      field.className = "";
      expect(workspace).not.toHaveBeenCalled();
      expect(key(field, "KeyX", alt)).toBe(false);
      expect(key(field, "KeyG", { ...alt, altKey: true })).toBe(false);
      expect(key(field, "KeyX", { ...alt, altKey: true })).toBe(false);
      expect(workspace.mock.calls).toEqual([["workspace"], ["branch"], ["previousWorktree"]]);
      view.rerender(<Composer />);
      expect(key(field, "KeyX", alt)).toBe(true);
      expect(field.value).toBe("prompt");
    },
  );
  it("opens and closes the focused picker with a second press while keeping call and Activity bindings", async () => {
    const call = vi.fn();
    const dispose = ["call.toggle_mic", "call.raise_hand", "chat.activity"].map((id) =>
      registerShortcutHandler(id, call),
    );
    try {
      render(
        <>
          <Composer id="other" />
          <Composer />
        </>,
      );
      const field = active();
      for (const code of ["KeyM", "KeyH", "KeyA"]) key(field, code);
      expect(call).toHaveBeenCalledTimes(3);
      expect(key(field, "KeyM", { altKey: true })).toBe(false);
      const search = await screen.findByPlaceholderText("Search models");
      await waitFor(() => expect(document.activeElement).toBe(search));
      key(search, "KeyM", { altKey: true });
      await waitFor(() => expect(screen.queryByPlaceholderText("Search models")).toBeNull());
      expect(m.choose).not.toHaveBeenCalled();
      expect(field.value).toBe("prompt");
    } finally {
      for (const release of dispose) release();
    }
  });
  it("opens the real mode, device and effort menus without changing any choice", async () => {
    render(<Composer />);
    for (const [code, name] of [
      ["KeyI", "Ask"],
      ["KeyH", "This computer"],
      ["KeyR", "Careful"],
    ] as const) {
      expect(key(active(), code, { altKey: code !== "KeyR" })).toBe(false);
      const menu = await screen.findByRole("menu");
      expect(menu.textContent).toContain(name);
      fireEvent.keyDown(menu, { code: "Escape", key: "Escape" });
      await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    }
    expect(refresh).toHaveBeenCalledOnce();
    expect(m.choose).not.toHaveBeenCalled();
    expect(m.chooseMode).not.toHaveBeenCalled();
  });
  it("steps available efforts in circular order without touching prompt text, selection, hidden measurements or other composers", () => {
    render(
      <>
        <Composer id="other" />
        <Composer />
      </>,
    );
    const field = active();
    field.setSelectionRange(1, 3);
    for (const code of ["Period", "Comma"]) {
      key(field, code, ctrl);
      key(field, code, { ...ctrl, repeat: true });
    }
    expect(m.choose.mock.calls).toEqual([
      ["acct", "active", { effort: "high" }],
      ["acct", "active", { effort: "high" }],
    ]);
    expect(m.remember).toHaveBeenCalledWith("claude", "big", "high");
    expect([field.value, field.selectionStart, field.selectionEnd]).toEqual(["prompt", 1, 3]);
    owner.platform = "windows";
    key(field, "Period", ctrl);
    expect(m.choose).toHaveBeenCalledTimes(2);
    key(field, "Period", { ...ctrl, altKey: true });
    expect(m.choose).toHaveBeenCalledTimes(3);
  });
  it("ignores blocked fields, stale sessions, composition, dictation, prompt-controlled effort and comparison selections", () => {
    const { rerender } = render(<Composer />);
    const field = active();
    for (const extra of [{ repeat: true }, { isComposing: true }, { keyCode: 229 }])
      key(field, "Period", { ...ctrl, ...extra });
    for (const attribute of ["data-tab-kept", "data-misty-dictating", "inert", "hidden"]) {
      field.setAttribute(attribute, "");
      key(field, "Period", ctrl);
      field.removeAttribute(attribute);
    }
    document.documentElement.dataset.shortcutCapture = "true";
    key(field, "Period", ctrl);
    delete document.documentElement.dataset.shortcutCapture;
    field.value = "use ultrathink here";
    key(field, "Period", ctrl);
    field.value = "prompt";
    owner.account = "other";
    key(field, "Period", ctrl);
    owner.account = "acct";
    owner.generation++;
    key(field, "Period", ctrl);
    for (const props of [{ locked: true }, { multi: true }, { enabled: false }]) {
      rerender(<Composer {...props} />);
      key(active(), "Period", ctrl);
    }
    expect(m.choose).not.toHaveBeenCalled();
    expect(m.remember).not.toHaveBeenCalled();
  });
});
