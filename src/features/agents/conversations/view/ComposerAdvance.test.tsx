import { expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import {
  env,
  rows,
  place,
  channel,
  device,
  scope,
  sibling,
  draft,
  ack,
  mounted,
  key,
  confirm,
} from "./ComposerAdvance.testFixtures";
import {
  useChannelDevicesStore,
  channelHostingAPI,
} from "@/features/agents/channel-threads/channel_hosting";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
it("reviews the exact private reply and snapshots the next sidebar row before sending", async () => {
  useMistyDraftAttachments.setState({ replies: { [scope]: { text: "previous", mine: false } } });
  env.send.mockImplementationOnce(async (_place, _agent, _text, options) => {
    rows[1].updated_at = "0";
    return ack(options.nonce);
  });
  render(mounted());
  expect(key()).toBe(false);
  expect(await screen.findByText(/Then open “sibling”/)).toBeTruthy();
  expect(env.channels).not.toHaveBeenCalled();
  expect(env.send).not.toHaveBeenCalled();
  await confirm();
  await waitFor(() => expect(env.open).toHaveBeenCalledExactlyOnceWith("sibling"));
  expect(env.send).toHaveBeenCalledExactlyOnceWith(
    place,
    "agent",
    "> previous\n\nReview this",
    expect.objectContaining({ targetDeviceId: "mac", nonce: expect.stringMatching(/^msg_/) }),
  );
  expect(env.steer).not.toHaveBeenCalled();
  expect(env.normal).not.toHaveBeenCalled();
  expect(env.create).not.toHaveBeenCalled();
  expect(env.store.threadDrafts).toEqual({ [sibling]: "Keep this draft" });
  env.notification.mock.calls[0][0].action.onSelect();
  expect(env.open).toHaveBeenLastCalledWith("source");
  env.session++;
  env.notification.mock.calls[0][0].action.onSelect();
  expect(env.open).toHaveBeenCalledTimes(2);
});

it.each(["first", "first alternate", "new", "end"])(
  "sends once then opens a verified empty thread for %s",
  async (kind) => {
    if (kind.startsWith("first")) rows[1].last_seq = 0;
    if (kind === "end") rows[1].updated_at = "0";
    render(mounted());
    key({ altKey: kind === "new" || kind === "first alternate" });
    expect(
      await screen.findByRole("heading", {
        name: kind.startsWith("first") ? "Start in background" : "Send and start a new thread",
      }),
    ).toBeTruthy();
    expect(env.create).not.toHaveBeenCalled();
    const button = await screen.findByRole("button", { name: "Send and create thread" });
    fireEvent.click(button);
    fireEvent.click(button);
    await waitFor(() => expect(env.open).toHaveBeenCalledExactlyOnceWith("new"));
    expect(env.create).toHaveBeenCalledExactlyOnceWith(
      place,
      { open: false, title: "", members: ["me"] },
      expect.any(Function),
    );
    expect(env.send).toHaveBeenCalledTimes(1);
    expect(env.send.mock.invocationCallOrder[0]).toBeLessThan(
      env.create.mock.invocationCallOrder[0],
    );
  },
);

it.each([
  "session",
  "space",
  "computer",
  "prompt",
  "lease",
  "mode",
  "private",
  "agent",
  "browser",
  "file",
  "deleted",
  "hidden",
  "host",
])("drops a stale %s before sending", async (reason) => {
  const view = render(mounted());
  key();
  const button = await screen.findByRole("button", { name: "Send and switch" });
  switch (reason) {
    case "session":
      env.session++;
      break;
    case "space":
      env.space = "other";
      break;
    case "computer":
      vi.mocked(channelHostingAPI.devices).mockResolvedValue({
        engine_id: "codex",
        devices: [{ ...device, id: "remote" }],
      });
      break;
    case "prompt":
      draft("a new prompt");
      break;
    case "lease":
      rows[1].queued = 1;
      break;
    case "mode":
      view.rerender(mounted({ settings: "full-access" }));
      break;
    case "private":
      env.channels.mockResolvedValue({ conversations: [{ ...channel, audience: "space" }] });
      break;
    case "agent":
      env.agent = "claude";
      break;
    case "browser":
      env.browser = true;
      break;
    case "file":
      useMistyDraftAttachments.setState({ drafts: { source: [{} as never] } });
      break;
    case "deleted":
      rows.splice(0, 1);
      break;
    case "host":
      Object.assign(rows[1], { environment_revision: 1 });
      break;
    case "hidden":
      view.rerender(mounted({ shown: false }));
      break;
  }
  fireEvent.click(button);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(env.send).not.toHaveBeenCalled();
  expect(env.normal).not.toHaveBeenCalled();
  expect(env.open).not.toHaveBeenCalled();
  expect(env.store.threadDrafts[scope]).toBe(reason === "prompt" ? "a new prompt" : "Review this");
});

it.each(["unknown", "newer", "creation"])(
  "does not retry after a successful send and %s",
  async (reason) => {
    if (reason === "creation") env.create.mockRejectedValueOnce(new Error("denied"));
    env.send.mockImplementationOnce(async (_place, _agent, _text, options) => {
      if (reason === "newer") draft("newer");
      return ack(reason === "unknown" ? "other" : options.nonce);
    });
    render(mounted());
    key({ altKey: true });
    await confirm("Send and create thread");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(env.send).toHaveBeenCalledTimes(1);
    expect(env.store.threadDrafts[scope]).toBe(reason === "newer" ? "newer" : undefined);
    expect(env.open).not.toHaveBeenCalled();
  },
);

it("retains the draft and nonce for an explicit retry after a transport failure", async () => {
  env.send.mockRejectedValueOnce(Error("offline"));
  render(mounted());
  key();
  await confirm();
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(env.store.threadDrafts[scope]).toBe("Review this");
  expect(env.open).not.toHaveBeenCalled();
  key();
  await confirm();
  await waitFor(() => expect(env.open).toHaveBeenCalledTimes(1));
  expect(env.send.mock.calls[1][3].nonce).toBe(env.send.mock.calls[0][3].nonce);
});

it.each(["shared", "blocked", "secret", "remote"])(
  "never falls back to an ordinary send for %s",
  (reason) => {
    if (reason === "secret") draft("api_key=not-a-real-token");
    if (reason === "remote")
      useChannelDevicesStore.setState({ pickedByChannel: { channel: "remote" } });
    render(mounted({ shared: reason === "shared", enabled: reason !== "blocked" }));
    key();
    key({ altKey: true });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(env.normal).not.toHaveBeenCalled();
    expect(env.send).not.toHaveBeenCalled();
    expect(env.channels).not.toHaveBeenCalled();
  },
);
it("leaves ordinary send when Mod is required", () => {
  vi.spyOn(window.navigator, "platform", "get").mockReturnValue("MacIntel");
  render(mounted({ required: true }));
  key();
  expect(env.normal).toHaveBeenCalledTimes(1);
  key({ shiftKey: true });
  expect(screen.getByRole("dialog")).toBeTruthy();
});

it.each(["mac", "other", null])(
  "advances only for a queue acknowledgement pinned to this computer (%s)",
  async (id) => {
    env.send.mockImplementationOnce(async (_place, _agent, _text, options) => ({
      queued: { ...ack(options.nonce).message, target_device_id: id },
    }));
    render(mounted());
    key();
    await confirm();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(env.send).toHaveBeenCalledTimes(1);
    expect(env.open).toHaveBeenCalledTimes(id === "mac" ? 1 : 0);
    expect(env.store.threadDrafts[scope]).toBeUndefined();
  },
);
