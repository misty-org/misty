import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, it } from "node:test";
import {
  pairedDllName,
  prepareSandboxedDevCopy,
  stageWindowsCefRuntime,
} from "./windows_cef.ts";

describe("windows_cef sandbox bootstrap staging", () => {
  it("stages bootstrap.exe as misty-desktop.exe beside matching misty-desktop.dll and CEF assets", () => {
    const tmp = mkdtempSync(join(tmpdir(), "misty-win-cef-test-"));
    try {
      const cefDir = join(tmp, "cef");
      const targetDir = join(tmp, "stage");
      mkdirSync(join(cefDir, "locales"), { recursive: true });
      writeFileSync(join(cefDir, "bootstrap.exe"), "FAKE-BOOTSTRAP-EXE");
      writeFileSync(join(cefDir, "bootstrapc.exe"), "FAKE-BOOTSTRAPC-EXE");
      writeFileSync(join(cefDir, "libcef.dll"), "FAKE-LIBCEF-DLL");
      writeFileSync(join(cefDir, "chrome_elf.dll"), "FAKE-CHROME-ELF");
      writeFileSync(join(cefDir, "icudtl.dat"), "FAKE-ICU");
      writeFileSync(join(cefDir, "locales", "en-US.pak"), "FAKE-LOCALE");
      const dllPath = join(tmp, "misty_lib.dll");
      writeFileSync(dllPath, "FAKE-MISTY-CDYLIB");

      const staged = stageWindowsCefRuntime({
        cefDir,
        dllPath,
        targetDir,
        consoleExeName: "misty-desktop-console.exe",
      });

      assert.equal(readFileSync(staged.executable, "utf8"), "FAKE-BOOTSTRAP-EXE");
      assert.equal(readFileSync(staged.dll, "utf8"), "FAKE-MISTY-CDYLIB");
      assert.equal(
        readFileSync(staged.consoleExecutable!, "utf8"),
        "FAKE-BOOTSTRAPC-EXE",
      );
      assert.equal(readFileSync(join(targetDir, "libcef.dll"), "utf8"), "FAKE-LIBCEF-DLL");
      assert.equal(
        readFileSync(join(targetDir, "locales", "en-US.pak"), "utf8"),
        "FAKE-LOCALE",
      );
      assert.equal(pairedDllName(staged.executable), "misty-desktop.dll");
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  it("pairs unique sandboxed dev copies and cleans up both exe and dll", () => {
    const tmp = mkdtempSync(join(tmpdir(), "misty-win-cef-dev-"));
    try {
      const cefDir = join(tmp, "cef");
      const buildDir = join(tmp, "debug");
      mkdirSync(cefDir, { recursive: true });
      mkdirSync(buildDir, { recursive: true });
      writeFileSync(join(cefDir, "bootstrap.exe"), "BOOT");
      writeFileSync(join(cefDir, "libcef.dll"), "LIBCEF");
      writeFileSync(join(buildDir, "misty-desktop.exe"), "BIN");
      writeFileSync(join(buildDir, "misty_lib.dll"), "DLL");

      const copy = prepareSandboxedDevCopy(join(buildDir, "misty-desktop.exe"), cefDir, "123-abc");
      assert.equal(existsSync(copy.executable), true);
      assert.equal(existsSync(copy.dll), true);
      assert.equal(pairedDllName(copy.executable), "misty-desktop-123-abc.dll");
      assert.equal(readFileSync(copy.executable, "utf8"), "BOOT");
      assert.equal(readFileSync(copy.dll, "utf8"), "DLL");
      copy.cleanup();
      assert.equal(existsSync(copy.executable), false);
      assert.equal(existsSync(copy.dll), false);
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });
});
