import { describe, expect, it } from "vitest";
import { buildPromptLink } from "@misty/agent-kit/conversation/promptLink";
import { incomingPrompt, sanitizeLinkedPrompt } from "./promptLinks";

describe("private prompt links", () => {
  it("round-trips text without interpreting query characters or exporting any local identifiers", () => {
    const text = "Explain C++ & Rust? #1 /a/b\n  example";
    const url = new URL(buildPromptLink(text));
    expect(url.protocol).toBe("misty:");
    expect(url.hostname).toBe("new");
    expect([...url.searchParams]).toEqual([["prompt", text]]);
    expect(incomingPrompt(url.search)).toMatchObject({
      ok: true,
      value: { kind: "new", prompt: { text } },
    });
  });
  it("retains emoji and code indentation, strips invisible markup, and normalizes line endings", () => {
    expect(sanitizeLinkedPrompt("\n  read\u200b\u202e\r\n  👩‍💻")).toEqual({
      text: "  read\n  👩‍💻",
      hiddenCharacters: 2,
    });
  });
  it("resolves short GitHub repo and PR forms and GitLab subgroups without contacting a host", () => {
    expect(
      incomingPrompt("?repo=foo/bar.git&prompt=Try&provider=CODEX&model=test-1"),
    ).toMatchObject({
      ok: true,
      value: {
        repository: { url: "https://github.com/foo/bar" },
        provider: "codex",
        model: "test-1",
      },
    });
    expect(incomingPrompt("?pr=foo/bar%2312")).toMatchObject({
      ok: true,
      value: {
        kind: "pull-request",
        pullRequest: { number: 12, url: "https://github.com/foo/bar/pull/12" },
      },
    });
    expect(
      incomingPrompt("?pr=https://gitlab.com/foo/group/repo/-/merge_requests/3"),
    ).toMatchObject({
      ok: true,
      value: { pullRequest: { number: 3, repository: { path: "foo/group/repo" } } },
    });
  });
  it.each([
    "?prompt=\u202e",
    "?prompt=%ZZ",
    "?prompt=a&prompt=b",
    "?prompt=ok&agent=anything",
    "?prompt=yes&provider=one%0aadmin",
    "?pr=foo/bar/0",
    "?pr=foo/bar/4&repo=foo/baz",
    "?pr=https://github.com/foo/bar/-/merge_requests/3",
    "?repo=file:///secret&prompt=text",
    "?repo=https://user:pwd@github.com/foo/bar&prompt=test",
    "?repo=https://github.com/../bad&prompt=test",
    "?repo=https://gitlab.com/g/../secret&prompt=test",
    "?repo=me/name",
    "?prompt=%ef%bf%bd",
  ])("rejects an unsafe or ambiguous link %s", (search) => {
    expect(incomingPrompt(search).ok).toBe(false);
  });
  it("enforces the character limit before stripping hidden characters", () => {
    expect(incomingPrompt("?prompt=" + "a".repeat(8000)).ok).toBe(true);
    expect(incomingPrompt("?prompt=" + "a".repeat(8000) + "\u200e").ok).toBe(false);
  });
});
