import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FilesKeyCommands } from "./files_keys";

const platform = vi.hoisted(() => ({ mac: false }));
vi.mock("./key_labels", () => ({
  get isMac() {
    return platform.mac;
  },
  keys: {},
}));
vi.mock("@/shared/platform/desktop_os", async (original) => ({
  ...(await original<object>()),
  desktopOs: () => (platform.mac ? "macos" : "windows"),
}));
import { useSettingsStore } from "@/features/settings";
import { filesCommands } from "@/shared/shortcuts/files_commands";

type Press = Partial<{
  key: string;
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  timeStamp: number;
  target: HTMLElement;
  defaultPrevented: boolean;
  repeat: boolean;
}>;

function commandsFor(selected: string[] = [], ids = ["a", "b", "c", "d"], perRow = 1) {
  const names = [
    "move",
    "selectAll",
    "typeSelect",
    "open",
    "up",
    "back",
    "forward",
    "quickLook",
    "info",
    "rename",
    "duplicate",
    "copy",
    "cut",
    "paste",
    "copyPath",
    "reveal",
    "trash",
    "deleteNow",
    "newFolder",
    "undo",
    "redo",
    "search",
    "toggleHidden",
    "view",
    "goTo",
    "goToFolder",
    "tagKey",
    "clear",
    "twoPanes",
    "nextPane",
    "copyToOther",
    "moveToOther",
  ] as const;
  const commands = Object.fromEntries(names.map((name) => [name, vi.fn()])) as unknown as Record<
    (typeof names)[number],
    ReturnType<typeof vi.fn>
  >;
  return {
    ...commands,
    selected,
    order: () => ({ ids, perRow }),
  } as unknown as FilesKeyCommands & typeof commands;
}

let clock = 0;

async function press(commands: FilesKeyCommands, event: Press, columns = false) {
  const { handleFilesKey } = await import("./files_keys");
  const preventDefault = vi.fn();
  clock += 5000;
  handleFilesKey(
    {
      key: "",
      metaKey: false,
      ctrlKey: false,
      altKey: false,
      shiftKey: false,
      defaultPrevented: false,
      target: document.body,
      currentTarget: document.body,
      timeStamp: clock,
      preventDefault,
      ...event,
    } as never,
    commands,
    columns,
  );
  return preventDefault;
}

beforeEach(() => {
  platform.mac = false;
});

it("does a command once while its key is held, and keeps moving on an arrow", async () => {
  const commands = commandsFor(["a"]);
  await press(commands, { key: "Backspace", ctrlKey: true });
  const prevented = await press(commands, { key: "Backspace", ctrlKey: true, repeat: true });
  expect(commands.trash).toHaveBeenCalledTimes(1);
  expect(prevented).toHaveBeenCalled();
  await press(commands, { key: "ArrowDown" });
  await press(commands, { key: "ArrowDown", repeat: true });
  expect(commands.move).toHaveBeenCalledTimes(2);
  await press(commands, { key: "b", repeat: true });
  expect(commands.typeSelect).not.toHaveBeenCalled();
});

