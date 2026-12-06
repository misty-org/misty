import { describe, expect, it } from "vitest";
import {
  artifactKind,
  artifactVersionsText,
  formatArtifactBytes,
  formatArtifactDate,
} from "./artifact_kinds";
import { spaceArtifactsPath } from "./artifacts_route";

describe("artifactKind", () => {
  it.each([
    ["image/png", "shot.png", "image"],
    ["VIDEO/mp4", "clip.mp4", "video"],
    ["audio/mpeg", "song.mp3", "audio"],
    ["application/pdf", "report.pdf", "pdf"],
    ["application/octet-stream", "notes.md", "text"],
    ["application/octet-stream", "config.YAML", "data"],
    ["application/octet-stream", "table.xlsx", "sheet"],
    ["application/octet-stream", "bundle.tar", "archive"],
    ["application/json", "payload", "data"],
    ["text/csv", "rows", "sheet"],
    ["text/html", "page", "text"],
    ["application/octet-stream", "blob", "other"],
    ["application/octet-stream", ".hidden", "other"],
    ["application/octet-stream", "trailing.", "other"],
  ])("reads %s named %s as %s", (mime, name, kind) => {
    expect(artifactKind({ mime, name })).toBe(kind);
  });
});

describe("formatArtifactBytes", () => {
  it.each([
    [0, "0 B"],
    [-5, "0 B"],
    [Number.NaN, "0 B"],
    [512, "512 B"],
    [1_500, "1.5 KB"],
    [2_500_000, "2.5 MB"],
    [1_200_000_000, "1.2 GB"],
    [12_000_000_000, "12 GB"],
  ])("writes %s bytes as %s", (value, text) => {
    expect(formatArtifactBytes(value)).toBe(text);
  });
});

describe("dates, counts and paths", () => {
  it("leaves a date it can't read empty and formats one it can", () => {
    expect(formatArtifactDate("not a date")).toBe("");
    expect(formatArtifactDate("2026-11-01T10:30:00Z")).toMatch(/2026/);
  });

  it("counts versions in words", () => {
    expect(artifactVersionsText(1)).toBe("1 version");
    expect(artifactVersionsText(3)).toBe("3 versions");
  });

  it("builds the artifacts page's address, with the artifact to open", () => {
    expect(spaceArtifactsPath("s 1")).toBe("/spaces/s%201/artifacts");
    expect(spaceArtifactsPath("s1", "a/b")).toBe("/spaces/s1/artifacts?artifact=a%2Fb");
  });
});
