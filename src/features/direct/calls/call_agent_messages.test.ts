import { expect, it } from "vitest";
import { readMessage } from "./call_agent_messages";

it("reads an agent saying it is here, with a known state", () => {
  expect(readMessage({ t: "here", id: "a1", name: "Scout", state: "thinking" })).toEqual({
    t: "here",
    id: "a1",
    name: "Scout",
    state: "thinking",
  });
});

it("reads an agent leaving", () => {
  expect(readMessage({ t: "left", id: "a1", name: "x" })).toEqual({ t: "left", id: "a1" });
});

it("cuts long ids and names", () => {
  const message = readMessage({
    t: "here",
    id: "i".repeat(300),
    name: "n".repeat(300),
    state: "working",
  });
  expect(message && message.id.length).toBe(120);
  expect(message?.t === "here" && message.name.length).toBe(80);
});

it("drops anything malformed", () => {
  expect(readMessage(null)).toBeNull();
  expect(readMessage("here")).toBeNull();
  expect(readMessage({ t: "here", name: "Scout", state: "working" })).toBeNull();
  expect(readMessage({ t: "here", id: "a", name: "Scout", state: "dancing" })).toBeNull();
  expect(readMessage({ t: "here", id: "a", name: 4, state: "working" })).toBeNull();
  expect(readMessage({ t: "wave", id: "a" })).toBeNull();
});
