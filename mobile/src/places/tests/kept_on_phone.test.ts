import { Directory, File, Paths } from "expo-file-system";
import { expect, test, vi } from "vitest";

vi.mock("expo-file-system", () => import("./phone_files"));

import { useFiles } from "../files_store";
import { followPins, forgetPins, usePins } from "../pins";
import { unsavedFile } from "../phone_cache";
import { movePrivateData, privateFolder } from "../phone/private_data";

const put = (folder: Directory, name: string, words: string) => {
  folder.create({ intermediates: true, idempotent: true });
  new File(folder, name).writeSync(words);
};

test("nothing of Misty's own stays where iOS's Files app shows it", () => {
  put(new Directory(Paths.document, "Misty"), "mine.txt", "the person's");
  put(new Directory(Paths.document, "library"), "1.docx", "old");
  put(new Directory(Paths.document, "library"), "2.docx", "older");
  put(new Directory(privateFolder, "library"), "2.docx", "newer");
  put(new Directory(Paths.document, "files", "unsaved"), "3.md", "a change");
  put(new Directory(Paths.document, "kept"), "agents.json", "{}");
  movePrivateData();
  expect(new File(privateFolder, "library", "1.docx").textSync()).toBe("old");
  // Nothing is replaced, so this one stays rather than being lost.
  expect(new File(privateFolder, "library", "2.docx").textSync()).toBe("newer");
  expect(new File(Paths.document, "library", "2.docx").textSync()).toBe("older");
  expect(new File(privateFolder, "files", "unsaved", "3.md").textSync()).toBe("a change");
  expect(new File(privateFolder, "kept", "agents.json").textSync()).toBe("{}");
  expect(new Directory(Paths.document, "kept").exists).toBe(false);
  expect(new Directory(Paths.document, "files").exists).toBe(false);
  expect(new File(Paths.document, "Misty", "mine.txt").exists).toBe(true);
  expect(unsavedFile("a.md").uri.startsWith(privateFolder.uri)).toBe(true);
});

test("each place keeps how it is shown, also after a start", async () => {
  const { setView, forgetViews } = useFiles.getState();
  setView("computer:mbp", { layout: "grid" });
  setView("computer:mbp", { hidden: true });
  setView("picked:1", { sort: "size" });
  vi.resetModules();
  const again = (await import("../files_store")).useFiles;
  expect(again).not.toBe(useFiles);
  expect(again.getState().views).toEqual({ "computer:mbp": { layout: "grid", hidden: true }, "picked:1": { sort: "size" } });
  forgetViews((id) => id.startsWith("computer:"));
  expect(useFiles.getState().views).toEqual({ "picked:1": { sort: "size" } });
});

test("pinned folders outlast a start, follow a new name and go one computer at a time", async () => {
  usePins.setState({ pins: { "computer:mbp": [{ path: "/Work", name: "Work" }, { path: "/Work/2026", name: "2026" }, { path: "/Workshop", name: "Workshop" }], "computer:mini": [{ path: "/a", name: "a" }] } });
  followPins("computer:mbp", { path: "/Work", name: "Work" }, { path: "/Jobs", name: "Jobs" });
  vi.resetModules();
  const again = (await import("../pins")).usePins;
  expect(again).not.toBe(usePins);
  expect(again.getState().pins["computer:mbp"]).toEqual([{ path: "/Jobs", name: "Jobs" }, { path: "/Jobs/2026", name: "2026" }, { path: "/Workshop", name: "Workshop" }]);
  forgetPins((id) => id === "computer:mbp");
  expect(usePins.getState().pins).toEqual({ "computer:mini": [{ path: "/a", name: "a" }] });
});
