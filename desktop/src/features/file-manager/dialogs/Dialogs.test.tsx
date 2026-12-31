import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty-ui/desktop";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/file-access";
import { answer, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));

import { ArrangeDialog } from "./ArrangeDialog";
import { AttributesDialog } from "./AttributesDialog";
import { BatchRenameDialog } from "./BatchRenameDialog";
import { CompareDialog } from "./CompareDialog";
import { ConflictDialog } from "./ConflictDialog";
import { DuplicatesDialog } from "./DuplicatesDialog";
import { SizesDialog } from "./SizesDialog";
import { FilesDialogsHost, type FilesDialogs } from "./UseFilesDialogs";

const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 2048,
  modifiedMs: Date.UTC(2026, 0, 5, 10, 30),
  createdMs: 0,
  hidden: false,
  ...more,
});
const show = (node: ReactNode) => render(<TooltipProvider>{node}</TooltipProvider>);
const button = (name: string | RegExp) => screen.getByRole("button", { name });

beforeEach(() => resetNative());
afterEach(cleanup);

describe("ConflictDialog", () => {
  const conflicts = [
    { source: "/a/x.txt", existing: entry("/b/x.txt") },
    { source: "/a/y.txt", existing: entry("/b/y.txt") },
    { source: "/a/z.txt", existing: entry("/b/z.txt") },
  ];

  it("asks about each clash in turn", () => {
    const onDone = vi.fn();
    show(<ConflictDialog conflicts={conflicts} op="copy" dir="/b" onDone={onDone} />);
    expect(screen.getByText("“x.txt” is already in b")).toBeTruthy();
    fireEvent.click(button("Replace"));
    expect(screen.getByText("“y.txt” is already in b")).toBeTruthy();
    fireEvent.click(button("Skip"));
    fireEvent.click(button("Keep both"));
    expect(onDone).toHaveBeenCalledWith({
      "/a/x.txt": "replace",
      "/a/y.txt": "skip",
      "/a/z.txt": "keep-both",
    });
  });

  it("says where a replaced item goes", () => {
    const [one] = conflicts;
    show(<ConflictDialog conflicts={[one]} op="copy" dir="/b" onDone={vi.fn()} />);
    expect(screen.getByRole("dialog").textContent).toContain("Replacing it moves it to the Trash.");
    cleanup();
    const taken = { ...one, replaced: "Replacing it moves it to the Dropbox trash." };
    show(<ConflictDialog conflicts={[taken]} op="copy" dir="/b" onDone={vi.fn()} />);
    const { textContent } = screen.getByRole("dialog");
    expect(textContent).toContain("Replacing it moves it to the Dropbox trash.");
    expect(textContent).not.toContain("to the Trash.");
  });

  it("says that a whole folder makes way", () => {
    const folder = { source: "/a/trip", existing: entry("/b/trip", { kind: "folder", size: 0 }) };
    show(<ConflictDialog conflicts={[folder]} op="copy" dir="/b" onDone={vi.fn()} />);
    const { textContent } = screen.getByRole("dialog");
    expect(textContent).toContain("There is a folder with that name in b");
    expect(textContent).toContain("Everything in it goes too");
    expect(textContent).not.toContain("0 B");
  });

  it("answers the rest at once, or stops", () => {
    const onDone = vi.fn();
    show(<ConflictDialog conflicts={conflicts} op="move" dir="/b" onDone={onDone} />);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(button("Skip"));
    expect(onDone).toHaveBeenCalledWith({
      "/a/x.txt": "skip",
      "/a/y.txt": "skip",
      "/a/z.txt": "skip",
    });
    cleanup();
    const stopped = vi.fn();
    show(<ConflictDialog conflicts={conflicts} op="move" dir="/b" onDone={stopped} />);
    fireEvent.click(button("Stop moving"));
    expect(stopped).toHaveBeenCalledWith(null);
    cleanup();
    const { container } = show(
      <ConflictDialog conflicts={[]} op="copy" dir="/b" onDone={vi.fn()} />,
    );
    expect(container.textContent).toBe("");
  });
});

