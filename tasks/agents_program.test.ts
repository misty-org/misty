import assert from "node:assert/strict";
import test from "node:test";
import { agentsBuilds } from "./agents_program.ts";

test("a universal Mac build makes misty-agents for both kinds of Mac", () => {
  const builds = agentsBuilds(["build", "--target", "universal-apple-darwin"]);
  assert.equal(builds.release, true);
  assert.deepEqual(builds.targets, ["aarch64-apple-darwin", "x86_64-apple-darwin"]);
  assert.equal(builds.bundle, "universal-apple-darwin");
});

test("dev builds misty-agents for this computer without optimizing", () => {
  const builds = agentsBuilds(["dev"]);
  assert.equal(builds.release, false);
  assert.equal(builds.targets.length, 1);
});
