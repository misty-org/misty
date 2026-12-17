import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { constants, copyFileSync, lstatSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const fromHere = (relative) => fileURLToPath(new URL(relative, import.meta.url));

// Build outside the desktop's watched workspace. A local copy of Cargo.lock
// keeps the app's resolved dependencies without modifying its lock or index.
export function buildBridge(t) {
  const root = mkdtempSync("/tmp/misty-herdr-test-");
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const tauri = fromHere("../../../src-tauri/");
  const protocol = JSON.stringify(join(tauri, "crates", "protocol"));
  copyFileSync(join(tauri, "Cargo.lock"), join(root, "Cargo.lock"));
  copyFileSync(fromHere("bridge.rs"), join(root, "bridge.rs"));
  for (const program of ["misty-agents", "misty-tui"]) {
    const source = join(tauri, "target", "debug", program);
    assert(
      lstatSync(source, { throwIfNoEntry: false })?.isFile(),
      "Run node tasks/agents_program.ts dev --offline first",
    );
    copyFileSync(source, join(root, program), constants.COPYFILE_FICLONE);
  }
  writeFileSync(
    join(root, "Cargo.toml"),
    `
[package]
name = "herdr-test-client"
version = "0.0.0"
edition = "2021"

[[bin]]
name = "herdr-test-client"
path = "bridge.rs"

[dependencies]
protocol = { path = ${protocol} }
tempfile = "3"
tokio = { version = "1", features = ["io-util", "macros", "rt", "sync", "time"] }
`,
  );
  execFileSync("cargo", ["build", "--quiet", "--offline", "--target-dir", "target"], {
    cwd: root,
    timeout: 120000,
  });
  const binary = join(root, "herdr-test-client");
  copyFileSync(join(root, "target/debug/herdr-test-client"), binary);
  return binary;
}

export function launchBridge(binary) {
  const child = spawn(binary, [], {
    cwd: "/private/tmp",
    env: { PATH: "/usr/bin:/bin" },
    stdio: ["pipe", "pipe", "inherit"],
  });
  const result = once(child, "exit");
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const receive = async () => {
    const { value, done } = await lines.next();
    assert(!done, "The isolated native client ended early");
    return value;
  };
  const send = (key) => child.stdin.write(key + "\n");
  let first = true;
  return {
    async connect(open) {
      if (first) {
        assert.equal(open, true);
        assert.equal(await receive(), "ready");
        first = false;
      } else {
        send(open ? "attach" : "detach");
        assert.equal(await receive(), open ? "attached" : "detached");
      }
    },
    async read() {
      send("read");
      const line = await receive();
      assert.match(line, /^frame:(?:[a-f0-9]{2})*$/);
      return Buffer.from(line.slice(6), "hex");
    },
    send,
    async stop() {
      if (child.stdin.writable) child.stdin.end("quit\n");
      const [code] = await result;
      assert.equal(code, 0, "The isolated client and server should stop cleanly");
    },
  };
}
