import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ArchiveItem, PutBackDoubt } from "@/features/file-access";
import { answer, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  DiffView: ({ lineNotes = [] }: { lineNotes?: { content: ReactNode }[] }) => (
    <div>
      {lineNotes.map((note, index) => (
        <div key={index}>{note.content}</div>
      ))}
    </div>
  ),
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { ArchiveDialog } from "./ArchiveDialog";
import { BatchRenameDialog } from "./BatchRenameDialog";
import { CompareDialog } from "./CompareDialog";
import { PutBackDialog } from "./PutBackDialog";
import { TextCompareDialog } from "./TextCompareDialog";

const show = (node: ReactNode) => render(<TooltipProvider>{node}</TooltipProvider>);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const off = (name: string) => button(name).hasAttribute("disabled");

beforeEach(() => resetNative());
afterEach(cleanup);

describe("TextCompareDialog", () => {
  const texts: Record<string, { text: string; stamp: string }> = {
    "/a/x.txt": { text: "one\ntwo\nthree\nfour\n", stamp: "L" },
    "/b/x.txt": { text: "one\n2\nthree\n4\n", stamp: "R" },
  };
  const open = (onSaved = vi.fn(), onClose = vi.fn()) => {
    answer("op:files.read_text", (input: Record<string, unknown>) => texts[String(input.path)]);
    show(
      <TextCompareDialog left="/a/x.txt" right="/b/x.txt" onSaved={onSaved} onClose={onClose} />,
    );
    return { onSaved, onClose };
  };

  it("saves what was chosen over the file it was opened from", async () => {
    answer("op:files.save_text", { text: "", stamp: "L2" });
    const { onSaved } = open();
    const second = await screen.findByRole("radiogroup", { name: "Change 2 of 2" });
    expect(off("Save")).toBe(true);
    fireEvent.click([...second.querySelectorAll<HTMLElement>('[role="radio"]')][2]);
    await waitFor(() => expect(off("Save")).toBe(false));
    fireEvent.click(button("Save"));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(sent("op:files.save_text")).toEqual([
      { path: "/a/x.txt", text: "one\ntwo\nthree\nfour\n4\n", stamp: "L" },
    ]);
  });

  it("keeps what was typed when the file changed meanwhile", async () => {
    refuse("op:files.save_text", "x.txt was changed by something else.");
    const { onSaved } = open();
    await screen.findByRole("radiogroup", { name: "Change 1 of 2" });
    fireEvent.click(screen.getByRole("radio", { name: "Result" }));
    const text = await screen.findByLabelText("The merged text");
    fireEvent.change(text, { target: { value: "my own words\n" } });
    fireEvent.click(button("Save"));
    expect(await screen.findByText("x.txt was changed by something else.")).toBeTruthy();
    expect((text as HTMLTextAreaElement).value).toBe("my own words\n");
    expect(onSaved).not.toHaveBeenCalled();
    fireEvent.click(button("Discard"));
    expect((text as HTMLTextAreaElement).value).toBe(texts["/a/x.txt"].text);
  });

  it("says why two files can't be compared", async () => {
    refuse("op:files.read_text", "x.txt isn't a text file.");
    const onClose = vi.fn();
    show(
      <TextCompareDialog left="/a/x.txt" right="/b/x.txt" onSaved={vi.fn()} onClose={onClose} />,
    );
    expect(await screen.findByText("x.txt isn't a text file.")).toBeTruthy();
  });

  it("opens from a changed file in a folder comparison", async () => {
    answer("op:files.compare", [
      { relative: "x.txt", state: "changed", folder: false, leftSize: 1, rightSize: 2 },
    ]);
    answer("op:files.read_text", (input: Record<string, unknown>) => texts[String(input.path)]);
    show(<CompareDialog left="/a" right="/b" onClose={vi.fn()} />);
    fireEvent.click(await screen.findByText("x.txt"));
    expect(await screen.findByRole("radiogroup", { name: "Change 1 of 2" })).toBeTruthy();
  });
});

describe("ArchiveDialog", () => {
  const item = (path: string, more: Partial<ArchiveItem> = {}): ArchiveItem => ({
    path,
    kind: "file",
    size: 2000,
    locked: false,
    ...more,
  });
  const open = (onExtract = vi.fn()) => {
    show(<ArchiveDialog path="/a/x.zip" stamp={5} onExtract={onExtract} onClose={vi.fn()} />);
    return onExtract;
  };

  it("goes into folders, previews a file and extracts what is picked", async () => {
    answer("op:files.look_inside", {
      items: [item("trip/day.txt"), item("trip/secret.txt", { locked: true }), item("top.txt")],
      leftOut: 2,
      cut: false,
    });
    answer("op:files.head_inside", { text: "sand", truncated: false, binary: false });
    const onExtract = open();
    expect(await screen.findByText("2 items that Files won't unpack aren't listed.")).toBeTruthy();
    expect(off("Extract selected")).toBe(true);
    fireEvent.click(screen.getByText("trip"));
    expect(await screen.findByText("2.0 KB, Locked with a password")).toBeTruthy();
    fireEvent.click(screen.getByText("day.txt"));
    await waitFor(() =>
      expect(sent("op:files.head_inside")[0]).toMatchObject({
        path: "/a/x.zip",
        item: "trip/day.txt",
      }),
    );
    fireEvent.click(button("Back to the folder above"));
    fireEvent.click(await screen.findByRole("checkbox", { name: "Extract day.txt" }));
    fireEvent.click(button("Extract selected"));
    expect(onExtract).toHaveBeenCalledWith(["trip/day.txt"]);
  });

  it("shows what is in a picked folder as picked too", async () => {
    answer("op:files.look_inside", { items: [item("trip/day.txt")], leftOut: 0, cut: true });
    open();
    expect(await screen.findByText("There is more in this archive than is listed.")).toBeTruthy();
    fireEvent.click(screen.getByRole("checkbox", { name: "Extract trip" }));
    fireEvent.click(screen.getByText("trip"));
    const inside = await screen.findByRole("checkbox", { name: "Extract day.txt" });
    expect(inside.getAttribute("aria-checked")).toBe("true");
    expect(inside.hasAttribute("disabled")).toBe(true);
  });

  it("says why an archive can't be opened, and tries again", async () => {
    refuse("op:files.look_inside", "x.zip: it is damaged");
    open();
    expect(await screen.findByText("x.zip: it is damaged")).toBeTruthy();
    answer("op:files.look_inside", { items: [], leftOut: 0, cut: false });
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("This archive is empty.")).toBeTruthy();
  });
});

