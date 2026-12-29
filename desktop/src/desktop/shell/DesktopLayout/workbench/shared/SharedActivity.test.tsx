import { expect, it, vi } from "vitest";
import { memberLine, remoteName } from "./SharedActivity";
import { testMember, testTurn } from "./shared.test_fixtures";

vi.mock("./SharedFaces", () => ({ SharedFace: () => null }));
vi.mock("./shared_people", () => ({ byPresence: vi.fn(), useSpacePeople: vi.fn() }));

it("names a remote without how it is reached or who signs in to it", () => {
  expect(remoteName("https://example.org/team/shop.git")).toBe("example.org/team/shop");
  expect(remoteName("https://someone@example.org/team/shop.git")).toBe("example.org/team/shop");
  expect(remoteName("git@example.org:team/shop.git")).toBe("example.org:team/shop");
});

it("says what each person's computer is doing", () => {
  const running = testTurn("a", { state: "running" });
  expect(memberLine(testMember(), running)).toBe("Running on MacBook");
  expect(memberLine(testMember({ device_name: "" }), running)).toBe("Running");
  expect(memberLine(testMember({ user_id: "ben" }), running)).toBe("Online");
  expect(memberLine(testMember({ online: false }), undefined)).toBe("Offline");
  expect(memberLine(testMember({ ready: false }), undefined)).toBe("Still joining");
});
