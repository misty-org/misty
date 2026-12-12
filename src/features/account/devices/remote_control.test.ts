import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  dispatchRealtimeExtra,
  setRealtimeSender,
} from "@/api/realtime/realtime_extras";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  mainComputerOf,
  sendHostRequest,
  useRemoteDevicesStore,
} from "./remote_control";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: () => "https://api.misty.test/v1",
}));

describe("remote_control", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    useRemoteDevicesStore.getState().reset();
    setRealtimeSender(null);
  });

  it("sorts computers with main first and online before asleep", () => {
    const devices = [
      { id: "p1", name: "iPhone", platform: "ios", online: true, remote_control: false, is_main: false },
      { id: "c2", name: "Mini", platform: "macos", online: false, remote_control: true, is_main: false },
      { id: "c1", name: "Studio", platform: "macos", online: true, remote_control: true, is_main: true },
      { id: "c3", name: "Work", platform: "windows", online: true, remote_control: true, is_main: false },
    ];
    const computers = computerDevicesOf(devices);
    expect(computers.map((d) => d.id)).toEqual(["c1", "c3", "c2"]);
    expect(mainComputerOf(devices)?.id).toBe("c1");
  });

  it("updates presence and main computer from realtime events", () => {
    installRemoteControlRealtime();
    useRemoteDevicesStore.setState({
      loaded: true,
      devices: [
        { id: "c1", name: "Studio", platform: "macos", online: false, remote_control: false, is_main: true },
        { id: "c2", name: "Mini", platform: "macos", online: false, remote_control: true, is_main: false },
      ],
    });
    dispatchRealtimeExtra({
      type: "device.presence",
      device_id: "c1",
      online: true,
      remote_control: true,
    } as Record<string, unknown>);
    expect(useRemoteDevicesStore.getState().devices.find((d) => d.id === "c1")).toMatchObject({
      online: true,
      remote_control: true,
    });
    dispatchRealtimeExtra({ type: "device.main", device_id: "c2" } as Record<string, unknown>);
    expect(mainComputerOf(useRemoteDevicesStore.getState().devices)?.id).toBe("c2");
  });

  it("signs host.request proofs and resolves host.answer", async () => {
    invokeMock.mockResolvedValue("signed.jws.proof");
    const sent: Record<string, unknown>[] = [];
    setRealtimeSender((payload) => {
      sent.push(JSON.parse(payload) as Record<string, unknown>);
      return true;
    });
    const promise = sendHostRequest<{ running: number }>("dev-c1", "status.get", {});
    await vi.waitFor(() => expect(sent.length).toBe(1));
    expect(sent[0]).toMatchObject({
      type: "host.request",
      target_device_id: "dev-c1",
      op: "status.get",
      proof: "signed.jws.proof",
    });
    dispatchRealtimeExtra({
      type: "host.answer",
      request_id: sent[0].request_id,
      ok: true,
      result: { running: 2 },
    } as Record<string, unknown>);
    await expect(promise).resolves.toEqual({ running: 2 });
  });

  it("surfaces host.unavailable with plain words", async () => {
    invokeMock.mockResolvedValue("signed.jws.proof");
    const sent: Record<string, unknown>[] = [];
    setRealtimeSender((payload) => {
      sent.push(JSON.parse(payload) as Record<string, unknown>);
      return true;
    });
    const promise = sendHostRequest("dev-c1", "status.get", {});
    await vi.waitFor(() => expect(sent.length).toBe(1));
    dispatchRealtimeExtra({
      type: "host.unavailable",
      request_id: sent[0].request_id,
      reason: "asleep",
    } as Record<string, unknown>);
    await expect(promise).rejects.toThrow("That computer is asleep.");
  });
});
