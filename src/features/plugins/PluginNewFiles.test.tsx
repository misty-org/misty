import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { commandRegistry } from "@/features/commands";
import { PluginNewFiles, collectActivePluginNewFiles } from "./PluginNewFiles";
import { change, restore } from "./library";
import { loadPluginFolder } from "./folder";
import { inspect } from "./manifest";

const save = vi.hoisted(() => vi.fn());
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: save }));
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
const manifest = JSON.stringify({
  manifestVersion: 2,
  execution: "data",
  id: "notes",
  name: "Notes",
  version: "1.0.1",
  engines: { orca: ">=1.4.300" },
  capabilities: [],
  contributes: {
    newFiles: [
      {
        id: "new-notes",
        title: "New meeting notes",
        extension: ".notes.md",
        template: "templates/notes.md",
      },
    ],
  },
});
function packageFile(path: string, content: string | Uint8Array) {
  const bytes = typeof content === "string" ? new TextEncoder().encode(content) : content;
  return {
    webkitRelativePath: "Notes/" + path,
    size: bytes.length,
    arrayBuffer: vi.fn(async () => bytes.buffer),
    text: vi.fn(async () => content),
  } as unknown as File;
}
async function release(content: string | Uint8Array) {
  const unrelated = packageFile("private.txt", "private");
  const result = await loadPluginFolder([
    packageFile("orca-plugin.json", manifest),
    packageFile("templates/notes.md", content),
    unrelated,
  ]);
  expect(unrelated.arrayBuffer).not.toHaveBeenCalled();
  expect(unrelated.text).not.toHaveBeenCalled();
  return result;
}
const key = "new-plugin-file:file.notes/new-notes";
it("pins assets on update and restores the reviewed template on rollback", async () => {
  const old = await release("first");
  const next = await release("second");
  expect(old.unsupported).toEqual([]);
  expect(next.identity).not.toBe(old.identity);
  const initial = restore({ revision: 1, state: change([], { install: old }) });
  const updated = restore({ revision: 2, state: change(initial.installed, { install: next }) });
  const rollback = restore({
    revision: 3,
    state: change(updated.installed, { rollback: next.key }),
  });
  expect(collectActivePluginNewFiles(updated.installed)[0].initialText).toBe("second");
  expect(collectActivePluginNewFiles(rollback.installed)[0].initialText).toBe("first");
  expect(collectActivePluginNewFiles([{ enabled: false, release: old }])).toEqual([]);
});
it("doesn't activate missing, invalid UTF-8, binary or oversized templates", async () => {
  expect(inspect(manifest).unsupported.join()).toMatch(/template/);
  await expect(release(new Uint8Array([0xff]))).rejects.toThrow(/UTF-8/);
  await expect(release("x".repeat(256 * 1024 + 1))).rejects.toThrow(/256 KB/);
  expect((await release("a\0b")).unsupported.join()).toMatch(/UTF-8/);
});
it("keeps a draft across save cancellation and passes no path to the native writer", async () => {
  const item = { enabled: true, release: await release("# Meeting") };
  render(<PluginNewFiles installed={[item]} />);
  const command = commandRegistry.get(key)!;
  expect(command.title()).toContain("New meeting notes");
  act(() => command.run());
  const editor = screen.getByLabelText("File contents") as HTMLTextAreaElement;
  expect(editor.value).toBe("# Meeting");
  expect(save).not.toHaveBeenCalled();
  fireEvent.change(editor, { target: { value: "Notes ☁" } });
  save.mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  fireEvent.keyDown(editor, { key: "s", metaKey: true });
  await waitFor(() => expect(editor.disabled).toBe(false));
  expect(editor.value).toBe("Notes ☁");
  expect(save).toHaveBeenCalledExactlyOnceWith("files_save_new_text", {
    extension: ".notes.md",
    content: "Notes ☁",
  });
  fireEvent.click(screen.getByRole("button", { name: "Save as…" }));
  await waitFor(() => expect(screen.queryByLabelText("File contents")).toBeNull());
});
it("removes the old command on a scope change even if an open menu retained it", async () => {
  const view = render(
    <PluginNewFiles key="a" installed={[{ enabled: true, release: await release("private") }]} />,
  );
  const command = commandRegistry.get(key)!;
  view.rerender(<PluginNewFiles key="b" installed={[]} />);
  expect(commandRegistry.get(key)).toBeUndefined();
  act(() => command.run());
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(save).not.toHaveBeenCalled();
});
