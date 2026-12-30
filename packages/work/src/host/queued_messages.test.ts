import { expect, it, vi } from "vitest";
import {
  largestAttachment,
  listQueuedMessages,
  reorderQueuedMessages,
  sendQueuedMessage,
  uploadAttachment,
} from "./queued_messages";

const file = { id: "f1", name: "a.png", mime: "image/png", sha256: "abc" };

it("sends exactly what it signed, and names the files that go with it", async () => {
  const request = vi.fn().mockResolvedValue({});
  const sign = vi.fn().mockResolvedValue("proof");
  const id = await sendQueuedMessage(request, sign, {
    computerId: "mac",
    op: "conversation.message",
    args: { text: "Fix it", session: "s1", effort: undefined, attachments: [file] },
  });
  const signed = sign.mock.calls[0]![0];
  expect(signed).toMatchObject({
    requestId: id,
    targetDeviceId: "mac",
    op: "conversation.message",
  });
  expect(JSON.parse(signed.args)).toEqual({ session: "s1", text: "Fix it", attachments: [file] });
  const [path, init] = request.mock.calls[0]!;
  expect([path, init.method]).toEqual(["/me/queued-messages", "POST"]);
  expect(JSON.parse(init.body)).toEqual({
    id,
    target_device_id: "mac",
    op: "conversation.message",
    args: signed.args,
    proof: "proof",
    attachments: ["f1"],
  });
});

it("reads what waits, also a message it can't make sense of", async () => {
  const row = {
    id: "m1",
    session_id: "s1",
    target_device_id: "mac",
    from_device_id: "phone",
    op: "conversation.message",
    state: "refused",
    refusal: "No folder.",
    created_at: "2026-12-22T10:00:00Z",
  };
  const request = vi.fn().mockResolvedValue({
    messages: [
      { ...row, args: JSON.stringify({ session: "s1", text: "Fix it", attachments: [file] }) },
      { ...row, id: "m2", args: "{" },
    ],
  });
  const [first, second] = await listQueuedMessages(request, { session: "s1", computer: "mac" });
  expect(request).toHaveBeenCalledWith("/me/queued-messages?session_id=s1&device_id=mac");
  expect(first).toMatchObject({ text: "Fix it", refusal: "No folder.", attachments: [file] });
  expect(second).toMatchObject({ id: "m2", text: "", attachments: [], interrupts: false });
});

it("changes the order of one conversation's messages", async () => {
  const request = vi.fn().mockResolvedValue({});
  await reorderQueuedMessages(request, "s1", ["b", "a"]);
  expect(request).toHaveBeenCalledWith("/me/queued-messages/order", {
    method: "PUT",
    body: JSON.stringify({ session_id: "s1", ids: ["b", "a"] }),
  });
});

it("sends a file ahead of its message, unless it is empty or too large", async () => {
  const request = vi.fn().mockResolvedValue({});
  const picture = { name: "a.png", mime: "image/png", sha256: "abc", bytes: new Uint8Array([1]) };
  const sent = await uploadAttachment(request, picture);
  expect(sent).toEqual({ id: sent.id, name: "a.png", mime: "image/png", sha256: "abc" });
  const [path, init] = request.mock.calls[0]!;
  expect([path, init.method]).toEqual([`/me/queued-attachments/${sent.id}`, "PUT"]);
  expect(init.body).toBe(picture.bytes);

  await expect(uploadAttachment(request, { ...picture, bytes: new Uint8Array() })).rejects.toThrow(
    "a.png is empty.",
  );
  const large = { ...picture, bytes: new Uint8Array(largestAttachment + 1) };
  await expect(uploadAttachment(request, large)).rejects.toThrow("a.png is larger than 64 MiB.");
  expect(request).toHaveBeenCalledTimes(1);
});