describe("BatchRenameDialog", () => {
  it("previews new names and renames", async () => {
    answer("op:files.rename_preview", (input: Record<string, unknown>) =>
      (input.paths as string[]).map((from, index) => ({
        from,
        to: from.replace("IMG", "Trip"),
        clash: index === 1,
      })),
    );
    answer("op:files.rename_many", { created: ["/a/Trip_1.jpg"], failed: [], cancelled: false });
    const onDone = vi.fn();
    show(
      <BatchRenameDialog
        paths={["/a/IMG_1.jpg", "/a/IMG_2.jpg"]}
        onDone={onDone}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByText("Rename 2 items")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Find"), { target: { value: "IMG" } });
    fireEvent.change(screen.getByLabelText("Replace with"), { target: { value: "Trip" } });
    expect(await screen.findByText("Name taken: stays as it is")).toBeTruthy();
    await waitFor(() => expect(button("Rename").hasAttribute("disabled")).toBe(false));
    fireEvent.click(button("Rename"));
    await waitFor(() => expect(onDone).toHaveBeenCalledWith(["/a/Trip_1.jpg"], []));
    expect(sent("op:files.rename_many").at(-1)).toEqual({
      paths: ["/a/IMG_1.jpg", "/a/IMG_2.jpg"],
      rule: { kind: "replace", find: "IMG", replace: "Trip" },
    });
  });

  it("keeps what was renamed when a name was taken, passing on only real failures", async () => {
    answer("op:files.rename_preview", (input: Record<string, unknown>) =>
      (input.paths as string[]).map((from, index) => ({
        from,
        to: `${from}-new`,
        clash: index === 1,
      })),
    );
    answer("op:files.rename_many", {
      created: ["/a/1-new"],
      failed: [
        { path: "/a/2", error: "2-new already exists" },
        { path: "/a/3", error: "locked" },
      ],
      cancelled: false,
    });
    const onDone = vi.fn();
    show(<BatchRenameDialog paths={["/a/1", "/a/2", "/a/3"]} onDone={onDone} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Add text" }));
    fireEvent.change(screen.getByLabelText("Text"), { target: { value: "-new" } });
    expect(await screen.findByText("Name taken: stays as it is")).toBeTruthy();
    await waitFor(() => expect(button("Rename").hasAttribute("disabled")).toBe(false));
    fireEvent.click(button("Rename"));
    await waitFor(() =>
      expect(onDone).toHaveBeenCalledWith(["/a/1-new"], [{ path: "/a/3", error: "locked" }]),
    );
  });

  it("adds text or numbers names, and says what failed", async () => {
    answer("op:files.rename_preview", [{ from: "/a/x", to: "/a/x-new", clash: false }]);
    answer("op:files.rename_many", {
      created: [],
      failed: [{ path: "/a/x", error: "locked" }],
      cancelled: false,
    });
    show(<BatchRenameDialog paths={["/a/x"]} onDone={vi.fn()} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Add text" }));
    fireEvent.change(screen.getByLabelText("Text"), { target: { value: "-new" } });
    await waitFor(() =>
      expect(sent("op:files.rename_preview").at(-1)).toMatchObject({
        rule: { kind: "add", text: "-new", at: "after" },
      }),
    );
    fireEvent.click(screen.getByRole("radio", { name: "Format" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Photo" } });
    fireEvent.change(screen.getByLabelText("Start numbers at"), { target: { value: "x" } });
    await waitFor(() =>
      expect(sent("op:files.rename_preview").at(-1)).toMatchObject({
        rule: { kind: "format", base: "Photo", start: 0, at: "after" },
      }),
    );
    await waitFor(() => expect(button("Rename").hasAttribute("disabled")).toBe(false));
    fireEvent.click(button("Rename"));
    expect(await screen.findByText("locked")).toBeTruthy();
  });

  it("says when the new names can't be worked out", async () => {
    refuse("op:files.rename_preview", "");
    const onClose = vi.fn();
    show(<BatchRenameDialog paths={["/a/x"]} onDone={vi.fn()} onClose={onClose} />);
    expect(await screen.findByText("The new names couldn't be worked out.")).toBeTruthy();
    fireEvent.click(button("Cancel"));
    expect(onClose).toHaveBeenCalled();
  });
});

describe("AttributesDialog", () => {
  const info = (more: Partial<FileEntry> = {}) => ({
    entry: entry("/a/x.txt", more),
    kindLabel: "Text",
    parent: "/a",
    permissions: "rw-r--r--",
    ownedByYou: true,
  });

  it("changes who may read and change a file and hides it", async () => {
    answer("op:files.info", info());
    answer("op:files.set_attributes", entry("/a/x.txt"));
    const onClose = vi.fn();
    const onSaved = vi.fn();
    show(<AttributesDialog path="/a/x.txt" onSaved={onSaved} onClose={onClose} />);
    fireEvent.click(await screen.findByRole("switch", { name: "Hidden" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Everyone can change" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Group can read" }));
    fireEvent.click(button("Save"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(onSaved).toHaveBeenCalledTimes(1);
    expect(sent("op:files.set_attributes")).toEqual([
      { path: "/a/x.txt", mode: 0o606, modifiedMs: undefined, hidden: true },
    ]);
  });

  it("says when attributes can't be read or changed", async () => {
    refuse("op:files.info", "gone");
    const onSaved = vi.fn();
    show(<AttributesDialog path="/a/x.txt" onSaved={onSaved} onClose={vi.fn()} />);
    expect(await screen.findByText("gone")).toBeTruthy();
    cleanup();
    answer("op:files.info", { ...info(), permissions: "odd" });
    refuse("op:files.set_attributes", "read only");
    show(<AttributesDialog path="/a/x.txt" onSaved={onSaved} onClose={vi.fn()} />);
    await screen.findByRole("switch", { name: "Hidden" });
    expect(screen.queryByRole("checkbox", { name: "Owner can read" })).toBeNull();
    fireEvent.click(button("Save"));
    expect(await screen.findByText("read only")).toBeTruthy();
    expect(onSaved).not.toHaveBeenCalled();
  });
});

describe("ArrangeDialog", () => {
  const plan = {
    moves: [
      { from: "/a/1.jpg", to: "/a/2026", name: "1.jpg", replace: false },
      { from: "/a/2.jpg", to: "/a/2026", name: "2.jpg", replace: true },
    ],
    skipped: ["/a/x"],
    trashAfter: ["/a"],
  };

  it("tells what the list doesn't show", async () => {
    const moves = Array.from({ length: 201 }, (_, at) => ({
      ...plan.moves[0]!,
      from: `/a/${at}.jpg`,
      replace: at === 0,
    }));
    answer("op:files.organize_plan", { ...plan, moves });
    show(
      <ArrangeDialog ask={{ kind: "organize", dir: "/a" }} onApply={vi.fn()} onClose={vi.fn()} />,
    );
    const line = await screen.findByText(/The first 200 are listed\./);
    expect(line.textContent).toContain("Replaced items go to the Trash.");
    expect(line.textContent).toContain("1 item stays in place");
    expect(line.textContent).toContain("Folders with nothing left in them go to the Trash.");
  });

  it("organizes a folder by the plan it shows", async () => {
    answer("op:files.organize_plan", plan);
    const onApply = vi.fn(async () => true);
    const onClose = vi.fn();
    show(
      <ArrangeDialog ask={{ kind: "organize", dir: "/a" }} onApply={onApply} onClose={onClose} />,
    );
    expect(await screen.findByText("2 files to move")).toBeTruthy();
    expect(screen.getByText("Replaces the one in 2026")).toBeTruthy();
    fireEvent.click(button("Organize"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(onApply).toHaveBeenCalledWith(plan, "Organize “a”", "/a");
    expect(sent("op:files.organize_plan")).toEqual([{ dir: "/a", by: "taken", period: "month" }]);
  });

  it("keeps the plan when the person would rather not move what it replaces to the Trash", async () => {
    answer("op:files.organize_plan", plan);
    const onApply = vi.fn(async () => false);
    const onClose = vi.fn();
    show(
      <ArrangeDialog ask={{ kind: "organize", dir: "/a" }} onApply={onApply} onClose={onClose} />,
    );
    await screen.findByText("2 files to move");
    fireEvent.click(button("Organize"));
    await waitFor(() => expect(onApply).toHaveBeenCalled());
    await waitFor(() => expect(button("Organize").hasAttribute("disabled")).toBe(false));
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByText("2 files to move")).toBeTruthy();
  });

  it("flattens, merges and says when a plan fails or is empty", async () => {
    answer("op:files.flatten_plan", { moves: [], skipped: [] });
    show(
      <ArrangeDialog ask={{ kind: "flatten", dir: "/a" }} onApply={vi.fn()} onClose={vi.fn()} />,
    );
    expect(await screen.findByText("Nothing to move")).toBeTruthy();
    cleanup();
    answer("op:files.merge_plan", plan);
    const onApply = vi.fn(async () => {
      throw new Error("busy");
    });
    show(
      <ArrangeDialog
        ask={{ kind: "merge", folders: ["/a/m", "/a/n"] }}
        onApply={onApply}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByText("Merge “m” into “n”")).toBeTruthy();
    await screen.findByText("2 files to move");
    fireEvent.click(button("Merge"));
    expect(await screen.findByText("busy")).toBeTruthy();
    expect(screen.getByText("2 files to move")).toBeTruthy();
    expect(screen.queryByText("The plan couldn't be made")).toBeNull();
    expect(sent("op:files.merge_plan")).toEqual([
      { from: "/a/m", into: "/a/n", policy: "keep-newer" },
    ]);
    cleanup();
    refuse("op:files.flatten_plan", "");
    show(
      <ArrangeDialog ask={{ kind: "flatten", dir: "/a" }} onApply={vi.fn()} onClose={vi.fn()} />,
    );
    expect(await screen.findByText("The plan couldn't be made.")).toBeTruthy();
  });
});

describe("CompareDialog", () => {
  it("lists what differs between two folders", async () => {
    answer("op:files.compare", [
      { relative: "same.txt", state: "same", folder: false },
      { relative: "a.txt", state: "changed", folder: false, leftSize: 1000, rightSize: 2000 },
      { relative: "b.txt", state: "only-left", folder: false, leftSize: 5 },
      { relative: "c", state: "only-right", folder: true },
      { relative: "d.txt", state: "only-right", folder: false },
    ]);
    const onClose = vi.fn();
    show(<CompareDialog left="/x/one" right="/x/two" onClose={onClose} />);
    expect(screen.getByText("Compare one and two")).toBeTruthy();
    expect(
      await screen.findByText("Different, 1.0 KB in the first and 2.0 KB in the second"),
    ).toBeTruthy();
    expect(screen.getByText("Only in the first, 5 B")).toBeTruthy();
    expect(screen.getByText("A folder only in the second")).toBeTruthy();
    expect(screen.getByText("Only in the second")).toBeTruthy();
    expect(screen.queryByText("same.txt")).toBeNull();
    const closers = screen.getAllByRole("button", { name: "Close" });
    fireEvent.click(closers[closers.length - 1]);
    expect(onClose).toHaveBeenCalled();
  });

  it("says the folders are the same, or tries again after a failure", async () => {
    refuse("op:files.compare", "");
    show(<CompareDialog left="/x/one" right="/x/two" onClose={vi.fn()} />);
    expect(await screen.findByText("The folders couldn't be compared.")).toBeTruthy();
    answer("op:files.compare", [{ relative: "s", state: "same", folder: false }]);
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("The folders are the same")).toBeTruthy();
  });
});

describe("SizesDialog", () => {
  it("measures a folder and goes into its parts and back", async () => {
    answer("op:files.size_tree", (input: Record<string, unknown>) =>
      input.path === "/a"
        ? [
            { name: "big", path: "/a/big", folder: true, bytes: 3000, items: 2 },
            { name: "x.bin", path: "/a/x.bin", folder: false, bytes: 1000, items: 1 },
          ]
        : [],
    );
    show(<SizesDialog root={{ kind: "disk", path: "/a" }} onClose={vi.fn()} />);
    expect(await screen.findByText("a, 4.0 KB")).toBeTruthy();
    expect(screen.getByText("3.0 KB, 2 items")).toBeTruthy();
    fireEvent.click(screen.getByText("big"));
    expect(await screen.findByText("Empty")).toBeTruthy();
    fireEvent.click(button("Back"));
    expect(await screen.findByText("a, 4.0 KB")).toBeTruthy();
  });

  it("measures a folder in another place and tries again after a failure", async () => {
    refuse("sources_size_tree", "offline");
    const root = { kind: "source", source: "s", name: "Cloud", path: "" } as const;
    show(<SizesDialog root={root} onClose={vi.fn()} />);
    expect(await screen.findByText("offline")).toBeTruthy();
    answer("sources_size_tree", [{ name: "p", path: "p", folder: false, bytes: 1, items: 1 }]);
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("Cloud, 1 B")).toBeTruthy();
  });
});

describe("DuplicatesDialog", () => {
  it("moves the copies the person picks to the Trash", async () => {
    answer("op:files.duplicates", [{ size: 2048, hash: "h1", paths: ["/a/x.jpg", "/a/b/x.jpg"] }]);
    const onTrash = vi.fn(async () => true);
    const onClose = vi.fn();
    show(<DuplicatesDialog dir="/a" onTrash={onTrash} onClose={onClose} />);
    expect(await screen.findByText("2 copies of 2.0 KB each")).toBeTruthy();
    const pick = screen.getAllByRole("checkbox", { name: "Move x.jpg to the Trash" });
    fireEvent.click(pick[1]);
    fireEvent.click(pick[0]);
    fireEvent.click(pick[0]);
    fireEvent.click(button("Move 1 item to Trash"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(onTrash).toHaveBeenCalledWith(["/a/b/x.jpg"]);
  });

  it("stays open when the person would rather not move them to the Trash", async () => {
    answer("op:files.duplicates", [{ size: 2048, hash: "h1", paths: ["/a/x.jpg", "/a/b/x.jpg"] }]);
    const onTrash = vi.fn(async () => false);
    const onClose = vi.fn();
    show(<DuplicatesDialog dir="/a" onTrash={onTrash} onClose={onClose} />);
    fireEvent.click((await screen.findAllByRole("checkbox"))[1]);
    fireEvent.click(button("Move 1 item to Trash"));
    await waitFor(() => expect(onTrash).toHaveBeenCalled());
    await waitFor(() =>
      expect(button("Move 1 item to Trash").hasAttribute("disabled")).toBe(false),
    );
    expect(onClose).not.toHaveBeenCalled();
  });

  it("says when nothing is duplicated or the search fails", async () => {
    refuse("op:files.duplicates", "");
    show(<DuplicatesDialog dir="/a" onTrash={vi.fn()} onClose={vi.fn()} />);
    expect(await screen.findByText("Duplicates couldn't be found.")).toBeTruthy();
    answer("op:files.duplicates", []);
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("No duplicates")).toBeTruthy();
  });
});

describe("FilesDialogsHost", () => {
  const clash = (name: string) => ({ source: `/a/${name}`, existing: entry(`/b/${name}`) });

  it("asks a second question once the first is answered, and mixes up nothing", async () => {
    let dialogs: FilesDialogs | null = null;
    const { unmount } = show(
      <FilesDialogsHost
        onReady={(ready) => (dialogs = ready ?? dialogs)}
        trash={vi.fn()}
        apply={vi.fn()}
      />,
    );
    const asking = dialogs as unknown as FilesDialogs;
    const answers: unknown[] = [];
    const ask = (names: string[], dir: string) =>
      act(() => void asking.conflicts(names.map(clash), "copy", dir).then((a) => answers.push(a)));
    ask(["f1", "f2"], "/A");
    fireEvent.click(button("Replace"));
    ask(["f1", "f2"], "/B");
    ask(["f3"], "/C");
    expect(screen.getByText("“f2” is already in A")).toBeTruthy();
    fireEvent.click(button("Skip"));
    await screen.findByText("“f1” is already in B");
    expect(answers).toEqual([{ "/a/f1": "replace", "/a/f2": "skip" }]);
    fireEvent.click(button("Stop copying"));
    await screen.findByText("“f3” is already in C");
    // One nobody will answer any more is a no.
    await act(async () => unmount());
    expect(answers.slice(1)).toEqual([null, null]);
  });
});
