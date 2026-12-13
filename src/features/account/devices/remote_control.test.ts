import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  dispatchRealtimeExtra,
  setRealtimeSender,
} from "@/api/realtime/realtime_extras";
import {
  activeHostOf,
  computerDevicesOf,
  installRemoteControlRealtime,
  mainComputerOf,
  openHostStream,
  sendHostRequest,
  useHostsStore,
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

  it("opens multiplexed host streams in sequence order and closes cleanly", async () => {
    invokeMock.mockResolvedValue("signed.jws.proof");
    const sent: Record<string, unknown>[] = [];
    setRealtimeSender((payload) => {
      sent.push(JSON.parse(payload) as Record<string, unknown>);
      return true;
    });

    const received: unknown[] = [];
    const onClose = vi.fn();
    const opening = openHostStream<{ ok: boolean }, { n: number }>(
      "dev-c1",
      "host.subscribe",
      {},
      { onData: (ev) => received.push(ev), onClose },
    );
    await vi.waitFor(() => expect(sent.length).toBe(1));
    dispatchRealtimeExtra({
      type: "host.answer",
      request_id: sent[0].request_id,
      ok: true,
      result: { ok: true },
      stream_id: "str_0123456789abcdef",
    } as Record<string, unknown>);

    const handle = await opening;
    expect(handle.initial).toEqual({ ok: true });
    expect(handle.streamId).toBe("str_0123456789abcdef");

    dispatchRealtimeExtra({
      type: "host.stream",
      stream_id: "str_0123456789abcdef",
      seq: 2,
      data: { n: 2 },
    } as Record<string, unknown>);
    expect(received).toEqual([]);

    dispatchRealtimeExtra({
      type: "host.stream",
      stream_id: "str_0123456789abcdef",
      seq: 1,
      data: { n: 1 },
    } as Record<string, unknown>);
    expect(received).toEqual([{ n: 1 }, { n: 2 }]);

    handle.close();
    expect(sent[1]).toEqual({ type: "host.stream_close", stream_id: "str_0123456789abcdef" });
  });

  it("resolves activeHostOf using selected activeHostId before main", () => {
    const devices = [
      { id: "c1", name: "Studio", platform: "macos", online: true, remote_control: true, is_main: true },
      { id: "c2", name: "Mini", platform: "macos", online: true, remote_control: true, is_main: false },
    ];
    useHostsStore.setState({ devices, activeHostId: "c2", loaded: true });
    expect(activeHostOf(devices, useHostsStore.getState().activeHostId)?.id).toBe("c2");
    expect(activeHostOf(devices, "")?.id).toBe("c1");
  });
});
