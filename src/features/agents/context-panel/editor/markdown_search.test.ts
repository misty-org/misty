// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { afterEach, describe, expect, it } from "vitest";
import { findMarkdownMatches } from "./markdown_search";

const roots: HTMLElement[] = [];

function makeRoot(html: string): HTMLElement {
  const el = document.createElement("div");
  el.innerHTML = html;
  document.body.appendChild(el);
  roots.push(el);
  return el;
}

afterEach(() => {
  for (const el of roots.splice(0)) el.remove();
});

describe("findMarkdownMatches", () => {
  it("returns one range per occurrence, case-insensitively, in document order", () => {
    const root = makeRoot("<p>Fix the BUG</p><p>bug one, Bug two</p>");
    const ranges = findMarkdownMatches(root, "bug");
    expect(ranges).toHaveLength(3);
    expect(ranges.map((r) => r.toString())).toEqual(["BUG", "bug", "Bug"]);
  });

  it("finds matches across nested block elements and code blocks", () => {
    const root = makeRoot(
      "<h2>友链</h2><p><strong>AtomGit</strong> 托管</p><pre><code>atomgit clone</code></pre>",
    );
    expect(findMarkdownMatches(root, "atomgit")).toHaveLength(2);
    expect(findMarkdownMatches(root, "友链")).toHaveLength(1);
  });

  it("matches CJK substrings without word boundaries", () => {
    const root = makeRoot("<p>感谢 AtomGit 平台 G-Star 认证</p>");
    const ranges = findMarkdownMatches(root, "认证");
    expect(ranges).toHaveLength(1);
    expect(ranges[0].toString()).toBe("认证");
  });

  it("keeps occurrences non-overlapping and ignores blank queries", () => {
    const root = makeRoot("<p>aaaa</p>");
    expect(findMarkdownMatches(root, "aa")).toHaveLength(2);
    expect(findMarkdownMatches(root, "   ")).toEqual([]);
    expect(findMarkdownMatches(root, "")).toEqual([]);
  });

  it("honours case sensitivity", () => {
    const root = makeRoot("<p>Bug bug BUG</p>");
    expect(findMarkdownMatches(root, "bug")).toHaveLength(3);
    expect(findMarkdownMatches(root, "bug", { caseSensitive: true })).toHaveLength(1);
  });

  it("honours whole-word matching", () => {
    const root = makeRoot("<p>cat concatenate cat</p>");
    expect(findMarkdownMatches(root, "cat")).toHaveLength(3);
    expect(
      findMarkdownMatches(root, "cat", { wholeWord: true }).map((range) => range.toString()),
    ).toEqual(["cat", "cat"]);
  });

  it("supports regular expressions and ignores invalid ones", () => {
    const root = makeRoot("<p>bug 123 BUG 456</p>");
    expect(findMarkdownMatches(root, "\\d+", { regexp: true })).toHaveLength(2);
    expect(findMarkdownMatches(root, "BUG", { regexp: true })).toHaveLength(2);
    expect(findMarkdownMatches(root, "BUG", { regexp: true, caseSensitive: true })).toHaveLength(1);
    expect(findMarkdownMatches(root, "(", { regexp: true })).toEqual([]);
  });
});
