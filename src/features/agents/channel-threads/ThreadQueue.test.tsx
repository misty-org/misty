import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { ThreadQueue } from "./ThreadQueue";
import type { OpenedQueueEntry } from "./thread_types";

vi.mock("@/features/account", () => ({
  useAccountAvatarUrl: () => "",
  useRemoteDevicesStore: (select: (state: unknown) => unknown) =>
    select({ devices: [{ id: "asleep", online: false, name: "Studio" }] }),
}));

function entry(id: string, sender = "me"): OpenedQueueEntry {
  return {
    row: {
      id,
      sender_user_id: sender,
      thread_id: "thread",
      position: 1,
      client_nonce: id,
      body: {},
      created_at: "",
      edited_at: null,
    },
    text: "Draft " + id,
  };
}
const props = {
  threadId: "thread",
  me: "me",
  nameOf: (id: string) => id,
  versionOf: () => undefined,
  onEdit: vi.fn(),
  onWithdraw: vi.fn(),
};
type Overrides = Partial<Parameters<typeof ThreadQueue>[0]>;
function view(queue: OpenedQueueEntry[], extra: Overrides = {}) {
  return (
    <TooltipProvider>
      <ThreadQueue {...props} queue={queue} {...extra} />
    </TooltipProvider>
  );
}
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

it("keeps three queued messages in view and expands without scheduling anything", () => {
  const queue = ["1", "2", "3", "4", "5"].map((id) => entry(id));
  const onRunHere = vi.fn();
  render(view(queue, { onRunHere }));
  expect(screen.getAllByRole("listitem")).toHaveLength(3);
  expect(screen.queryByText("Draft 4")).toBeNull();
  const show = screen.getByRole("button", { name: "Show 2 more" });
  expect(show.getAttribute("aria-controls")).toBe(screen.getByRole("list").id);
  fireEvent.click(show);
  expect(show.getAttribute("aria-expanded")).toBe("true");
  expect(screen.getAllByRole("listitem")).toHaveLength(5);
  expect(screen.getByText("Draft 5")).toBeTruthy();
  click("Show fewer");
  expect(screen.getAllByRole("listitem")).toHaveLength(3);
  expect(onRunHere).not.toHaveBeenCalled();
  expect(props.onWithdraw).not.toHaveBeenCalled();
  expect(props.onEdit).not.toHaveBeenCalled();
});

it("requires explicit desktop action to claim another person's first message", async () => {
  const other = entry("first", "Ben");
  other.row.target_device_id = "asleep";
  const { rerender } = render(view([other]));
  expect(screen.getByText("Waits for Studio to wake")).toBeTruthy();
  expect(screen.queryByRole("button")).toBeNull();
  const onRunHere = vi.fn().mockResolvedValue(undefined);
  rerender(view([other, entry("second", "Cam")], { onRunHere }));
  expect(onRunHere).not.toHaveBeenCalled();
  await act(async () => {
    click("Run it here");
  });
  expect(onRunHere).toHaveBeenCalledExactlyOnceWith(other);
  expect(props.onWithdraw).not.toHaveBeenCalled();
  expect(props.onEdit).not.toHaveBeenCalled();
});

