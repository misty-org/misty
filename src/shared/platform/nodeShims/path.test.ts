import { describe, expect, it } from "vitest";
import path from "./path";

describe("the browser's stand-in for Node's path", () => {
  it("joins and tidies paths as Node does", () => {
    expect(path.join("a", "b/../c", "./d")).toBe("a/c/d");
    expect(path.join("/a/", "", "b")).toBe("/a/b");
    expect(path.join()).toBe(".");
    expect(path.normalize("/../x")).toBe("/x");
    expect(path.normalize("/")).toBe("/");
  });

  it("resolves against the root, a later absolute part winning", () => {
    expect(path.resolve("a", "b")).toBe("/a/b");
    expect(path.resolve("/x", "y", "/z", "w")).toBe("/z/w");
    expect(path.isAbsolute("/x")).toBe(true);
    expect(path.isAbsolute("x")).toBe(false);
  });

  it("splits a path into its folder, name and extension", () => {
    expect(path.dirname("/a/b/c.txt")).toBe("/a/b");
    expect(path.dirname("/c.txt")).toBe("/");
    expect(path.dirname("c.txt")).toBe(".");
    expect(path.basename("/a/b/c.txt")).toBe("c.txt");
    expect(path.basename("/a/b/c.txt", ".txt")).toBe("c");
    expect(path.extname("/a/archive.tar.gz")).toBe(".gz");
    expect(path.extname("/a/.bashrc")).toBe("");
  });

  it("says how to get from one path to another", () => {
    expect(path.relative("/a/b/c", "/a/d")).toBe("../../d");
    expect(path.relative("/a", "/a/b/c")).toBe("b/c");
    expect(path.relative("/a", "/a")).toBe("");
    expect(path.sep).toBe("/");
  });
});
