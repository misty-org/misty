import { afterEach, expect, it, vi } from "vitest";
import { setRealtimeConnectionId } from "@/api/realtime/realtime_extras";
import { threadAPI } from "./thread_api";
import { claimQueued, sendThreadMessage } from "./thread_runner";

vi.mock("./host_realtime", () => ({ hostConnectionId: () => "background-host" }));

const place = {
  spaceId: "space",
  channelId: "channel",
  projectId: "project",
  agentId: "agent",
  threadId: "thread",
};
const entry = { id: "entry", client_nonce: "nonce", sender_user_id: "me", body: {} };

afterEach(() => {
  setRealtimeConnectionId("");
  vi.restoreAllMocks();
});

it("uses the desktop connection for chat even when the host is online", async () => {
  setRealtimeConnectionId("desktop");
  const send = vi.spyOn(threadAPI, "send").mockResolvedValue({ lease: false });
  await sendThreadMessage(place, place.agentId, "hello", { targetDeviceId: "mac" });
  expect(send.mock.calls[0]?.[3]).toMatchObject({
    connection_id: "desktop",
    target_device_id: "mac",
  });
});

it("does not silently send through the host when the desktop disconnects", async () => {
  const send = vi.spyOn(threadAPI, "send").mockResolvedValue({ lease: false });
  await expect(sendThreadMessage(place, place.agentId, "hello")).rejects.toThrow("isn't connected");
  expect(send).not.toHaveBeenCalled();
});

it("keeps targeted queue claims on the host and local claims on the desktop", async () => {
  setRealtimeConnectionId("desktop");
  const claim = vi.spyOn(threadAPI, "claim").mockResolvedValue({ lease: false });
  await claimQueued(place, place.agentId, entry, "local");
  await claimQueued(place, place.agentId, { ...entry, target_device_id: "mac" }, "remote");
  expect(claim.mock.calls.map((call) => call[4].connection_id)).toEqual([
    "desktop",
    "background-host",
  ]);
});
