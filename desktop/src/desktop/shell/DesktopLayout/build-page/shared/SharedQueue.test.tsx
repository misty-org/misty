import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ComponentProps } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { testMember, testTurn, testWorkspace } from "./shared.test_fixtures";
import { SharedQueue } from "./SharedQueue";

const server = vi.hoisted(() => ({ order: vi.fn(), cancel: vi.fn() }));
vi.mock("./shared_api", () => ({ sharedWorkspacesAPI: server }));
const store = vi.hoisted(() => ({ order: vi.fn(), load: vi.fn() }));
vi.mock("./shared_store", () => ({ keepQueueOrder: store.order, loadSharedQueue: store.load }));
vi.mock("./shared_people", () => ({
  useSpacePeople: () => ({ nameOf: (id: string) => (id === "ana" ? "Ana" : "Ben") }),
}));
vi.mock("./SharedFaces", () => ({ SharedFace: () => null }));

const ben = testMember({ user_id: "ben", device_id: "desk", device_name: "Desk" });
const queue = [
  testTurn("r", { state: "running", user_id: "ben", device_id: "desk", text: "Fix\nthe login" }),
  testTurn("a"),
  testTurn("b", { user_id: "ben", device_id: "desk" }),
];
const onShowChat = vi.fn();
const show = (over: Partial<ComponentProps<typeof SharedQueue>> = {}) =>
  render(
    <SharedQueue
      workspace={testWorkspace({ members: [testMember(), ben] })}
      queue={queue}
      userId="ana"
      deviceId="mac"
      waitingForMe={false}
      chatId="chat"
      onShowChat={onShowChat}
      {...over}
    />,
  );

beforeEach(() => {
  for (const call of [server.order, server.cancel, store.load])
    call.mockReset().mockResolvedValue(undefined);
  store.order.mockReset();
  onShowChat.mockReset();
});
afterEach(cleanup);

it("says whose computer runs, and what waits in which order", () => {
  show();
  expect(screen.getByText("Running on Ben’s Desk")).toBeTruthy();
  expect(screen.getByText("Fix the login")).toBeTruthy();
  const waiting = screen.getAllByRole("listitem");
  expect(waiting.map((row) => row.textContent)).toEqual([
    expect.stringMatching(/You.*Do a/),
    expect.stringMatching(/Ben.*Do b/),
  ]);
  expect(screen.queryByRole("button", { name: "Show chat" })).toBeNull();
});

it("lets anyone who is ready reorder it, from the menu and with the keyboard", async () => {
  show();
  const last = within(screen.getAllByRole("listitem")[1]!);
  const menu = last.getByRole("button", { name: "Queued message actions" });
  fireEvent.keyDown(menu, { key: "ArrowUp", altKey: true, shiftKey: true });
  expect(store.order).toHaveBeenLastCalledWith("w", ["b", "a"]);
  expect(server.order).toHaveBeenLastCalledWith("s", "w", ["b", "a"]);

  fireEvent.pointerDown(menu, { button: 0, pointerType: "mouse" });
  expect(await screen.findByRole("menuitem", { name: "Move up" })).toBeTruthy();
  expect(screen.queryByRole("menuitem", { name: "Move down" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Move up" }));
  expect(server.order).toHaveBeenCalledTimes(2);
});

it("stops the run and takes out a message of anyone", async () => {
  show();
  fireEvent.click(screen.getByRole("button", { name: "Stop run" }));
  expect(server.cancel).toHaveBeenLastCalledWith("s", "w", "r");
  fireEvent.click(screen.getAllByRole("button", { name: "Take out of the queue" })[1]!);
  expect(server.cancel).toHaveBeenLastCalledWith("s", "w", "b");
  await waitFor(() => expect(store.load).toHaveBeenCalledTimes(2));
});

it("reads the queue again when a new order isn't taken", async () => {
  server.order.mockRejectedValue(new Error("The queue changed."));
  show();
  const first = within(screen.getAllByRole("listitem")[0]!);
  fireEvent.keyDown(first.getByRole("button", { name: "Queued message actions" }), {
    key: "ArrowDown",
    altKey: true,
    shiftKey: true,
  });
  await waitFor(() => expect(store.load).toHaveBeenCalledExactlyOnceWith("s", "w"));
});

it("can only be read by someone who hasn't finished joining", () => {
  show({ workspace: testWorkspace({ members: [testMember({ ready: false }), ben] }) });
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
  expect(screen.queryByRole("button")).toBeNull();
});

it("points this person at their own run when it waits in another chat", () => {
  const run = testTurn("r", { state: "running", chat_id: "other" });
  show({ queue: [run], waitingForMe: true });
  expect(screen.getByText("Waiting for you")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Show chat" }));
  expect(onShowChat).toHaveBeenCalledExactlyOnceWith("other");
});
