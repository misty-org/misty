import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

/** A throwaway folder standing in for the phone's own. It stays the same when a test loads the app's code anew. */
const here = globalThis as { phoneFolder?: string };
const phone = (here.phoneFolder ??= mkdtempSync(path.join(tmpdir(), "misty-phone-files-")));
process.on("exit", () => rmSync(phone, { recursive: true, force: true }));

const join = (parts: (string | { uri: string })[]) => path.join(...parts.map((part) => (typeof part === "string" ? part : part.uri)));

class Item {
  uri: string;
  constructor(...parts: (string | { uri: string })[]) {
    this.uri = join(parts);
  }
  get name() {
    return path.basename(this.uri);
  }
  get parentDirectory(): Directory {
    return new Directory(path.dirname(this.uri));
  }
  get exists() {
    return existsSync(this.uri);
  }
  delete() {
    rmSync(this.uri, { recursive: true });
  }
}

export class Directory extends Item {
  create(_options?: { intermediates?: boolean; idempotent?: boolean }) {
    mkdirSync(this.uri, { recursive: true });
  }
  list(): Item[] {
    return readdirSync(this.uri).map((name) => (statSync(path.join(this.uri, name)).isDirectory() ? new Directory(this, name) : new File(this, name)));
  }
}

export enum FileMode {
  ReadWrite = "rw",
  ReadOnly = "r",
  WriteOnly = "w",
  Append = "wa",
  Truncate = "wt",
}

/** The parts of expo-file-system's File that Files uses, on this computer's disk. */
export class File extends Item {
  get size() {
    return this.exists ? statSync(this.uri).size : 0;
  }
  get lastModified() {
    return this.exists ? statSync(this.uri).mtimeMs : null;
  }
  async write(content: string | Uint8Array | ArrayBuffer, options?: { encoding?: "base64" }) {
    if (typeof content === "string") {
      writeFileSync(this.uri, content, options?.encoding ?? "utf8");
    } else if (content instanceof Uint8Array) {
      writeFileSync(this.uri, content);
    } else {
      writeFileSync(this.uri, new Uint8Array(content));
    }
  }
  writeSync(text: string) {
    writeFileSync(this.uri, text);
  }
  textSync() {
    return readFileSync(this.uri, "utf8");
  }
  async text() {
    return this.textSync();
  }
  async bytes(): Promise<Uint8Array<ArrayBuffer>> {
    const buf = readFileSync(this.uri);
    const copy = new Uint8Array(new ArrayBuffer(buf.byteLength));
    copy.set(buf);
    return copy;
  }
  async arrayBuffer(): Promise<ArrayBuffer> {
    return (await this.bytes()).buffer;
  }
  async copy(to: File, options?: { overwrite?: boolean }) {
    if (to.exists && !options?.overwrite) throw new Error("There is a file already.");
    copyFileSync(this.uri, to.uri);
  }
  moveSync(to: File | Directory) {
    const uri = to instanceof Directory ? path.join(to.uri, this.name) : to.uri;
    renameSync(this.uri, uri);
    this.uri = uri;
  }
  async move(to: File) {
    this.moveSync(to);
  }
}

export const Paths = { cache: new Directory(phone, "Library", "Caches"), document: new Directory(phone, "Documents") };
