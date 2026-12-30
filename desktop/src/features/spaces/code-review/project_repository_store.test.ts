import { afterEach, beforeEach, expect, it } from "vitest";
import { followProjectCheckouts, useProjectRepositoryStore } from "./project_repository_store";

const me = { account: "me", profile: "work", spaceId: "team" };
const read = useProjectRepositoryStore.getState;
let owner = me;
let binding: ReturnType<typeof followProjectCheckouts>;
beforeEach(() => {
  owner = me;
  binding = followProjectCheckouts(() => owner);
});
afterEach(() => {
  binding.stop();
  localStorage.clear();
});
it("remembers the same folder across modes without exposing it to another Space, profile or account", () => {
  expect(read().owns(me.account, me.spaceId, me.profile)).toBe(true);
  expect(read().owns(me.account, me.spaceId, "personal")).toBe(false);
  read().setCheckout("p", "/repo with spaces ");
  const pick = read().setCheckout;
  binding.sync();
  expect(read().byProjectId.p).toBe("/repo with spaces ");
  for (const choice of [{ account: "other" }, { profile: "personal" }, { spaceId: "other" }]) {
    owner = { ...me, ...choice };
    binding.sync();
    expect(read().byProjectId).toEqual({});
    pick("p", "/late");
    expect(read().byProjectId).toEqual({});
    read().setCheckout("p", "/other");
  }
  owner = me;
  binding.sync();
  expect(read().byProjectId.p).toBe("/repo with spaces ");
});
it("merges links from another window before the storage event arrives", () => {
  const key = 'misty:project-repo-checkouts:v2:["me","work","team"]';
  localStorage.setItem(key, JSON.stringify({ other: "/other" }));
  read().setCheckout("p", "/work");
  expect(read().byProjectId).toEqual({ other: "/other", p: "/work" });
  localStorage.setItem(key, JSON.stringify({ other: "/updated", p: "/work" }));
  read().clearCheckout("p");
  expect(read().byProjectId).toEqual({ other: "/updated" });
});

it("discards invalid paths and preserves Windows folders", () => {
  read().setCheckout("p", "not-a-path");
  read().setCheckout("p", "/project/../private");
  read().setCheckout("q", "C:\\workdir");
  read().setCheckout("r", "\\\\share\\repo");
  expect(read().byProjectId).toEqual({ q: "C:\\workdir", r: "\\\\share\\repo" });
});
