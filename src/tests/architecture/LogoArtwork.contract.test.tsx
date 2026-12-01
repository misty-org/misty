import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { ENGINE_IDS } from "@/features/engine-config/channels/engines";
import { PRESETS } from "@/features/engine-config/channels/provider_presets";
import { hasMark, markFor } from "@misty/ui";
import { repositoryRoot } from "./repository_policy";

describe("logo artwork", () => {
  it("gives every engine Misty can run its own mark", () => {
    const native = [
      ...readFileSync(resolve(repositoryRoot, "src-tauri/features/engines/mod.rs"), "utf8")
        .split("pub fn engine_by_id")[1]
        .split("\n}\n")[0]
        .matchAll(/"([a-z0-9-]+)" =>/g),
    ].map((match) => match[1]);
    const engines = new Set([...ENGINE_IDS, ...native]);
    const missing = [...engines].filter((id) => !hasMark(`engine:${id}`));
    expect(missing).toEqual([]);
  });

  it("names every provider preset with a mark Misty has", () => {
    const presets = Object.values(PRESETS).flatMap((list) => list ?? []);
    const unknown = presets
      .map((item) => item.mark)
      .filter((mark): mark is string => Boolean(mark) && !markFor(mark));
    expect(unknown).toEqual([]);
  });
});