describe("files keys off a Mac", () => {
  it("runs the Ctrl chords", async () => {
    const commands = commandsFor(["a"]);
    for (const [key, name] of [
      ["a", "selectAll"],
      ["i", "info"],
      ["d", "duplicate"],
      ["c", "copy"],
      ["x", "cut"],
      ["v", "paste"],
      ["r", "reveal"],
      ["z", "undo"],
      ["f", "search"],
      ["y", "redo"],
      ["o", "open"],
      ["ArrowDown", "open"],
      ["ArrowUp", "up"],
      ["[", "back"],
      ["]", "forward"],
      ["Backspace", "trash"],
    ] as const) {
      const prevented = await press(commands, { key, ctrlKey: true });
      expect(commands[name], key).toHaveBeenCalled();
      expect(prevented).toHaveBeenCalled();
    }
  });

  it("runs the Ctrl+Shift and Ctrl+Alt chords", async () => {
    const commands = commandsFor(["a"]);
    await press(commands, { key: "N", ctrlKey: true, shiftKey: true });
    await press(commands, { key: "g", ctrlKey: true, shiftKey: true });
    await press(commands, { key: "Z", ctrlKey: true, shiftKey: true });
    await press(commands, { key: ">", code: "Period", ctrlKey: true, shiftKey: true });
    await press(commands, { key: "D", ctrlKey: true, shiftKey: true });
    await press(commands, { key: "q", ctrlKey: true, shiftKey: true });
    expect(commands.newFolder).toHaveBeenCalled();
    expect(commands.goToFolder).toHaveBeenCalled();
    expect(commands.redo).toHaveBeenCalled();
    expect(commands.toggleHidden).toHaveBeenCalled();
    expect(commands.goTo).toHaveBeenCalledWith("desktop");
    await press(commands, { key: "c", ctrlKey: true, altKey: true });
    await press(commands, { key: "Backspace", ctrlKey: true, altKey: true });
    await press(commands, { key: "l", ctrlKey: true, altKey: true });
    await press(commands, { key: "3", ctrlKey: true, altKey: true });
    await press(commands, { key: "1", ctrlKey: true, altKey: true });
    await press(commands, { key: "2", ctrlKey: true, altKey: true });
    await press(commands, { key: "k", ctrlKey: true, altKey: true });
    expect(commands.copyPath).toHaveBeenCalled();
    expect(commands.deleteNow).toHaveBeenCalled();
    expect(commands.goTo).toHaveBeenCalledWith("downloads");
    expect(commands.view.mock.calls.map(([view]) => view)).toEqual(["columns", "grid", "list"]);
  });

  it("works with a second pane", async () => {
    const commands = commandsFor(["a"]);
    await press(commands, { key: "\\", ctrlKey: true });
    await press(commands, { key: "C", ctrlKey: true, shiftKey: true });
    await press(commands, { key: "X", ctrlKey: true, shiftKey: true });
    expect(await press(commands, { key: "Tab" }, true)).toHaveBeenCalled();
    expect(await press(commands, { key: "Tab", shiftKey: true })).not.toHaveBeenCalled();
    for (const name of ["twoPanes", "copyToOther", "moveToOther", "nextPane"] as const)
      expect(commands[name], name).toHaveBeenCalledOnce();
    expect(commands.copy).not.toHaveBeenCalled();
    expect(commands.cut).not.toHaveBeenCalled();
    const alone = { ...commandsFor(["a"]), nextPane: undefined };
    expect(await press(alone, { key: "Tab" })).not.toHaveBeenCalled();
    const column = document.createElement("div");
    column.setAttribute("role", "listbox");
    expect(await press(commands, { key: "Tab", target: column }, true)).toHaveBeenCalled();
    const button = document.createElement("button");
    expect(await press(commands, { key: "Tab", target: button })).not.toHaveBeenCalled();
  });

  it("tags with Ctrl and a number", async () => {
    const commands = commandsFor(["a"]);
    await press(commands, { key: "3", ctrlKey: true });
    expect(commands.tagKey).toHaveBeenCalledWith(2);
  });

  it("uses Alt for going around and Delete for the Trash", async () => {
    const commands = commandsFor(["a"]);
    await press(commands, { key: "ArrowLeft", altKey: true });
    await press(commands, { key: "ArrowRight", altKey: true });
    await press(commands, { key: "ArrowUp", altKey: true });
    await press(commands, { key: "Enter", altKey: true });
    await press(commands, { key: "x", altKey: true });
    await press(commands, { key: "Delete" });
    await press(commands, { key: "Delete", shiftKey: true });
    await press(commands, { key: "F2" });
    await press(commands, { key: "Escape" });
    expect(commands.back).toHaveBeenCalled();
    expect(commands.forward).toHaveBeenCalled();
    expect(commands.up).toHaveBeenCalled();
    expect(commands.info).toHaveBeenCalled();
    expect(commands.trash).toHaveBeenCalled();
    expect(commands.deleteNow).toHaveBeenCalled();
    expect(commands.rename).toHaveBeenCalled();
    expect(commands.clear).toHaveBeenCalled();
  });

  it("opens with Enter and looks with Space only for one item", async () => {
    const none = commandsFor([]);
    expect(await press(none, { key: "Enter" })).not.toHaveBeenCalled();
    const one = commandsFor(["a"]);
    await press(one, { key: " " });
    await press(one, { key: "Enter" });
    expect(one.quickLook).toHaveBeenCalled();
    expect(one.open).toHaveBeenCalled();
    const two = commandsFor(["a", "b"]);
    expect(await press(two, { key: " " })).not.toHaveBeenCalled();
  });

  it("moves through rows and a grid's columns", async () => {
    const list = commandsFor([], ["a", "b", "c"], 1);
    await press(list, { key: "ArrowDown" });
    await press(list, { key: "ArrowUp", shiftKey: true });
    await press(list, { key: "ArrowRight" });
    await press(list, { key: "Home" });
    await press(list, { key: "End" });
    expect(list.move.mock.calls).toEqual([
      [1, false],
      [-1, true],
      [-3, false],
      [3, false],
    ]);
    const grid = commandsFor([], ["a", "b", "c", "d"], 2);
    await press(grid, { key: "ArrowDown" });
    await press(grid, { key: "ArrowLeft" });
    await press(grid, { key: "ArrowRight" });
    expect(grid.move.mock.calls).toEqual([
      [2, false],
      [-1, false],
      [1, false],
    ]);
    const empty = commandsFor([], []);
    await press(empty, { key: "ArrowDown" });
    expect(empty.move).not.toHaveBeenCalled();
    const columns = commandsFor([], ["a"]);
    await press(columns, { key: "ArrowDown" }, true);
    expect(columns.move).not.toHaveBeenCalled();
  });

  it("selects by typing a name's start", async () => {
    const { handleFilesKey } = await import("./files_keys");
    const commands = commandsFor();
    const at = (key: string, timeStamp: number) =>
      handleFilesKey(
        {
          key,
          metaKey: false,
          ctrlKey: false,
          altKey: false,
          shiftKey: false,
          defaultPrevented: false,
          target: document.body,
          timeStamp,
          preventDefault: vi.fn(),
        } as never,
        commands,
        false,
      );
    at("R", 900_000);
    at("e", 900_100);
    at(" ", 900_200);
    at("x", 902_000);
    expect(commands.typeSelect.mock.calls.map(([text]) => text)).toEqual(["r", "re", "re ", "x"]);
  });

  it("leaves keys alone in fields, menus and handled events", async () => {
    const commands = commandsFor(["a"]);
    const field = document.createElement("input");
    document.body.append(field);
    await press(commands, { key: "a", ctrlKey: true, target: field });
    await press(commands, { key: "a", ctrlKey: true, defaultPrevented: true });
    expect(commands.selectAll).not.toHaveBeenCalled();
    field.remove();
  });

  it("doesn't claim a key whose command isn't offered", async () => {
    const commands = commandsFor(["a"]);
    (commands as { trash?: unknown }).trash = undefined;
    expect(await press(commands, { key: "Backspace", ctrlKey: true })).not.toHaveBeenCalled();
  });
});

