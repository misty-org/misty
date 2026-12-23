import { expect, it } from "vitest";
import { whereToRun } from "./run_on_device";

const mini = { id: "mini", online: true };
const book = { id: "book", online: true };
const tower = { id: "tower", online: false };
const shop = { id: "shop", computerId: "book" };
const api = { id: "api", computerId: "book" };
const infra = { id: "infra", computerId: "tower" };

it("starts on an awake device that has a workspace", () => {
  expect(whereToRun([tower, mini, book], [infra, shop, api], {})).toEqual({
    device: book,
    workspaces: [shop, api],
    workspace: shop,
  });
});

it("keeps to the device that was picked, asleep or empty", () => {
  const all = [shop, api, infra];
  expect(whereToRun([mini, book, tower], all, { device: "tower" }).workspace).toBe(infra);
  expect(whereToRun([mini, book, tower], all, { device: "mini" }).workspace).toBeUndefined();
});

it("never keeps a workspace of another device", () => {
  const { workspace } = whereToRun([book, tower], [shop, infra], {
    device: "tower",
    workspace: "shop",
  });
  expect(workspace).toBe(infra);
});

it("has nowhere to run without a device", () => {
  expect(whereToRun([], [shop], {})).toEqual({
    device: undefined,
    workspaces: [],
    workspace: undefined,
  });
});
