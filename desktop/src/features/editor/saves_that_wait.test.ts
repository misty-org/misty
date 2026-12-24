import { expect, it, vi } from "vitest";
import {
  createOpenDocuments,
  documentPath,
  type KeptDocument,
} from "@misty/work/project/open_documents";
import { RemoteHostOfflineError } from "@misty/work/project/remote_project_error";

const ROOT = "device:mac:ssh:tea:/project";
const FILE = documentPath(ROOT, "a.md");

/** One start of the app, with the disk and what the phone kept from the last one. */
function start(there: { away: boolean; text: string }, kept: { documents: KeptDocument[] }) {
  const reach = () => {
    if (there.away) throw new RemoteHostOfflineError("tea");
  };
  const documents = createOpenDocuments({
    access: () =>
      ({
        readFile: async () => {
          reach();
          return { kind: "text", text: there.text, revision: there.text };
        },
        saveFile: async (_name: string, _revision: string, text: string) => {
          reach();
          return (there.text = text);
        },
        listDir: async () => [{ name: "a.md" }],
      }) as never,
    versions: async () => null,
    keep: (documents) => {
      kept.documents = documents;
    },
  });
  documents.restore(kept.documents);
  return documents;
}

it("sends what was saved while a computer was away, even after the app starts again", async () => {
  const there = { away: false, text: "old\n" };
  const kept = { documents: [] as KeptDocument[] };
  const before = start(there, kept);
  await before.open(ROOT, "a.md");
  there.away = true;
  before.edit(FILE, "saved\n");
  expect(await before.save(FILE)).toBe(false);
  before.keepNow();

  const after = start(there, kept);
  there.away = false;
  after.computerBack("device:mac");
  await vi.waitFor(() => expect(there.text).toBe("saved\n"));
  expect(after.get(FILE)?.waiting).toBe(false);
});

it("doesn't send what was only typed", async () => {
  const there = { away: false, text: "old\n" };
  const kept = { documents: [] as KeptDocument[] };
  const before = start(there, kept);
  await before.open(ROOT, "a.md");
  before.edit(FILE, "typed\n");
  before.keepNow();

  const after = start(there, kept);
  after.computerBack("device:mac");
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(there.text).toBe("old\n");
  expect(after.get(FILE)?.text).toBe("typed\n");
});
