import assert from "node:assert/strict";
import test from "node:test";
import { agentsBuilds, cargoArgs, zigFor } from "./agents_program.ts";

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

test("misty-agents is its own package, so the app never needs Zig", () => {
  const args = cargoArgs("aarch64-apple-darwin", true, true);
  assert.deepEqual(args.slice(-7), [
    "-p",
    "agents",
    "--bin",
    "misty-agents",
    "--release",
    "--target",
    "aarch64-apple-darwin",
  ]);
  assert.ok(!args.includes("--features"));
  assert.ok(!cargoArgs("aarch64-apple-darwin", false, false).includes("--release"));
});

test("the build finds Zig 0.16 from ZIG, else from Homebrew's keg-only formula", () => {
  assert.equal(
    zigFor({ ZIG: "/opt/zig" }, () => "/never"),
    "/opt/zig",
  );
  assert.equal(
    zigFor({}, () => undefined),
    undefined,
  );
  assert.equal(
    zigFor({}, () => "/nowhere/zig@0.16"),
    undefined,
  );
});
