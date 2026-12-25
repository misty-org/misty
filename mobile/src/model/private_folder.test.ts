import { Directory, File, Paths } from "expo-file-system";
import { expect, test } from "vitest";
import { movePrivateData, privateFolder } from "./private_folder";

const put = (folder: Directory, name: string, words: string) => {
  folder.create({ intermediates: true, idempotent: true });
  new File(folder, name).writeSync(words);
};

test("nothing of Misty's own stays in Documents", () => {
  put(new Directory(Paths.document, "library"), "1.docx", "old");
  put(new Directory(Paths.document, "library"), "2.docx", "older");
  put(new Directory(privateFolder, "library"), "2.docx", "newer");
  put(new Directory(Paths.document, "kept"), "agents.json", "{}");
  movePrivateData();
  expect(new File(privateFolder, "library", "1.docx").textSync()).toBe("old");
  // Nothing is replaced, so this one stays rather than being lost.
  expect(new File(privateFolder, "library", "2.docx").textSync()).toBe("newer");
  expect(new File(Paths.document, "library", "2.docx").textSync()).toBe("older");
  expect(new File(privateFolder, "kept", "agents.json").textSync()).toBe("{}");
  expect(new Directory(Paths.document, "kept").exists).toBe(false);
});
