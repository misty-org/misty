import { describe, it, beforeEach, expect, vi } from "vitest";
import { refreshDirectory, resetDirectory, useDirectory } from "./social_directory";

const api = vi.hoisted(() => ({ friends: vi.fn(), dms: vi.fn() }));
vi.mock("./social_api", () => ({ socialAPI: api }));
const friends = { friends: [], incoming: [], outgoing: [] };
const room = { id: "private", members: [{ user_id: "other" }], read_seq: 2, last_seq: 3 };
describe("messages in the active account", () => {
  beforeEach(() => {
    resetDirectory("me");
    api.friends.mockResolvedValue(friends);
    api.dms.mockResolvedValue({ conversations: [room] });
  });
  it("drops revoked conversations when membership changes", async () => {
    await refreshDirectory();
    expect(useDirectory.getState().conversations).toEqual([room]);
    api.dms.mockResolvedValueOnce({ conversations: [] });
    await refreshDirectory();
    expect(useDirectory.getState().conversations).toEqual([]);
  });
  it("never publishes a partial directory from an older server", async () => {
    await refreshDirectory();
    api.friends.mockResolvedValueOnce({});
    await refreshDirectory();
    expect(useDirectory.getState()).toMatchObject({
      error: true,
      friends: undefined,
      conversations: undefined,
    });
  });
  it("rejects a late response even when the underlying client cannot abort", async () => {
    let finish: (value: unknown) => void = () => undefined;
    api.dms.mockReturnValueOnce(
      new Promise((done) => {
        finish = done;
      }),
    );
    const request = refreshDirectory();
    resetDirectory("next-account");
    finish({ conversations: [room] });
    await request;
    expect(useDirectory.getState()).toEqual({ owner: "next-account", revision: 0 });
  });
});
