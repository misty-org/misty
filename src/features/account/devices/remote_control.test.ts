import { hostAttachTerminal } from "./host_transport";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  dispatchRealtimeExtra,
  setRealtimeConnectionId,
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
      {
        id: "p1",
        name: "iPhone",
        platform: "ios",
        online: true,
        remote_control: false,
        is_main: false,
      },
      {
        id: "c2",
        name: "Mini",
        platform: "macos",
        online: false,
        remote_control: true,
        is_main: false,
      },
      {
        id: "c1",
        name: "Studio",
        platform: "macos",
        online: true,
        remote_control: true,
        is_main: true,
      },
      {
        id: "c3",
        name: "Work",
        platform: "windows",
        online: true,
        remote_control: true,
        is_main: false,
      },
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
        {
          id: "c1",
          name: "Studio",
          platform: "macos",
          online: false,
          remote_control: false,
          is_main: true,
        },
        {
          id: "c2",
          name: "Mini",
          platform: "macos",
          online: false,
          remote_control: true,
          is_main: false,
        },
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
    await expect(promise).rejects.toThrow("That device is asleep.");
  });

  it("receives an immediate replay and discards stale viewer handles across reconnects", async () => {
    invokeMock.mockResolvedValue("proof");
    const send = vi.fn((payload: string) => {
      const request = JSON.parse(payload);
      if (request.type !== "host.request") return true;
      const answer = {
        type: "host.answer",
        ok: true,
        request_id: request.request_id,
        stream_id: "s",
        result: {},
      };
      const first = { type: "host.stream", stream_id: "s", seq: 1, data: "first" };
      dispatchRealtimeExtra(answer);
      dispatchRealtimeExtra(first);
      return true;
    });
    setRealtimeSender(send);
    setRealtimeConnectionId("first");
    const onData = vi.fn();
    const onClose = vi.fn();
    const attach = () => hostAttachTerminal("mac", "t", { onData, onClose });
    const first = await attach();
    expect(onData).toHaveBeenCalledExactlyOnceWith("first");
    setRealtimeSender(null);
    expect(onClose).toHaveBeenCalledExactlyOnceWith("disconnected");
    setRealtimeSender(send);
    setRealtimeConnectionId("next");
    const next = await attach();
    first.close();
    const output = { type: "host.stream", stream_id: "s", seq: 2, data: "live" };
    dispatchRealtimeExtra(output);
    expect(onData).toHaveBeenLastCalledWith("live");
    next.close();
    expect(send).toHaveBeenCalledTimes(3);
  });

  it("does not send old terminal input signed while the socket was being replaced", async () => {
    const send = vi.fn(() => true);
    setRealtimeSender(send);
    setRealtimeConnectionId("original");
    let signed!: (value: string) => void;
    invokeMock.mockImplementationOnce(
      () =>
        new Promise<string>((resolve) => {
          signed = resolve;
        }),
    );
    const pending = sendHostRequest("mac", "terminal.input", { data: "a", id: "t" });
    setRealtimeSender(null);
    setRealtimeSender(send);
    setRealtimeConnectionId("replacement");
    signed("proof");
    await expect(pending).rejects.toThrow("connection changed");
    expect(send).not.toHaveBeenCalled();
  });

  it("includes snapshot chunk support in the signed proof only when the viewer opts in", async () => {
    invokeMock.mockResolvedValue("proof");
    const sent: Record<string, unknown>[] = [];
    setRealtimeSender((payload) => {
      const frame = JSON.parse(payload);
      if (frame.type === "host.request") {
        sent.push(frame);
        const response = {
          type: "host.answer",
          request_id: frame.request_id,
          ok: true,
          result: { id: "t" },
          stream_id: "str_0123456789abcdef",
        };
        dispatchRealtimeExtra(response);
      }
      return true;
    });
    for (const [options, args] of [
      [undefined, { id: "t" }],
      [0, { id: "t", since_seq: 0 }],
      [{ snapshotChunks: true }, { id: "t", snapshot_chunks: true }],
    ] as const) {
      const handle = await hostAttachTerminal("dev-c1", "t", { onData: vi.fn() }, options);
      expect(sent.at(-1)).toMatchObject({ op: "terminal.attach", args });
      expect(invokeMock).toHaveBeenLastCalledWith(
        "auth_host_proof",
        expect.objectContaining({ args: JSON.stringify(args) }),
      );
      handle.close();
    }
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

  it("closes a stream whose first frame never arrives without replaying later bytes", async () => {
    invokeMock.mockResolvedValue("proof");
    const sent: Record<string, unknown>[] = [];
    setRealtimeSender((payload) => {
      sent.push(JSON.parse(payload));
      return true;
    });
    const onClose = vi.fn();
    const onData = vi.fn();
    const opening = hostAttachTerminal("mac", "t", { onData, onClose }, { snapshotChunks: true });
    await vi.waitFor(() => expect(sent).toHaveLength(1));
    const answer = {
      type: "host.answer",
      request_id: sent[0].request_id,
      ok: true,
      stream_id: "gap",
      result: {},
    };
    dispatchRealtimeExtra(answer);
    const handle = await opening;
    vi.useFakeTimers();
    try {
      const frame = { type: "host.stream", stream_id: "gap", seq: 2, data: { event: "snapshot" } };
      dispatchRealtimeExtra(frame);
      vi.advanceTimersByTime(16_000);
      dispatchRealtimeExtra({ ...frame, seq: 1 } as Record<string, unknown>);
      handle.close();
      expect(onClose).toHaveBeenCalledExactlyOnceWith("sequence_gap");
      expect(onData).not.toHaveBeenCalled();
      expect(sent).toHaveLength(2);
      expect(sent[1]).toEqual({ type: "host.stream_close", stream_id: "gap" });
    } finally {
      vi.useRealTimers();
    }
  });

  it("resolves activeHostOf using selected activeHostId before main", () => {
    const devices = [
      {
        id: "c1",
        name: "Studio",
        platform: "macos",
        online: true,
        remote_control: true,
        is_main: true,
      },
      {
        id: "c2",
        name: "Mini",
        platform: "macos",
        online: true,
        remote_control: true,
        is_main: false,
      },
    ];
    useHostsStore.setState({ devices, activeHostId: "c2", loaded: true });
    expect(activeHostOf(devices, useHostsStore.getState().activeHostId)?.id).toBe("c2");
    expect(activeHostOf(devices, "")?.id).toBe("c1");
  });
});
