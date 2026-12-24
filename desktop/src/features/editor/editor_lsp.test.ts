import { describe, expect, it } from "vitest";
import {
  clearTargetDiagnostics,
  publishLspDiagnostics,
  selectTargetDiagnostics,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";
import { isProjectLspTrusted, setProjectLspTrusted } from "./editor_lsp_trust";
import {
  detectLspLanguage,
  filePathToUri,
  lspLanguageId,
  uriToRelativePath,
} from "@misty/work/project/editor_lsp_types";

describe("editor LSP types, trust, and diagnostics", () => {
  it("detects TypeScript, JavaScript, Python, Rust, and Go files", () => {
    expect(detectLspLanguage("src/index.ts")).toBe("typescript");
    expect(detectLspLanguage("src/App.tsx")).toBe("typescript");
    expect(detectLspLanguage("scripts/build.mjs")).toBe("typescript");
    expect(detectLspLanguage("app/server.py")).toBe("python");
    expect(detectLspLanguage("crates/project/src/lib.rs")).toBe("rust");
    expect(detectLspLanguage("cmd/api/main.go")).toBe("go");
    expect(detectLspLanguage("README.md")).toBeNull();

    expect(lspLanguageId("src/App.tsx")).toBe("typescriptreact");
    expect(lspLanguageId("src/util.jsx")).toBe("javascriptreact");
    expect(lspLanguageId("src/main.rs")).toBe("rust");
  });

  it("round-trips project file URIs to workspace-relative paths", () => {
    const uri = filePathToUri("/Users/alex/repo", "src/my file.ts");
    expect(uri).toBe("file:///Users/alex/repo/src/my%20file.ts");
    expect(uriToRelativePath("/Users/alex/repo", uri)).toBe("src/my file.ts");
    expect(uriToRelativePath("/Users/alex/repo", "file:///etc/passwd")).toBeNull();
  });

  it.each([
    ["/w", "a+b/#1 ä?.ts", "file:///w/a%2Bb/%231%20%C3%A4%3F.ts"],
    ["C:\\Code\\app", "src/a b.ts", "file:///C:/Code/app/src/a%20b.ts"],
    ["\\\\nas\\share", "a.ts", "file://nas/share/a.ts"],
  ])("addresses %s %s", (root, relative, uri) => {
    expect(filePathToUri(root, relative)).toBe(uri);
    expect(uriToRelativePath(root, uri)).toBe(relative);
  });

  it("knows its own files however a server writes them", () => {
    expect(uriToRelativePath("C:\\Code\\app", "file:///c%3A/code/app/src/A.ts")).toBe("src/A.ts");
    expect(uriToRelativePath("/w", "file:///w/%C3%A4.ts")).toBe("ä.ts");
    expect(uriToRelativePath("/w", "file:///w/../etc/passwd")).toBeNull();
    expect(uriToRelativePath("/w", "file:///work/a.ts")).toBeNull();
    expect(uriToRelativePath("/w", "untitled:a")).toBeNull();
  });

  it("defaults projects to untrusted until explicitly trusted", () => {
    const key = "local:/tmp/untrusted-project-test";
    expect(isProjectLspTrusted(key)).toBe(false);
    setProjectLspTrusted(key, true);
    expect(isProjectLspTrusted(key)).toBe(true);
    setProjectLspTrusted(key, false);
    expect(isProjectLspTrusted(key)).toBe(false);
  });

  it("publishes, orders, and clears diagnostics for a target", () => {
    const targetKey = "local:/repo";
    const uri = filePathToUri("/repo", "src/a.ts");
    publishLspDiagnostics(targetKey, "/repo", uri, [
      {
        range: { start: { line: 9, character: 2 } },
        severity: 2,
        message: "Unused variable",
        source: "ts",
      },
      {
        range: { start: { line: 3, character: 0 } },
        severity: 1,
        message: "Type mismatch",
        source: "ts",
        code: "TS2322",
      },
    ]);

    const items = selectTargetDiagnostics(useEditorDiagnosticsStore.getState().byTarget, targetKey);
    expect(items).toHaveLength(2);
    expect(items[0].severity).toBe("error");
    expect(items[0].line).toBe(4);
    expect(items[0].column).toBe(1);
    expect(items[0].path).toBe("src/a.ts");
    expect(items[1].severity).toBe("warning");
    expect(items[1].line).toBe(10);

    clearTargetDiagnostics(targetKey);
    expect(
      selectTargetDiagnostics(useEditorDiagnosticsStore.getState().byTarget, targetKey),
    ).toHaveLength(0);
  });
});
