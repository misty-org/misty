// The files a person has open in projects on their computers, with what they typed and didn't save.
// Every page that shows a file goes by its one document here, so they all see the same edits.
import { create } from "zustand";
import { createAgentEdits, type RunFiles } from "./agent_edits";
import { finishAgentReview, getAgentReview, type AgentRun } from "./agent_review_store";
import { normalizedText, withLineEndings, type FileText } from "./file_text";
import type { ProjectAccessClient, ProjectFileContent } from "./project_access";
import type { CodeFileEdit } from "./lsp_replies";
import { applyTextEdits, StaleEditError } from "./lsp_text_edits";
import { hostOf } from "./remote_folder";
import { isOfflineError } from "./remote_project_error";
import { carryChange, mergeTextThreeWay } from "./three_way_merge";

export interface OpenDocument {
  /** The file's address, such as `device:<id>:/project/src/a.ts`. */
  path: string;
  /** The project's address. */
  folder: string;
  relative: string;
  /** The text as it was last read or saved there. `null` once the file is gone. */
  disk: string | null;
  /** Which version of the file that is. */
  revision?: string;
  /** What the editor shows, with plain line endings. */
  text: string;
  saving?: boolean;
  /** It is saved once its computer is back. */
  waiting?: boolean;
  problem?: string;
  /** The file changed there in the same place as here, so the person has to compare them. */
  overlaps?: boolean;
  /** Counts how often edits were combined with changes on the computer. */
  combined?: number;
}

/** An unsaved document, as it is kept for the next start of the app. */
export type KeptDocument = Pick<OpenDocument, "path" | "folder" | "relative" | "disk" | "text"> & {
  revision?: string;
  /** The person saved it, so it still goes to its computer once that is back. */
  waiting?: boolean;
};

type Access = Pick<
  ProjectAccessClient,
  "target" | "readFile" | "saveFile" | "listDir" | "changeItems" | "waitForChange" | "runFiles"
>;

export interface OpenDocumentsPort {
  /** Reaches the computer of a project by the project's address. */
  access(folder: string): Access;
  versions(run: AgentRun, paths: string[], ended: boolean): Promise<RunFiles | null>;
  /** Keeps what isn't saved, in place of what was kept before. */
  keep(unsaved: KeptDocument[]): void;
}

export const documentPath = (folder: string, relative: string) => {
  const sep = folder.includes("\\") ? "\\" : "/";
  return `${folder.replace(/[\\/]+$/, "")}${sep}${relative.split("/").join(sep)}`;
};

export const isUnsaved = ({ disk, text }: Pick<OpenDocument, "disk" | "text">) =>
  disk === null || normalizedText(disk) !== text;

const reasonOf = (error: unknown) =>
  error instanceof Error && error.message ? error.message : String(error || "Try again.");

/** A file that is open as text. Anything else is only shown. */
const isEditable = (file: ProjectFileContent): file is ProjectFileContent & { text: string } =>
  file.kind === "text" && !file.truncated && typeof file.text === "string";