describe("shortcuts changed in Settings", () => {
  it("runs a command by its new keys and no longer by the old ones", async () => {
    useSettingsStore.setState({
      shortcuts: {
        detectedPlatform: "windows",
        overrides: [],
        effectiveBindings: [
          { commandId: "files.duplicate", primary: "Ctrl+K", alternate: null },
          { commandId: "files.trash", primary: null, alternate: null },
        ],
      } as never,
    });
    try {
      const commands = commandsFor(["a"]);
      await press(commands, { key: "k", ctrlKey: true });
      await press(commands, { key: "d", ctrlKey: true });
      await press(commands, { key: "Delete" });
      expect(commands.duplicate).toHaveBeenCalledOnce();
      expect(commands.trash).not.toHaveBeenCalled();
    } finally {
      useSettingsStore.setState({ shortcuts: null });
    }
  });

  it("has something to run for every command in Settings", async () => {
    const { filesRun } = await import("./files_keys");
    for (const { id } of filesCommands) expect(filesRun(id, commandsFor(["a"])), id).toBeTruthy();
    expect(filesRun("files.copy_path", commandsFor([]))).toBeUndefined();
  });
});

describe("files keys on a Mac", () => {
  it("uses the command key and renames on Return", async () => {
    platform.mac = true;
    const commands = commandsFor(["a"]);
    await press(commands, { key: "c", metaKey: true });
    await press(commands, { key: "Enter" });
    await press(commands, { key: "y", metaKey: true });
    await press(commands, { key: "ArrowLeft", altKey: true });
    expect(commands.copy).toHaveBeenCalled();
    expect(commands.rename).toHaveBeenCalled();
    expect(commands.quickLook).toHaveBeenCalled();
    expect(commands.back).not.toHaveBeenCalled();
  });
});
