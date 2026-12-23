import { expect, test } from "vitest";
import { folderOn, hostOf, parseRemoteFolder, pathOf } from "./remote_folder";

test("an address holds the computer and the path, whatever is in either", () => {
  for (const [host, path] of [
    ["device:dev_1", "/work/my site"],
    ["ssh:me@box:2222", "/srv/a:b"],
    ["ssh:büild box", "C:\\work"],
  ]) {
    const address = folderOn(host, path!);
    expect([hostOf(address), pathOf(address)]).toEqual([host, path]);
    expect(address.startsWith("/")).toBe(false);
  }
});

test("a folder here is no address, and moving one back gives its path", () => {
  for (const path of ["/work/site", "C:\\work", "ssh:box", "ssh:box:relative", "device::/x"])
    expect(parseRemoteFolder(path)).toBeUndefined();
  expect(folderOn("local", folderOn("ssh:box", "/work"))).toBe("/work");
  expect(folderOn("ssh:other", folderOn("ssh:box", "/work"))).toBe("ssh:other:/work");
});