describe("BatchRenameDialog, with several changes at once", () => {
  const rows = (problem?: string) => (input: Record<string, unknown>) =>
    (input.paths as string[]).map((path, index) => ({
      from: path.slice(3),
      to: `new ${path.slice(3)}`,
      clash: Boolean(problem) && index === 1,
      problem: index === 1 ? problem : undefined,
    }));
  const steps = () =>
    (sent("op:files.rename_preview").at(-1)?.rule as { steps: Record<string, unknown> }).steps;

  it("sends each change that was set", async () => {
    answer("op:files.rename_preview", rows());
    show(<BatchRenameDialog paths={["/a/x.txt"]} onDone={vi.fn()} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Combine" }));
    fireEvent.change(screen.getByLabelText("Find"), { target: { value: "x" } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Match capital letters" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Use a pattern" }));
    fireEvent.change(screen.getByLabelText("Text before"), { target: { value: "A " } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Number the names" }));
    fireEvent.change(screen.getByLabelText("Start numbers at"), { target: { value: "5" } });
    fireEvent.change(screen.getByLabelText("Count up by"), { target: { value: "10" } });
    fireEvent.change(screen.getByLabelText("Digits"), { target: { value: "3" } });
    await waitFor(() =>
      expect(steps()).toEqual({
        find: "x",
        replace: "",
        case: true,
        pattern: true,
        letters: "same",
        prefix: "A ",
        suffix: "",
        date: null,
        number: { start: 5, step: 10, digits: 3, at: "after" },
      }),
    );
  });

  it("takes a name typed for one item and says what is wrong with another", async () => {
    answer("op:files.rename_preview", rows("A file can't have this name"));
    show(<BatchRenameDialog paths={["/a/x.txt", "/a/y.txt"]} onDone={vi.fn()} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Combine" }));
    expect(await screen.findByText("A file can't have this name: stays as it is")).toBeTruthy();
    fireEvent.click(button("Type a name for x.txt"));
    fireEvent.change(screen.getByLabelText("New name for x.txt"), {
      target: { value: "mine.txt" },
    });
    await waitFor(() =>
      expect(sent("op:files.rename_preview").at(-1)).toMatchObject({
        rule: { kind: "steps", typed: [{ path: "/a/x.txt", name: "mine.txt" }] },
      }),
    );
  });

  it("can't rename while the pattern doesn't work", async () => {
    answer("op:files.rename_preview", rows());
    show(<BatchRenameDialog paths={["/a/x.txt"]} onDone={vi.fn()} onClose={vi.fn()} />);
    await waitFor(() => expect(off("Rename")).toBe(false));
    refuse("op:files.rename_preview", "That pattern doesn't work.");
    fireEvent.change(screen.getByLabelText("Find"), { target: { value: "(" } });
    expect(await screen.findByText("That pattern doesn't work.")).toBeTruthy();
    expect(off("Rename")).toBe(true);
  });
});

describe("PutBackDialog", () => {
  const doubts: PutBackDoubt[] = [
    { id: "1", name: "one", folder: "/a", why: "taken" },
    { id: "2", name: "two", folder: "/gone", why: "gone" },
    { id: "3", name: "three", folder: "", why: "unknown" },
  ];

  it("asks for each reason and answers for each item", () => {
    const onDone = vi.fn();
    show(<PutBackDialog doubts={doubts} onDone={onDone} />);
    expect(screen.getByText("3 items can't simply go back")).toBeTruthy();
    expect(screen.queryByRole("radio", { name: "Replace" })).toBeNull();
    const gone = screen.getByRole("radiogroup", { name: "Folder is gone" });
    fireEvent.click([...gone.querySelectorAll<HTMLElement>('[role="radio"]')][0]);
    fireEvent.click(button("Continue"));
    expect(onDone).toHaveBeenCalledWith({ "1": "back", "2": "leave", "3": "move" });
  });

  it("does nothing when cancelled", () => {
    const onDone = vi.fn();
    show(<PutBackDialog doubts={doubts} onDone={onDone} />);
    fireEvent.click(button("Cancel"));
    expect(onDone).toHaveBeenCalledWith(null);
  });
});
