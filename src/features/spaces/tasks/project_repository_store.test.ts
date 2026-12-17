import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { followProjectCheckouts, useProjectRepositoryStore } from "./project_repository_store";

const legacy = "misty:project-repo-checkouts:v1";
const project = { id: "p", space_id: "team" };
const me = { account: "me", profile: "work", spaceId: "team" };
const read = useProjectRepositoryStore.getState;
const verify = vi.fn<(account: string, path: string) => Promise<boolean>>();
let owner = me;
let binding: ReturnType<typeof followProjectCheckouts>;
beforeEach(() => {
  owner = me;
  verify.mockReset().mockResolvedValue(true);
  binding = followProjectCheckouts(() => owner, verify);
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
  expect(verify).not.toHaveBeenCalled();
});
it("recovers a legacy checkout only after this account's existing access is confirmed", async () => {
  localStorage.setItem(legacy, JSON.stringify({ p: "/work/p", q: "/other" }));
  read().restore("team", [{ ...project, space_id: "elsewhere" }]);
  expect(verify).not.toHaveBeenCalled();
  read().restore("team", [project]);
  expect(read().byProjectId).toEqual({});
  await vi.waitFor(() => expect(read().byProjectId).toEqual({ p: "/work/p" }));
  expect(verify).toHaveBeenCalledExactlyOnceWith("me", "/work/p");
  expect(JSON.parse(localStorage.getItem(legacy)!)).toEqual({ q: "/other" });
  read().clearCheckout("p");
  read().restore("team", [project]);
  expect(verify).toHaveBeenCalledTimes(1);
});
it("ignores late verification after an account switch without discarding the legacy record", async () => {
  localStorage.setItem(legacy, JSON.stringify({ p: "/work/p" }));
  let resolve!: (ok: boolean) => void;
  const check = new Promise<boolean>((done) => {
    resolve = done;
  });
  verify.mockReturnValueOnce(check);
  read().restore("team", [project]);
  owner = { ...me, account: "other" };
  binding.sync();
  resolve(true);
  await check;
  expect(read().byProjectId).toEqual({});
  expect(localStorage.getItem(legacy)).toContain("/work/p");
});
it("does not grant access, prompt, or drop a link when the host is unavailable", async () => {
  localStorage.setItem(legacy, JSON.stringify({ p: "/private" }));
  verify.mockRejectedValueOnce(new Error("host offline"));
  read().restore("team", [project]);
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(read().byProjectId).toEqual({});
  expect(localStorage.getItem(legacy)).toContain("/private");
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
it("never replaces a newer checkout from another window or the next account", () => {
  const key = 'misty:project-repo-checkouts:v2:["me","work","team"]';
  const claim = read().linkIfFree;
  localStorage.setItem(key, JSON.stringify({ p: "/other" }));
  expect(claim("p", "/late")).toBe(false);
  expect(claim("p", "/other")).toBe(true);
  expect(claim("new", "/new")).toBe(true);
  expect(read().byProjectId).toEqual({ p: "/other", new: "/new" });
  owner = { ...me, account: "other" };
  binding.sync();
  expect(claim("x", "/late")).toBe(false);
  expect(read().byProjectId).toEqual({});
});

it("keeps an unverified legacy path for its owner without relinking it after an explicit unlink", async () => {
  localStorage.setItem(legacy, JSON.stringify({ p: "/private" }));
  read().setCheckout("p", "/local");
  read().clearCheckout("p");
  binding.stop();
  binding = followProjectCheckouts(() => owner, verify);
  read().restore("team", [project]);
  expect(verify).not.toHaveBeenCalled();
  expect(read().byProjectId).toEqual({});
  owner = { ...me, account: "owner" };
  binding.sync();
  read().restore("team", [project]);
  await vi.waitFor(() => expect(read().byProjectId.p).toBe("/private"));
});

it("discards invalid paths before host verification and preserves Windows folders", () => {
  localStorage.setItem(legacy, JSON.stringify({ p: "/project/../private" }));
  read().restore("team", [project]);
  expect(verify).not.toHaveBeenCalled();
  read().setCheckout("p", "not-a-path");
  read().setCheckout("q", "C:\\workdir");
  read().setCheckout("r", "\\\\share\\repo");
  expect(read().byProjectId).toEqual({ q: "C:\\workdir", r: "\\\\share\\repo" });
});
