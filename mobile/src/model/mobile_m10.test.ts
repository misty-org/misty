import {
  DOMAIN_AUTOMATION_SCRIPT,
  DOMAIN_BOT_APPROVAL,
  DOMAIN_BOT_CARD,
  DOMAIN_DEVICE_CONFIRM,
  DOMAIN_DEVICE_REVOKE,
  automationScriptSignPayload,
  botApprovalSignPayload,
  botCardSignPayload,
  computeAutomationScriptSha256,
  deviceConfirmSignPayload,
  deviceRevokeSignPayload,
} from "@misty/work/devices/signed_records";
import { callAPI } from "@misty/work/calls/call_api";
import { File, Paths } from "expo-file-system";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  request: vi.fn(),
  hostProof: vi.fn(),
  pollEvents: vi.fn(),
  authenticateUserPresence: vi.fn(),
  signRecordWithPresence: vi.fn(),
  deviceIdentity: vi.fn(),
  deviceKeys: vi.fn(),
  accountState: {
    server: "https://api.misty.test",
    account: { id: "user_1" } as { id: string } | undefined,
    stop: undefined as string | undefined,
  },
  accountSubscribers: new Set<(state: Record<string, unknown>, prev: Record<string, unknown>) => void>(),
}));

vi.mock("react-native", () => ({
  Platform: { OS: "ios" },
  AppState: { currentState: "active", addEventListener: () => ({ remove: () => undefined }) },
}));
vi.mock("expo-file-system", () => import("../places/tests/phone_files"));
vi.mock("../calls/call_sounds", () => ({ playCallSound: () => undefined }));
vi.mock("../../modules/session", () => ({
  DOMAIN_DEVICE_CONFIRM: "misty.device.confirm.v1",
  DOMAIN_DEVICE_REVOKE: "misty.device.revoke.v1",
  DOMAIN_BOT_CARD: "misty.bot.card.v1",
  DOMAIN_AUTOMATION_SCRIPT: "misty.bot.automation.script.v1",
  DOMAIN_APPROVAL_ANSWER: "misty.bot.approval.v1",
  hasEngine: true,
  NoAnswer: class NoAnswer extends Error {
    constructor(readonly why: string, detail?: string) {
      super(detail || why);
    }
  },
  request: mocks.request,
  hostProof: mocks.hostProof,
  pollEvents: mocks.pollEvents,
  authenticateUserPresence: mocks.authenticateUserPresence,
  signRecordWithPresence: mocks.signRecordWithPresence,
  deviceIdentity: mocks.deviceIdentity,
  deviceKeys: mocks.deviceKeys,
}));

vi.mock("./account_store", () => ({
  useAccount: {
    getState: () => mocks.accountState,
    setState: (patch: Record<string, unknown>) => {
      const prev = { ...mocks.accountState };
      Object.assign(mocks.accountState, patch);
      for (const listener of mocks.accountSubscribers) listener(mocks.accountState, prev);
    },
    subscribe: (listener: (state: Record<string, unknown>, prev: Record<string, unknown>) => void) => {
      mocks.accountSubscribers.add(listener);
      return () => mocks.accountSubscribers.delete(listener);
    },
  },
}));

vi.mock("./servers", () => ({
  apiOf: (serverUrl: string) => `${serverUrl}/v1`,
}));

vi.mock("./kept", () => ({
  keptOnPhone: () => undefined,
}));

import { emptyBotCardSpec, useBots } from "./bot_store";
import { useCalendar } from "./calendar_store";
import { useVoicePresence, watchVoicePresence } from "./call_store";
import { blake3Hex, sha256Hex, sha256HexSync } from "./crypto_hash";
import { useDeviceTrust } from "./device_trust_store";
import { useLibrary } from "./library_store";
import { useMemory } from "./memory_store";
import { phoneHostTransport, startLive, useLive } from "./live";
import { server, ServerError } from "./server";
import { fileTransferCarrier } from "../places/transfer_carrier";

class FakeWebSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  static instances: FakeWebSocket[] = [];

  readyState = FakeWebSocket.CONNECTING;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  onclose: (() => void) | null = null;

  constructor(readonly url: string) {
    FakeWebSocket.instances.push(this);
  }

  open() {
    this.readyState = FakeWebSocket.OPEN;
    this.onopen?.();
  }

  send(raw: string) {
    this.sent.push(JSON.parse(raw) as Record<string, unknown>);
  }

  emit(payload: Record<string, unknown>) {
    this.onmessage?.({ data: JSON.stringify(payload) });
  }

  close() {
    if (this.readyState === FakeWebSocket.CLOSED) return;
    this.readyState = FakeWebSocket.CLOSED;
    this.onclose?.();
  }
}

const ok = (body: unknown, status = 200) => ({
  status,
  body,
  retryAfter: null,
  ended: false,
});

describe("M10 authenticated mobile server, unified signing, streaming, library, calls, files, calendar", () => {
  const originalWebSocket = globalThis.WebSocket;
  let stopLive: (() => void) | undefined;
  const originalFetch = globalThis.fetch;

  beforeEach(() => {
    Paths.cache.create({ intermediates: true, idempotent: true });
    mocks.request.mockReset();
    mocks.hostProof.mockReset();
    mocks.authenticateUserPresence.mockReset();
    mocks.signRecordWithPresence.mockReset();
    mocks.deviceIdentity.mockReset();
    mocks.deviceKeys.mockReset();
    mocks.accountState.account = { id: "user_1" };
    mocks.accountState.stop = undefined;
    FakeWebSocket.instances = [];
    useLibrary.setState({ files: [], problem: undefined });
    useCalendar.setState({ events: [], suggestions: [], recentChanges: [], shortfalls: [], problem: undefined });
    useDeviceTrust.setState({ currentDeviceId: null, devices: [], confirmations: [], problem: undefined });
  });

  afterEach(() => {
    stopLive?.();
    stopLive = undefined;
    vi.stubGlobal("WebSocket", originalWebSocket);
    vi.stubGlobal("fetch", originalFetch);
  });

  test("crypto_hash matches official SHA-256 and BLAKE3 test vectors (including multi-chunk)", async () => {
    const enc = new TextEncoder();
    // SHA-256 official NIST vectors
    expect(await sha256Hex(enc.encode(""))).toBe(
      "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    );
    expect(sha256HexSync(enc.encode("abc"))).toBe(
      "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    );
    // BLAKE3 official vectors (empty, "abc", 1025, 2048, and 4096 bytes of i % 251)
    expect(blake3Hex(enc.encode(""))).toBe(
      "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
    );
    expect(blake3Hex(enc.encode("abc"))).toBe(
      "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
    );
    const seq = (len: number) => {
      const out = new Uint8Array(len);
      for (let i = 0; i < len; i++) out[i] = i % 251;
      return out;
    };
    expect(blake3Hex(seq(1025))).toBe(
      "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444",
    );
    expect(blake3Hex(seq(2048))).toBe(
      "e776b6028c7cd22a4d0ba182a8bf62205d2ef576467e838ed6f2529b85fba24a",
    );
    expect(blake3Hex(seq(4096))).toBe(
      "015094013f57a5277b59d8475c0501042c0b642e531b0a1c8f58d2163229e969",
    );
  });

  test("server forwards Idempotency-Key and throws ServerError with status on refusal", async () => {
    mocks.request.mockResolvedValueOnce(ok({ ok: true }));
    const res = await server<{ ok: boolean }>("/me/calendar/changes", {
      method: "POST",
      headers: { "Idempotency-Key": "req-abc", "X-Custom": "1" },
      body: JSON.stringify({ items: [] }),
    });
    expect(res).toEqual({ ok: true });
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/calendar/changes",
      expect.objectContaining({
        method: "POST",
        once: "req-abc",
        headers: { "X-Custom": "1" },
        body: { items: [] },
      }),
    );

    mocks.request.mockResolvedValueOnce({
      status: 409,
      body: { code: "version_conflict", message: "Changed on another device" },
      retryAfter: null,
      ended: false,
    });
    await expect(server("/me/memory-files")).rejects.toMatchObject({
      status: 409,
      code: "version_conflict",
      message: "Changed on another device",
    });

    mocks.request.mockResolvedValueOnce({
      status: 401,
      body: { code: "not_authenticated" },
      retryAfter: null,
      ended: true,
    });
    await expect(server("/me")).rejects.toBeInstanceOf(ServerError);
    expect(mocks.accountState.stop).toBe("expired");
  });

  test("phoneHostTransport signs canonical args with misty-host+jwt and posts to /me/computers/{id}/requests", async () => {
    mocks.hostProof.mockResolvedValueOnce("signed.host.jwt");
    mocks.request.mockResolvedValueOnce(ok({ ok: true, result: { status: "awake" } }));

    const result = await phoneHostTransport.request<{ status: string }>("dev_mac_1", "status.get", {
      b: 2,
      a: 1,
    });
    expect(result).toEqual({ status: "awake" });
    expect(mocks.hostProof).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      expect.objectContaining({
        targetDeviceId: "dev_mac_1",
        op: "status.get",
        args: '{"a":1,"b":2}',
      }),
    );
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/computers/dev_mac_1/requests",
      expect.objectContaining({
        method: "POST",
        body: expect.objectContaining({
          op: "status.get",
          proof: "signed.host.jwt",
        }),
      }),
    );
  });

  /** Connects the way the app does once someone is signed in. */
  async function connectLive(ticket: string) {
    vi.stubGlobal("WebSocket", FakeWebSocket as unknown as typeof WebSocket);
    mocks.request.mockResolvedValueOnce(ok({ ticket, expires_in: 60 }, 201));
    stopLive = startLive();
    await vi.waitFor(() => expect(FakeWebSocket.instances).toHaveLength(1));
    const ws = FakeWebSocket.instances[0]!;
    ws.open();
    ws.emit({ type: "replay", events: [], more: false });
    await vi.waitFor(() => expect(useLive.getState().state).toBe("connected"));
    return ws;
  }

  test("phoneHostTransport.stream delivers a computer's frames over the live connection", async () => {
    const ws = await connectLive("rt_ticket_1");
    expect(ws.url).toBe("wss://api.misty.test/v1/realtime?ticket=rt_ticket_1");
    mocks.hostProof.mockResolvedValueOnce("signed.stream.jwt");

    const received: unknown[] = [];
    const closed: string[] = [];

    const streamPromise = phoneHostTransport.stream<{ id: string }, { event: string; data: string }>(
      "dev_mac_1",
      "terminal.attach",
      { id: "paired-1" },
      {
        onData: (ev) => received.push(ev),
        onClose: (reason) => closed.push(reason),
      },
    );

    const asked = () => ws.sent.find((message) => message.type === "host.request");
    await vi.waitFor(() => expect(asked()).toBeDefined());
    const reqMsg = asked()!;
    expect(reqMsg).toMatchObject({
      type: "host.request",
      target_device_id: "dev_mac_1",
      op: "terminal.attach",
      proof: "signed.stream.jwt",
    });

    ws.emit({
      type: "host.answer",
      request_id: reqMsg.request_id,
      ok: true,
      result: { id: "paired-1" },
      stream_id: "str_live_1",
    });

    const handle = await streamPromise;
    expect(handle.initial).toEqual({ id: "paired-1" });
    expect(handle.streamId).toBe("str_live_1");

    // Out-of-order frames are reordered before delivery.
    ws.emit({ type: "host.stream", stream_id: "str_live_1", seq: 2, data: { event: "output", data: "world" } });
    ws.emit({ type: "host.stream", stream_id: "str_live_1", seq: 1, data: { event: "output", data: "hello" } });
    expect(received).toEqual([
      { event: "output", data: "hello" },
      { event: "output", data: "world" },
    ]);

    handle.close();
    expect(ws.sent.at(-1)).toEqual({ type: "host.stream_close", stream_id: "str_live_1" });
    expect(closed).toEqual([]);
  });

  test("memory setPublic(true) requires Face ID/passcode confirmation and pins expected_version", async () => {
    mocks.authenticateUserPresence.mockResolvedValueOnce(true);
    mocks.request.mockResolvedValueOnce(
      ok({
        id: "mem_1",
        server_id: "srv_1",
        space_id: "sp_1",
        owner_user_id: "user_1",
        path: "notes/guide.md",
        content: "# Guide",
        byte_size: 7,
        is_public: true,
        version: 4,
        last_writer_kind: "user",
        last_writer_id: "user_1",
        origin: "you",
        source_detail: "",
        checked_version: 4,
        checked_at: null,
        departed_at: null,
        move_deadline_at: null,
        trashed_at: null,
        created_at: "2026-12-23T00:00:00Z",
        updated_at: "2026-12-23T00:00:00Z",
      }),
    );

    const updated = await useMemory.getState().setPublic("mem_1", true, 3);
    expect(updated.is_public).toBe(true);
    expect(mocks.authenticateUserPresence).toHaveBeenCalledTimes(1);
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/memory-files/mem_1/public",
      expect.objectContaining({
        method: "PUT",
        body: { is_public: true, expected_version: 3 },
      }),
    );
  });

  test("B1/B3/B4: bot saveSignedCard, restoreCardVersion, approveAutomationScript, and answerQuestion use canonical signed_records payloads", async () => {
    const card = emptyBotCardSpec({ job: "Watch release calendar", permission_mode: "ask" });
    mocks.signRecordWithPresence.mockResolvedValueOnce({
      signature: "card.v1.sig",
      signerDeviceId: "dev_phone_1",
      signerJkt: "jkt_1",
      issuedAt: 1_790_000_000,
    });
    const serverBot = {
      id: "bot_1",
      server_id: "srv_1",
      owner_user_id: "user_1",
      name: "Release Watcher",
      avatar: "",
      thread_id: "sess_1",
      provider: "claude",
      model: "",
      instructions: "Watch release calendar",
      default_device_id: null,
      usual_space_id: null,
      permission_mode: "ask" as const,
      daily_minutes_limit: 60,
      daily_usd_limit_cents: 500,
      card_version: 1,
      card,
      card_signature: "card.v1.sig",
      signed_by_device_id: "dev_phone_1",
      signed_at: "2026-12-23T00:00:00Z",
      requires_reconfirm: false,
      disabled_at: null,
      revision: 1,
      archived_at: null,
      created_at: "2026-12-23T00:00:00Z",
      updated_at: "2026-12-23T00:00:00Z",
    };
    mocks.request
      .mockResolvedValueOnce(ok({ bots: [] }))
      .mockResolvedValueOnce(ok(serverBot));

    const saved = await useBots.getState().saveSignedCard({
      id: "bot_1",
      thread_id: "sess_1",
      name: "Release Watcher",
      avatar: "",
      provider: "claude",
      model: "",
      instructions: "Watch release calendar",
      default_device_id: null,
      usual_space_id: null,
      permission_mode: "ask",
      daily_minutes_limit: 60,
      daily_usd_limit_cents: 500,
      card,
    });
    expect(saved.card_version).toBe(1);
    expect(mocks.signRecordWithPresence).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      DOMAIN_BOT_CARD,
      botCardSignPayload("bot_1", 1, card),
      1,
      expect.stringContaining("Release Watcher"),
    );

    // restoreCardVersion signs botCardSignPayload(bot.id, nextVersion, target.card)
    mocks.signRecordWithPresence.mockResolvedValueOnce({
      signature: "card.v2.sig",
      signerDeviceId: "dev_phone_1",
      signerJkt: "jkt_1",
      issuedAt: 1_790_000_002,
    });
    mocks.request.mockResolvedValueOnce(ok({ ...serverBot, card_version: 2, revision: 2 }));
    await useBots.getState().restoreCardVersion(serverBot, {
      id: "bcv_1",
      bot_id: "bot_1",
      card_version: 1,
      card,
      card_signature: "card.v1.sig",
      signed_by_device_id: "dev_phone_1",
      created_at: "2026-12-23T00:00:00Z",
    });
    expect(mocks.signRecordWithPresence).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      DOMAIN_BOT_CARD,
      botCardSignPayload("bot_1", 2, card),
      2,
      expect.stringContaining("Restore Release Watcher"),
    );

    // approveAutomationScript signs automationScriptSignPayload(sha)
    const sha = await computeAutomationScriptSha256("console.log('hi')", ["calendar.read"]);
    mocks.signRecordWithPresence.mockResolvedValueOnce({
      signature: "auto.script.sig",
      signerDeviceId: "dev_phone_1",
      signerJkt: "jkt_1",
      issuedAt: 1_790_000_003,
    });
    mocks.request.mockResolvedValueOnce(
      ok({
        id: "auto_1",
        bot_id: "bot_1",
        device_id: "dev_mac_1",
        name: "Daily check",
        cron_expr: "0 9 * * *",
        timezone: "UTC",
        enabled: true,
        prompt: "",
        script_text: "console.log('hi')",
        script_tools: ["calendar.read"],
        script_sha256: sha,
        script_approved_sha256: sha,
        script_approved_by_device_id: "dev_phone_1",
        pending_script_text: "",
        pending_script_sha256: "",
        time_limit_seconds: 120,
        creator_kind: "owner",
        card_version: 2,
        last_claimed_time: null,
        next_run_at: null,
        late_after: null,
        last_run_at: null,
        last_result: "",
        consecutive_failures: 0,
        quiet_streak: 0,
        revision: 2,
        deleted_at: null,
        created_at: "2026-12-23T00:00:00Z",
        updated_at: "2026-12-23T00:00:00Z",
      }),
    );
    await useBots.getState().approveAutomationScript({
      id: "auto_1",
      bot_id: "bot_1",
      device_id: "dev_mac_1",
      name: "Daily check",
      cron_expr: "0 9 * * *",
      timezone: "UTC",
      enabled: true,
      prompt: "",
      script_text: "console.log('hi')",
      script_tools: ["calendar.read"],
      script_sha256: "",
      script_approved_sha256: "",
      script_approved_by_device_id: "",
      pending_script_text: "console.log('hi')",
      pending_script_sha256: "",
      time_limit_seconds: 120,
      creator_kind: "bot",
      card_version: 2,
      last_claimed_time: null,
      next_run_at: null,
      late_after: null,
      last_run_at: null,
      last_result: "",
      consecutive_failures: 0,
      quiet_streak: 0,
      revision: 1,
      deleted_at: null,
      created_at: "2026-12-23T00:00:00Z",
      updated_at: "2026-12-23T00:00:00Z",
    });
    expect(mocks.signRecordWithPresence).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      DOMAIN_AUTOMATION_SCRIPT,
      automationScriptSignPayload(sha),
      1,
      expect.stringContaining("Daily check"),
    );

    // "Always" is a power on the Bot's card, so it is refused, unsigned, while the Bot isn't loaded.
    const signedBefore = mocks.signRecordWithPresence.mock.calls.length;
    await expect(useBots.getState().answerQuestion("bask_1", "allowed_always")).rejects.toThrow("isn’t loaded yet");
    expect(mocks.signRecordWithPresence.mock.calls).toHaveLength(signedBefore);
    useBots.setState({
      bots: [{ id: "bot_1", card: { ...card, approved_actions: ["site.open"] } } as never],
      questions: [{ id: "bask_1", bot_id: "bot_1", action: "site.open" } as never],
    });

    // answerQuestion signs botApprovalSignPayload(questionId, decision)
    mocks.signRecordWithPresence.mockResolvedValueOnce({
      signature: "approval.jws.sig",
      signerDeviceId: "dev_phone_1",
      signerJkt: "jkt_1",
      issuedAt: 1_790_000_005,
    });
    mocks.request.mockResolvedValueOnce(ok({ id: "bask_1", state: "allowed_always" }));
    await useBots.getState().answerQuestion("bask_1", "allowed_always");
    expect(mocks.signRecordWithPresence).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      DOMAIN_BOT_APPROVAL,
      botApprovalSignPayload("bask_1", "allowed_always"),
      1,
      expect.any(String),
    );
  });

  test("B2: device_trust_store signs deviceConfirmSignPayload & deviceRevokeSignPayload and requires password on revoke/remove", async () => {
    mocks.signRecordWithPresence.mockResolvedValueOnce({
      signature: "confirm.jws.sig",
      signerDeviceId: "dev_phone_1",
      signerJkt: "jkt_1",
      issuedAt: 1_790_000_010,
    });
    mocks.request
      .mockResolvedValueOnce(ok({ confirmation: { id: "dc_1", state: "confirmed" } }))
      // follow-up load() calls
      .mockResolvedValueOnce(ok({ devices: [] }))
      .mockResolvedValueOnce(ok({ confirmations: [] }))
      .mockResolvedValueOnce(ok({ recoveries: [] }))
      .mockResolvedValueOnce(ok({}))
      .mockResolvedValueOnce(ok({ confirmed: true }));
    mocks.deviceIdentity.mockResolvedValue({ deviceId: "dev_phone_1", jkt: "jkt_bg", jwk: {} });

    const conf = {
      id: "dc_1",
      target_device_id: "dev_mac_9",
      target_name: "Studio Mac",
      target_platform: "macos" as const,
      state: "pending" as const,
      confirmed_by_device_id: "",
      signed_note: "",
      expires_at: "2026-12-24T00:00:00Z",
      confirmed_at: null,
      created_at: "2026-12-23T00:00:00Z",
      user_present_jkt: "up_jkt_target",
      background_jkt: "bg_jkt_target",
    };

    await useDeviceTrust.getState().approveConfirmation(conf, "abcd-efgh");
    expect(mocks.signRecordWithPresence).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      DOMAIN_DEVICE_CONFIRM,
      deviceConfirmSignPayload({
        confirmationId: "dc_1",
        targetDeviceId: "dev_mac_9",
        userPresentJkt: "up_jkt_target",
        backgroundJkt: "bg_jkt_target",
      }),
      1,
      expect.stringContaining("Studio Mac"),
    );

    // Revoking without password rejects before hitting server.
    await expect(useDeviceTrust.getState().revokeDevice("dev_mac_9", "   ")).rejects.toThrow(/password/i);

    mocks.signRecordWithPresence.mockResolvedValueOnce({
      signature: "revoke.jws.sig",
      signerDeviceId: "dev_phone_1",
      signerJkt: "jkt_1",
      issuedAt: 1_790_000_020,
    });
    mocks.request
      .mockResolvedValueOnce(ok({ affected_bot_ids: ["bot_1"] }))
      .mockResolvedValueOnce(ok({ devices: [] }))
      .mockResolvedValueOnce(ok({ confirmations: [] }))
      .mockResolvedValueOnce(ok({ recoveries: [] }))
      .mockResolvedValueOnce(ok({}))
      .mockResolvedValueOnce(ok({ confirmed: true }));

    const result = await useDeviceTrust.getState().revokeDevice("dev_mac_9", "correct-horse-battery");
    expect(result).toEqual({ affectedBotIds: ["bot_1"] });
    expect(mocks.signRecordWithPresence).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      DOMAIN_DEVICE_REVOKE,
      deviceRevokeSignPayload("dev_mac_9"),
      1,
      expect.any(String),
    );
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/devices/dev_mac_9",
      expect.objectContaining({
        method: "DELETE",
        body: {
          password: "correct-horse-battery",
          signed_note: "revoke.jws.sig",
        },
      }),
    );
  });

  test("H1: library_store uses authenticated /spaces/{spaceId}/artifacts routes with zero sample data", async () => {
    expect(useLibrary.getState().files).toEqual([]);

    // load()
    mocks.request.mockResolvedValueOnce(
      ok({
        artifacts: [
          {
            id: "art_1",
            space_id: "sp_1",
            name: "Plan.md",
            mime: "text/markdown",
            size: 12,
            current_version: 2,
            created_by: "user_1",
            updated_by: "user_1",
            created_at: "2026-12-23T00:00:00Z",
            updated_at: "2026-12-23T01:00:00Z",
          },
        ],
      }),
    );
    await useLibrary.getState().load("sp_1");
    expect(useLibrary.getState().files).toHaveLength(1);
    expect(useLibrary.getState().files[0]).toMatchObject({ id: "art_1", spaceId: "sp_1", name: "Plan.md" });

    // add() uploads bytes and calls POST /spaces/sp_1/artifacts
    const localFile = new File(Paths.cache, "upload-note.md");
    localFile.writeSync("# Hello library");
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      headers: new Headers({ ETag: '"etag-1"' }),
    });
    vi.stubGlobal("fetch", fetchMock);
    mocks.request
      .mockResolvedValueOnce(
        ok({
          upload_id: "up_1",
          single: { url: "https://storage.misty.test/put/up_1", method: "PUT", headers: {} },
        }),
      )
      .mockResolvedValueOnce(ok({ upload_id: "up_1" }))
      .mockResolvedValueOnce(
        ok(
          {
            id: "art_new",
            space_id: "sp_1",
            name: "Notes.md",
            mime: "text/markdown",
            size: 15,
            current_version: 1,
            created_by: "user_1",
            updated_by: "user_1",
            created_at: "2026-12-23T02:00:00Z",
            updated_at: "2026-12-23T02:00:00Z",
          },
          201,
        ),
      );
    const createdId = await useLibrary.getState().add("sp_1", "Notes.md", localFile.uri, 15);
    expect(createdId).toBe("art_new");
    expect(fetchMock).toHaveBeenCalledWith(
      "https://storage.misty.test/put/up_1",
      expect.objectContaining({ method: "PUT" }),
    );

    // rename()
    mocks.request.mockResolvedValueOnce(
      ok({
        id: "art_new",
        space_id: "sp_1",
        name: "Release Notes.md",
        current_version: 1,
      }),
    );
    await useLibrary.getState().rename("art_new", "Release Notes.md");
    expect(useLibrary.getState().files.find((f) => f.id === "art_new")?.name).toBe("Release Notes.md");

    // remove()
    mocks.request.mockResolvedValueOnce(ok(null, 204));
    await useLibrary.getState().remove("art_new");
    expect(useLibrary.getState().files.find((f) => f.id === "art_new")).toBeUndefined();
  });

  test("H1: call_store routes /calls/* through authenticated server and voice presence through realtime WebSocket", async () => {
    mocks.request.mockResolvedValueOnce(ok({ enabled: true, url: "wss://lk.misty.test", max_people: 8 }));
    const config = await callAPI.callConfig();
    expect(config).toEqual({ enabled: true, url: "wss://lk.misty.test", max_people: 8 });
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/calls/config",
      expect.objectContaining({ method: "GET" }),
    );

    mocks.request.mockResolvedValueOnce(
      ok({ token: "lk_jwt", url: "wss://lk.misty.test", room: "space:sp1:voice:ch1" }),
    );
    const token = await callAPI.callToken("space:sp1:voice:ch1");
    expect(token.token).toBe("lk_jwt");

    const ws = await connectLive("rt_voice_1");
    const unwatch = watchVoicePresence("sp_voice");
    expect(ws.sent).toContainEqual({ type: "voice.sync", space_id: "sp_voice" });

    ws.emit({
      type: "voice",
      space_id: "sp_voice",
      channels: [{ channel_id: "ch_lounge", people: [{ user_id: "user_2" }] }],
    });
    expect(useVoicePresence.getState().bySpace.sp_voice?.ch_lounge).toEqual(["user_2"]);
    unwatch();
  });

  test("H1: fileTransferCarrier uses /me/files/transfers with BLAKE3 hashing", async () => {
    mocks.deviceIdentity.mockResolvedValueOnce({ deviceId: "dev_phone_1", jkt: "jkt", jwk: {} });
    mocks.request.mockResolvedValueOnce(ok({ id: "tr_1" }));
    const transferId = await fileTransferCarrier.start({ to: "dev_mac_1" });
    expect(transferId).toBe("tr_1");
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/files/transfers",
      expect.objectContaining({
        method: "POST",
        body: { from_device_id: "dev_phone_1", to_device_id: "dev_mac_1" },
      }),
    );

    const src = new File(Paths.cache, "hello.txt");
    src.writeSync("abc");
    const hash = await fileTransferCarrier.hash(src.uri);
    expect(hash).toBe("6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85");

    mocks.request.mockResolvedValueOnce(ok(null, 204));
    const moved = vi.fn();
    await fileTransferCarrier.send(
      { transfer: "tr_1", part: 0, from: src.uri, at: 0, size: 3, hash },
      moved,
    );
    expect(moved).toHaveBeenCalledWith(3);
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/files/transfers/tr_1/parts/0",
      expect.objectContaining({
        method: "PUT",
        headers: {
          "Content-Type": "application/octet-stream",
          "X-Misty-Last": "1",
          "X-Misty-Hash": hash,
        },
        bytesBase64: "YWJj",
      }),
    );

    mocks.request.mockResolvedValueOnce(ok(null, 204));
    await fileTransferCarrier.end("tr_1");
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/files/transfers/tr_1",
      expect.objectContaining({ method: "DELETE" }),
    );
  });

  test("B9-Mobile: calendar_store handles range settings/suggestions/shortfalls, omitted trashed_at, unwrapped event, and restoreEvent", async () => {
    const sampleEv = {
      id: "cal_1",
      kind: "work_session" as const,
      title: "Ship release",
      start_at: "2026-12-23T10:00:00Z",
      end_at: "2026-12-23T11:00:00Z",
      due_at: null,
      all_day: false,
      recurrence: {},
      link: "",
      source_site: "",
      source_id: "",
      linked_due_id: "",
      linked_task_id: "",
      attached_page_id: "",
      estimated_minutes: 60,
      done_at: null,
      note: "",
      moved_note: "",
      unscheduled_reason: "",
      created_by_kind: "owner" as const,
      created_by_bot_id: "",
      owner_touched_at: null,
      last_changed_by: "owner",
      reminder_sent_at: null,
      revision: 1,
      // Intentionally omit `trashed_at` as Go `omitempty` does for active events
      created_at: "2026-12-23T00:00:00Z",
      updated_at: "2026-12-23T00:00:00Z",
    };

    mocks.request
      .mockResolvedValueOnce(
        ok({
          settings: {
            timezone: "America/Los_Angeles",
            usable_hours: [{ day: 1, start: "09:00", end: "17:00" }],
            max_session_minutes: 60,
            reminder_minutes_before: 15,
            updated_at: "2026-12-23T00:00:00Z",
          },
          events: [sampleEv],
          suggestions: [
            {
              id: "chg_1",
              actor_kind: "bot",
              actor_bot_id: "bot_1",
              job_id: "job_1",
              note: "Move block",
              before: [],
              after: [sampleEv],
              state: "suggested",
              created_at: "2026-12-23T00:00:00Z",
              resolved_at: null,
            },
          ],
          shortfalls: [
            {
              due_item_id: "due_1",
              title: "Essay",
              due_at: "2026-12-24T23:59:00Z",
              estimated_minutes: 120,
              planned_minutes: 60,
              missing_minutes: 60,
              reason: "Not enough free hours",
            },
          ],
        }),
      )
      .mockResolvedValueOnce(ok({ changes: [] }));

    await useCalendar.getState().loadWeek("2026-12-21");
    expect(useCalendar.getState().settings.timezone).toBe("America/Los_Angeles");
    expect(useCalendar.getState().events).toHaveLength(1);
    expect(useCalendar.getState().suggestions).toHaveLength(1);
    expect(useCalendar.getState().shortfalls).toHaveLength(1);

    // Works with unwrapped CalendarEventRecord from aligned calendar_api.ts
    mocks.request
      .mockResolvedValueOnce(ok({ ...sampleEv, id: "cal_2", title: "Restored block", trashed_at: null }))
      .mockResolvedValueOnce(ok({ settings: useCalendar.getState().settings, events: [sampleEv], suggestions: [], shortfalls: [] }))
      .mockResolvedValueOnce(ok({ changes: [] }));

    const restored = await useCalendar.getState().restoreEvent("cal_2");
    expect(restored.id).toBe("cal_2");
    expect(mocks.request).toHaveBeenCalledWith(
      "https://api.misty.test/v1",
      "/me/calendar/events/cal_2/restore",
      expect.objectContaining({ method: "POST" }),
    );
  });
});