export function createOpenDocuments(port: OpenDocumentsPort) {
  const useDocuments = create<{ documents: ReadonlyMap<string, OpenDocument> }>(() => ({
    documents: new Map(),
  }));
  const get = (path: string) => useDocuments.getState().documents.get(path);
  let keeping: ReturnType<typeof setTimeout> | undefined;

  function put(path: string, document: OpenDocument | undefined) {
    const documents = new Map(useDocuments.getState().documents);
    if (document) documents.set(path, document);
    else documents.delete(path);
    useDocuments.setState({ documents });
    clearTimeout(keeping);
    keeping = setTimeout(keepNow, 300);
  }

  /** Keeps what isn't saved right away, such as before the phone puts the app to sleep. */
  function keepNow() {
    clearTimeout(keeping);
    keeping = undefined;
    port.keep(
      [...useDocuments.getState().documents.values()]
        .filter(isUnsaved)
        .map(({ path, folder, relative, disk, revision, text, waiting }) => ({
          path,
          folder,
          relative,
          disk,
          text,
          ...(revision === undefined ? {} : { revision }),
          ...(waiting ? { waiting } : {}),
        })),
    );
  }

  const change = (path: string, next: Partial<OpenDocument>) => {
    const now = get(path);
    if (now) put(path, { ...now, ...next });
  };

  /** Whether a file is gone, which isn't the same as a file that can't be read. */
  async function isGone(folder: string, relative: string): Promise<boolean> {
    const parts = relative.split("/");
    for (const [index, name] of parts.entries()) {
      const there = await port
        .access(folder)
        .listDir(parts.slice(0, index).join("/"))
        .catch(() => undefined);
      if (!there) return false;
      if (!there.some((entry) => entry.name === name)) return true;
    }
    return false;
  }

  async function read(folder: string, relative: string): Promise<FileText | undefined> {
    try {
      const file = await port.access(folder).readFile(relative);
      if (!isEditable(file)) return undefined;
      return { text: normalizedText(file.text), crlf: file.text.includes("\r\n") };
    } catch (error) {
      if (isOfflineError(error)) return undefined;
      return (await isGone(folder, relative)) ? { text: null, crlf: false } : undefined;
    }
  }

  const edits = createAgentEdits({
    versions: port.versions,
    read,
    absolute: documentPath,
    draftAt(path) {
      const document = get(path);
      return document && document.disk !== null && isUnsaved(document)
        ? { original: document.disk, text: document.text }
        : undefined;
    },
    takeMerged(path, raw, merged) {
      const document = get(path);
      if (!document || document.saving) return false;
      // The next read brings the revision that belongs to it.
      put(path, { ...document, disk: raw, text: merged, overlaps: false, problem: undefined });
      return true;
    },
  });

  /** Takes in what is in the file now, together with what was typed and not saved. */
  function take(path: string, raw: string, revision: string | undefined) {
    const now = get(path);
    if (!now || now.saving) return;
    const disk = normalizedText(raw);
    if (now.disk === raw) {
      if (now.revision !== revision || now.overlaps) change(path, { revision, overlaps: false });
      return;
    }
    if (now.disk !== null && !isUnsaved(now)) {
      const before = now.text;
      put(path, { ...now, disk: raw, revision, text: disk, overlaps: false, problem: undefined });
      edits.diskChanged(path, before, disk);
      return;
    }
    const merged =
      now.disk === null ? undefined : mergeTextThreeWay(normalizedText(now.disk), now.text, disk);
    if (merged?.kind !== "clean") {
      change(path, { overlaps: true });
      return;
    }
    const before = now.text;
    put(path, {
      ...now,
      disk: raw,
      revision,
      text: merged.merged,
      overlaps: false,
      problem: undefined,
      combined: (now.combined ?? 0) + 1,
    });
    edits.diskChanged(path, before, merged.merged);
  }

  const latest = new Map<string, symbol>();

  /** Reads a file again. It answers what is there when that isn't text to edit. */
  async function refresh(path: string): Promise<ProjectFileContent | undefined> {
    const document = get(path);
    if (!document) return undefined;
    const asked = Symbol();
    latest.set(path, asked);
    try {
      const file = await port.access(document.folder).readFile(document.relative);
      if (latest.get(path) !== asked) return file;
      if (isEditable(file)) take(path, file.text, file.revision);
      else change(path, { overlaps: isUnsaved(document) });
      return file;
    } catch (error) {
      // Nothing is known about it while its computer is away.
      if (isOfflineError(error)) throw error;
      if (latest.get(path) === asked && (await isGone(document.folder, document.relative)))
        change(path, { disk: null, revision: undefined });
      throw error;
    }
  }

  /** Opens a file. What isn't text to edit is answered and not kept as a document. */
  async function open(folder: string, relative: string): Promise<ProjectFileContent> {
    const path = documentPath(folder, relative);
    if (get(path)) return (await refresh(path))!;
    const file = await port.access(folder).readFile(relative);
    if (get(path)) {
      if (isEditable(file)) take(path, file.text, file.revision);
    } else if (isEditable(file))
      put(path, {
        path,
        folder,
        relative,
        disk: file.text,
        revision: file.revision,
        text: normalizedText(file.text),
      });
    return file;
  }

  function edit(path: string, text: string) {
    const now = get(path);
    if (!now || now.text === text) return;
    put(path, { ...now, text });
  }

  async function saveOnce(path: string, text: string) {
    const now = get(path);
    if (!now) return;
    const raw = withLineEndings(text, now.disk ?? "");
    const access = port.access(now.folder);
    if (now.disk === null) {
      const relative = now.relative;
      await makeFolders(now.folder, relative);
      await access.changeItems({ action: "createFile", relative });
      const made = await access.readFile(relative);
      if (!made.revision) throw new Error("This file couldn't be made again.");
      change(path, { revision: await access.saveFile(relative, made.revision, raw), disk: raw });
      return;
    }
    if (!now.revision) {
      const file = await access.readFile(now.relative);
      if (!isEditable(file) || !file.revision || file.text !== now.disk) throw new Error(CHANGED);
      change(path, { revision: file.revision });
    }
    const revision = await access.saveFile(now.relative, get(path)!.revision!, raw);
    change(path, { revision, disk: raw });
  }

  /** Saves a file on its computer. What was typed since stays unsaved. */
  async function save(path: string): Promise<boolean> {
    for (let tries = 0; ; tries++) {
      const now = get(path);
      if (!now || now.saving || now.overlaps) return false;
      if (!isUnsaved(now)) return true;
      const { text } = now;
      put(path, { ...now, saving: true, waiting: false, problem: undefined });
      try {
        await saveOnce(path, text);
        change(path, { saving: false });
        edits.personSaved(path, text);
        return true;
      } catch (error) {
        change(path, { saving: false });
        if (isOfflineError(error)) {
          change(path, { waiting: true });
          return false;
        }
        const before = get(path)?.disk;
        await refresh(path).catch(() => undefined);
        const after = get(path);
        // It changed there. When both sides fit together, the result is saved instead.
        if (after && !after.overlaps && after.disk !== before && after.disk !== null && !tries)
          continue;
        if (!after?.overlaps) change(path, { problem: reasonOf(error) });
        return false;
      }
    }
  }

  /** Saves what waited for a computer that is back, and nothing else. */
  function computerBack(hostId: string) {
    for (const { path, folder, waiting } of useDocuments.getState().documents.values())
      if (waiting && hostOf(folder) === hostId) void save(path);
  }

  const whenSaved = (path: string) =>
    new Promise<void>((resolve) => {
      if (!get(path)?.saving) return resolve();
      const stop = useDocuments.subscribe(() => {
        if (get(path)?.saving) return;
        stop();
        resolve();
      });
    });

  /** The two versions that the person has to choose from, read again. */
  async function versionsOf(path: string) {
    const now = get(path);
    if (!now) throw new Error("This file isn't open anymore.");
    const file = await port
      .access(now.folder)
      .readFile(now.relative)
      .catch(async (error: unknown) => {
        if (!isOfflineError(error) && (await isGone(now.folder, now.relative))) return null;
        throw error;
      });
    if (file && !isEditable(file))
      throw new Error("This file isn't text that can be changed here anymore.");
    return { mine: now.text, theirs: file ? file.text : null, revision: file?.revision };
  }

  /** Goes on with `text`, now that the person saw what is in the file there. */
  function decide(path: string, theirs: string | null, revision: string | undefined, text: string) {
    const now = get(path);
    if (!now || now.saving) return;
    put(path, { ...now, disk: theirs, revision, text, overlaps: false, problem: undefined });
  }

  /** Changes a file there from `before` to `after`. Other unsaved edits stay unsaved. */
  async function changeOnDisk(path: string, before: string, after: string) {
    await whenSaved(path);
    const open = get(path);
    if (!open) throw new Error("Open this file first.");
    if (open.overlaps)
      throw new Error("This file also changed on the computer. Compare the two versions first.");
    await refresh(path);
    const now = get(path);
    if (!now || now.disk === null || now.overlaps || now.saving)
      throw new Error("This file changed again. Nothing was undone.");
    const disk = normalizedText(now.disk);
    const shown = now.text === after ? after : carryChange(now.text, before, after);
    const text = disk === before ? after : carryChange(disk, before, after);
    put(path, { ...now, text: shown, saving: text !== disk });
    if (text === disk) return;
    try {
      await saveOnce(path, text);
    } finally {
      change(path, { saving: false });
    }
  }

  async function makeFolders(folder: string, relative: string) {
    const access = port.access(folder);
    const parents = relative.split("/").slice(0, -1);
    for (const [index, name] of parents.entries()) {
      const there = await access.listDir(parents.slice(0, index).join("/"));
      if (!there.some((entry) => entry.name === name))
        await access.changeItems({
          action: "createFolder",
          relative: [...parents.slice(0, index), name].join("/"),
        });
    }
  }

  /**
   * Makes one change across files: all of it, or nothing. Files that are open change here, where the
   * person saves them, and the others on their computer unless they changed there meanwhile.
   */
  async function applyEdits(folder: string, files: readonly CodeFileEdit[], name: string) {
    const access = port.access(folder);
    const planned: {
      relative: string;
      path: string;
      raw: string;
      revision: string;
      text: string;
    }[] = [];
    for (const { relative, edits, seen: given } of files) {
      const path = documentPath(folder, relative);
      if (get(path)) await refresh(path);
      const document = get(path);
      if (document?.overlaps || document?.saving)
        throw new Error(`Finish your edits in ${relative} first. Nothing was changed.`);
      const file = document
        ? { text: document.disk ?? "", revision: document.revision }
        : await access.readFile(relative).then((it) => (isEditable(it) ? it : undefined));
      if (!file?.revision) throw new Error(`${relative} couldn't be read, so nothing was changed.`);
      const now = document?.text ?? normalizedText(file.text);
      const seen = given ?? normalizedText(file.text);
      let after: string;
      try {
        after = applyTextEdits(seen, edits, name);
      } catch (error) {
        if (!(error instanceof StaleEditError)) throw error;
        throw new Error(`${relative} changed in the meantime. Nothing was changed. Try again.`);
      }
      const merged = mergeTextThreeWay(seen, now, after);
      if (merged.kind === "conflict")
        throw new Error(`Your edits in ${relative} are on the same lines. Nothing was changed.`);
      planned.push({
        relative,
        path,
        raw: file.text,
        revision: file.revision,
        text: merged.merged,
      });
    }
    const typed = new Map(planned.map(({ path }) => [path, get(path)?.text] as const));
    const written: { relative: string; raw: string; revision: string }[] = [];
    const undo = async () => {
      const stuck: string[] = [];
      for (const { relative, raw, revision } of written.reverse())
        await access.saveFile(relative, revision, raw).catch(() => stuck.push(relative));
      return stuck.length
        ? `These files keep the change: ${stuck.join(", ")}.`
        : "Nothing was changed.";
    };
    for (const { relative, path, raw, revision, text } of planned) {
      if (get(path) || text === normalizedText(raw)) continue;
      try {
        const next = await access.saveFile(relative, revision, withLineEndings(text, raw));
        written.push({ relative, raw, revision: next });
      } catch {
        throw new Error(`${relative} couldn't be changed. ${await undo()}`);
      }
    }
    const moved = planned.find(({ path }) => get(path)?.text !== typed.get(path));
    if (moved) throw new Error(`${moved.relative} changed in the meantime. ${await undo()}`);
    let unsaved = 0;
    for (const { path, text } of planned) {
      if (!get(path)) continue;
      edit(path, text);
      if (isUnsaved(get(path)!)) unsaved++;
    }
    return { unsaved };
  }

  const keepAgentEdits = (path: string) => finishAgentReview(path);

  /** Takes an agent's edits out of a file. Kept edits, and everything typed since, stay. */
  async function undoAgentEdits(folder: string, relative: string) {
    const path = documentPath(folder, relative);
    const access = port.access(folder);
    edits.decide(path);
    const review = getAgentReview(path);
    if (!review) return;
    const { base, text, crlf } = review;
    if (base === null) {
      const name = relative.split("/").pop();
      const parent = relative.split("/").slice(0, -1).join("/");
      const entry = (await access.listDir(parent)).find((it) => it.name === name);
      if (entry && !entry.mutationRevision)
        throw new Error("This file couldn't be moved to the Trash.");
      if (entry)
        await access.changeItems({
          action: "trash",
          relative,
          expected: entry.mutationRevision!,
        });
      put(path, undefined);
    } else if (text === null) {
      await makeFolders(folder, relative);
      await access.changeItems({ action: "createFile", relative });
      const made = await access.readFile(relative);
      if (!made.revision) throw new Error("This file couldn't be brought back.");
      await access.saveFile(relative, made.revision, crlf ? base.replace(/\n/g, "\r\n") : base);
      if (get(path)) await refresh(path).catch(() => undefined);
    } else {
      if (!get(path)) await open(folder, relative);
      await changeOnDisk(path, text, base);
    }
    finishAgentReview(path);
  }

  /** Tells the review what the editor shows, whoever changed it. */
  useDocuments.subscribe(({ documents }, { documents: before }) => {
    for (const [path, document] of documents)
      if (before.get(path) !== document) edits.reviewOpenFile(path);
  });
  const registered = new Map<string, () => void>();
  useDocuments.subscribe(({ documents }) => {
    for (const [path, stop] of registered)
      if (!documents.has(path)) {
        stop();
        registered.delete(path);
      }
    for (const path of documents.keys())
      if (!registered.has(path))
        registered.set(
          path,
          edits.registerOpenFile(path, {
            refresh: () => refresh(path).catch(() => undefined),
            text: () => (get(path)?.disk === null ? undefined : get(path)?.text),
          }),
        );
  });

  return {
    useDocuments,
    get,
    open,
    refresh,
    edit,
    save,
    computerBack,
    versionsOf,
    decide,
    undoChange: changeOnDisk,
    applyEdits,
    /** What was typed and what came from the computer meet in the same place. */
    meet: (path: string) => change(path, { overlaps: true }),
    keepAgentEdits,
    undoAgentEdits,
    keepNow,
    edits,
    /** Puts back what wasn't saved when the app ended. */
    restore(kept: readonly KeptDocument[]) {
      const documents = new Map(useDocuments.getState().documents);
      for (const document of kept)
        if (!documents.has(document.path)) documents.set(document.path, { ...document });
      useDocuments.setState({ documents });
    },
    /** Closes a file. What isn't saved goes with it, so the person is asked first. */
    close: (path: string) => put(path, undefined),
    /** A file or folder got another place, and what is open of it goes along. */
    moved(folder: string, from: string, to: string) {
      for (const document of useDocuments.getState().documents.values()) {
        const { relative } = document;
        if (document.folder !== folder) continue;
        if (relative !== from && !relative.startsWith(`${from}/`)) continue;
        const next = to + relative.slice(from.length);
        put(document.path, undefined);
        put(documentPath(folder, next), {
          ...document,
          relative: next,
          path: documentPath(folder, next),
        });
      }
    },
    forget() {
      useDocuments.setState({ documents: new Map() });
      edits.forget();
      keepNow();
    },
  };
}

const CHANGED = "This file changed on the computer.";

export type OpenDocuments = ReturnType<typeof createOpenDocuments>;