it("keeps a stale draft available to copy but cannot save over a newer edit or a removed row", () => {
  const first = entry("1");
  const { rerender } = render(view([first]));
  click("Edit queued message");
  const input = screen.getByRole("textbox") as HTMLTextAreaElement;
  fireEvent.change(input, { target: { value: "Keep my draft" } });
  rerender(view([{ ...first, text: "Changed on my other computer" }]));
  expect(screen.getByText(/changed elsewhere/)).toBeTruthy();
  expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.keyDown(input, { key: "Enter", ctrlKey: true });
  rerender(view([]));
  expect(screen.getByText(/no longer in your queue/)).toBeTruthy();
  expect(input.value).toBe("Keep my draft");
  expect(props.onEdit).not.toHaveBeenCalled();
  rerender(view([first], { threadId: "other-thread" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.queryByText("Draft 1")).toBeNull();
});

it("ends the editor on an account change and never gives edit actions to a different sender", () => {
  const first = entry("first");
  const { rerender } = render(view([first]));
  click("Edit queued message");
  expect(screen.getByRole("dialog")).toBeTruthy();
  rerender(view([first], { me: "someone" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
});

it("keeps an oversize edit open for correction and blocks the keyboard shortcut", () => {
  render(view([entry("1")]));
  click("Edit queued message");
  const input = screen.getByRole("textbox");
  fireEvent.change(input, { target: { value: "é".repeat(33000) } });
  expect(screen.getByText(/over the 64 KiB limit/)).toBeTruthy();
  fireEvent.keyDown(input, { key: "Enter", ctrlKey: true });
  expect(props.onEdit).not.toHaveBeenCalled();
  fireEvent.change(input, { target: { value: "Shorter" } });
  expect(screen.queryByText(/over the 64 KiB limit/)).toBeNull();
  expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(false);
});

it("preserves multiline content and skips composition and repeat before saving once", async () => {
  const first = entry("first");
  props.onEdit.mockResolvedValue(undefined);
  render(view([first]));
  click("Edit queued message");
  const input = screen.getByRole("textbox");
  fireEvent.change(input, { target: { value: "First line\nSecond line" } });
  fireEvent.keyDown(input, { key: "Enter", ctrlKey: true, isComposing: true });
  fireEvent.keyDown(input, { key: "Enter", metaKey: true, repeat: true });
  expect(props.onEdit).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Enter", metaKey: true });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(props.onEdit).toHaveBeenCalledExactlyOnceWith(first, "First line\nSecond line");
});

it("blocks repeat withdrawals and allows unreadable entries to be withdrawn, never edited", async () => {
  const item = { ...entry("bad"), failed: true };
  let finish!: () => void;
  props.onWithdraw.mockReturnValue(
    new Promise<void>((resolve) => {
      finish = resolve;
    }),
  );
  render(view([item]));
  expect(
    (screen.getByRole("button", { name: "Edit queued message" }) as HTMLButtonElement).disabled,
  ).toBe(true);
  click("Withdraw queued message");
  click("Withdraw queued message");
  expect(props.onWithdraw).toHaveBeenCalledExactlyOnceWith(item);
  await act(async () => finish());
});

async function openActions(index: number) {
  const trigger = screen.getAllByRole("button", { name: "Queued message actions" })[index];
  fireEvent.keyDown(trigger, { key: "Enter" });
  await screen.findByRole("menu");
}

it("promotes a readable queued message and leaves sending to a separate action", async () => {
  const queue = ["1", "2", "3"].map((id) => entry(id));
  const onMove = vi.fn().mockResolvedValue(undefined);
  const onRunHere = vi.fn().mockResolvedValue(undefined);
  render(view(queue, { onMove, onRunHere }));
  await openActions(2);
  expect(screen.queryByRole("menuitem", { name: "Move down" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Move to front" }));
  await waitFor(() => expect(onMove).toHaveBeenCalledExactlyOnceWith(queue[2], queue[0]));
  expect(onRunHere).not.toHaveBeenCalled();
  await openActions(0);
  fireEvent.click(screen.getByRole("menuitem", { name: "Run it here" }));
  await waitFor(() => expect(onRunHere).toHaveBeenCalledExactlyOnceWith(queue[0]));
  expect(props.onWithdraw).not.toHaveBeenCalled();
});

it("expands when moving the last visible item down and never jumps across another sender", async () => {
  const queue = [entry("1", "other"), entry("2"), entry("3"), entry("4")];
  const onMove = vi.fn().mockResolvedValue(undefined);
  render(view(queue, { onMove }));
  await openActions(1);
  expect(screen.queryByRole("menuitem", { name: "Move to front" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Move down" }));
  await screen.findByText("Draft 4");
  expect(onMove).toHaveBeenCalledExactlyOnceWith(queue[2], queue[3]);
  await openActions(0);
  expect(screen.queryByRole("menuitem", { name: "Move up" })).toBeNull();
});

it("returns focus to the exact original edit button after reordering", async () => {
  const first = entry("first"),
    second = entry("second");
  const { rerender } = render(view([first, second]));
  const trigger = screen.getAllByRole("button", { name: "Edit queued message" })[1];
  fireEvent.click(trigger);
  rerender(view([second, first]));
  click("Cancel");
  await waitFor(() => expect(document.activeElement).toBe(trigger));
});

it("never sends keyboard focus to another account with a matching queue ID", async () => {
  const { rerender } = render(view([entry("first")]));
  click("Edit queued message");
  rerender(view([entry("first", "other")], { me: "other" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByRole("button", { name: "Edit queued message" })).not.toBe(
    document.activeElement,
  );
});

it("keeps timed prompts on their host and allows withdrawal without editing or claiming", async () => {
  const timed = entry("task");
  timed.row.body = { text: timed.text, workflow_timeout_ms: 60000 };
  const prepareEdit = vi.fn();
  const editLatest = { current: null } as {
    current: null | ((field: HTMLTextAreaElement) => boolean);
  };
  render(
    view([timed], {
      prepareEdit,
      latestIsCurrent: () => true,
      editLatest,
      onMove: vi.fn(),
      onRunHere: vi.fn(),
    }),
  );
  expect(screen.getByText("Stop after 1 minute")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Queued message actions" })).toBeNull();
  expect(editLatest.current?.(document.createElement("textarea"))).toBe(false);
  click("Edit queued message");
  expect(prepareEdit).not.toHaveBeenCalled();
  await act(async () => click("Withdraw queued message"));
  expect(props.onWithdraw).toHaveBeenCalledExactlyOnceWith(timed);
});

it("allows adjacent queue moves but never a promotion past a timed workflow", async () => {
  const timed = entry("step");
  timed.row.body = { workflow_timeout_ms: 300000 };
  const third = entry("3"),
    fourth = entry("4");
  const onMove = vi.fn().mockResolvedValue(undefined);
  render(view([entry("1"), timed, third, fourth], { onMove }));
  click("Show 1 more");
  expect(screen.getAllByRole("button", { name: "Queued message actions" })).toHaveLength(2);
  await openActions(1);
  expect(screen.queryByRole("menuitem", { name: "Move to front" })).toBeNull();
  fireEvent.click(screen.getByRole("menuitem", { name: "Move up" }));
  await waitFor(() => expect(onMove).toHaveBeenCalledExactlyOnceWith(fourth, third));
});
