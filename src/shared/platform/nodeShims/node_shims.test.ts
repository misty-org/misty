import { describe, expect, it, vi } from "vitest";

vi.mock("../desktop_os", () => ({ desktopOs: vi.fn(() => "macos") }));

import { desktopOs } from "../desktop_os";
import crypto from "./crypto";
import fs from "./fs";
import fsPromises from "./fs_promises";
import assert, { AsyncLocalStorage, StringDecoder, createServer, execFile } from "./other";
import os from "./os";
import util from "./util";

describe("the browser's stand-ins for Node's modules", () => {
  it("lets a library write nowhere and refuses to read files", () => {
    expect(fs.existsSync()).toBe(false);
    expect(fs.readdirSync()).toEqual([]);
    expect(fs.writeFileSync()).toBeUndefined();
    expect(() => fs.readFileSync()).toThrow("fs.readFileSync is unavailable in the Misty app");
    expect(() => fs.statSync()).toThrow("unavailable");
    expect(() => fs.createWriteStream()).toThrow("unavailable");
  });

  it("does the same for the promise versions", async () => {
    await expect(fsPromises.writeFile()).resolves.toBeUndefined();
    await expect(fsPromises.mkdir()).resolves.toBeUndefined();
    await expect(fsPromises.readFile()).rejects.toThrow("fs.readFile is unavailable");
    await expect(fsPromises.stat()).rejects.toThrow("unavailable");
  });

  it("refuses to start processes or servers", () => {
    expect(() => execFile()).toThrow("child_process.execFile is unavailable");
    expect(() => createServer()).toThrow("net.createServer is unavailable");
  });

  it("keeps a value for the length of a call", () => {
    const store = new AsyncLocalStorage<string>();
    expect(store.getStore()).toBeUndefined();
    const inner = store.run("outer", () => store.run("inner", () => store.getStore()));
    expect(inner).toBe("inner");
    expect(store.getStore()).toBeUndefined();
    expect(() =>
      store.run("x", () => {
        throw new Error("fails");
      }),
    ).toThrow("fails");
    expect(store.getStore()).toBeUndefined();
  });

  it("decodes text split across chunks", () => {
    const decoder = new StringDecoder();
    const bytes = new TextEncoder().encode("héllo");
    expect(decoder.write(bytes.slice(0, 2)) + decoder.write(bytes.slice(2))).toBe("héllo");
    expect(decoder.end()).toBe("");
    expect(new StringDecoder().end(new TextEncoder().encode("ok"))).toBe("ok");
  });

  it("asserts as Node does", () => {
    expect(() => assert(0)).toThrow("Assertion failed");
    expect(() => assert("", "needed a name")).toThrow("needed a name");
    expect(() => assert(1)).not.toThrow();
  });

  it("hashes the same input to the same sixteen-character digest", () => {
    const a = crypto.createHash().update("abc").update(new TextEncoder().encode("def")).digest();
    const b = crypto.createHash().update("abcdef").digest();
    expect(a).toBe(b);
    expect(a).toHaveLength(16);
    expect(crypto.createHash().update("abcdeg").digest()).not.toBe(a);
  });

  it("formats, compares and promisifies as Node's util does", async () => {
    expect(util.format("a", 1, { b: 2 })).toBe('a 1 {"b":2}');
    const cyclic: Record<string, unknown> = {};
    cyclic.self = cyclic;
    expect(util.inspect(cyclic)).toBe("[object Object]");
    expect(util.isDeepStrictEqual({ a: [1] }, { a: [1] })).toBe(true);
    expect(util.isDeepStrictEqual({ a: 1 }, { a: 2 })).toBe(false);
    const ok = util.promisify<number>((value, done) =>
      (done as (error: unknown, value: number) => void)(null, (value as number) * 2),
    );
    await expect(ok(4)).resolves.toBe(8);
    const failing = util.promisify((done) => (done as (error: unknown) => void)(new Error("no")));
    await expect(failing()).rejects.toThrow("no");
  });

  it("names the platform as Node would", () => {
    expect(os.platform()).toBe("darwin");
    vi.mocked(desktopOs).mockReturnValueOnce("windows");
    expect(os.platform()).toBe("win32");
    vi.mocked(desktopOs).mockReturnValueOnce("linux");
    expect(os.platform()).toBe("linux");
    expect(os.tmpdir()).toBe("/tmp");
    expect(os.EOL).toBe("\n");
  });
});
