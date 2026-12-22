import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  dispatchRealtimeExtra,
  setRealtimeSender,
} from "@/api/realtime/realtime_extras";
import {
  hostAnswerApproval,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  normalizeRequestAnswer,
  type RequestAnswer,
} from "./host_transport";
import { hostBridgeTurnAnswer, hostBridgeTurnStart } from "./host_bridge_transport";
import {
  canonicalJsonStringify,
  computerDevicesOf,
  isComputer,
  sendHostRequest,
} from "./remote_control";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: () => "https://api.misty.test/v1",
}));

describe("host_transport & canonical host proofs", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    setRealtimeSender(null);
  });

  it("canonicalJsonStringify sorts nested keys matching Rust serde_json on remote turn & approval payloads", () => {
    const turnStart = {
      session: "sess_1",
      run_id: "run_1",
      provider: "claude",
      prompt: "hello",
      model: undefined,
      approval_policy: "supervised",
      client_message_id: "msg_1",
      request_id: "req_1",
    };
    expect(canonicalJsonStringify(turnStart)).toBe(
      '{"approval_policy":"supervised","client_message_id":"msg_1","prompt":"hello","provider":"claude","request_id":"req_1","run_id":"run_1","session":"sess_1"}',
    );

    const turnAnswer = {
      session: "sess_1",
      request_id: "ask_1",
      answer: {
        answer: {
          note: "not safe",
          decision: "deny_with_note",
          extra: undefined,
        },
        kind: "approval",
      },
    };
    expect(canonicalJsonStringify(turnAnswer)).toBe(
      '{"answer":{"answer":{"decision":"deny_with_note","note":"not safe"},"kind":"approval"},"request_id":"ask_1","session":"sess_1"}',
    );

    const approvalAnswer = {
      session: "sess_1",
      run_id: "run_1",
      request_id: "ask_2",
      answer: {
        z: [
          { b: 2, a: 1, ignored: undefined },
          { d: true, c: null },
        ],
        a: "first",
      },
    };
    expect(canonicalJsonStringify(approvalAnswer)).toBe(
      '{"answer":{"a":"first","z":[{"a":1,"b":2},{"c":null,"d":true}]},"request_id":"ask_2","run_id":"run_1","session":"sess_1"}',
    );
  });

  it("signs auth_host_proof and sends host.request with identical canonical key order", async () => {
    invokeMock.mockResolvedValue("signed.jws.proof");
    const sentRaw: string[] = [];
    setRealtimeSender((payload) => {
      sentRaw.push(payload);
      const frame = JSON.parse(payload) as { request_id: string };
      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        result: { ok: true },
      } as Record<string, unknown>);
      return true;
    });

    await hostAnswerApproval("dev-linux-1", {
      session: "sess_1",
      run_id: "run_1",
      request_id: "ask_9",
      answer: {
        answer: { note: "please confirm", decision: "deny_with_note" },
        kind: "approval",
      },
    });

    const expectedArgs =
      '{"answer":{"answer":{"decision":"deny_with_note","note":"please confirm"},"kind":"approval"},"request_id":"ask_9","run_id":"run_1","session":"sess_1"}';
    expect(invokeMock).toHaveBeenCalledWith(
      "auth_host_proof",
      expect.objectContaining({
        op: "approval.answer",
        targetDeviceId: "dev-linux-1",
        args: expectedArgs,
      }),
    );
    const frame = JSON.parse(sentRaw[0]) as { args: Record<string, unknown> };
    expect(JSON.stringify(frame.args)).toBe(expectedArgs);
  });

  it("accepts linux, macos, and windows in isComputer and rejects phones", () => {
    const linux = {
      id: "c-linux",
      name: "Buildbox",
      platform: "linux",
      online: true,
      remote_control: true,
      is_main: false,
    };
    const macos = {
      id: "c-mac",
      name: "Studio",
      platform: "macOS",
      online: true,
      remote_control: true,
      is_main: true,
    };
    const windows = {
      id: "c-win",
      name: "Workstation",
      platform: "WINDOWS",
      online: false,
      remote_control: true,
      is_main: false,
    };
    const ios = {
      id: "p-ios",
      name: "iPhone",
      platform: "ios",
      online: true,
      remote_control: false,
      is_main: false,
    };
    const android = {
      id: "p-and",
      name: "Pixel",
      platform: "android",
      online: true,
      remote_control: false,
      is_main: false,
    };

    expect(isComputer(linux)).toBe(true);
    expect(isComputer(macos)).toBe(true);
    expect(isComputer(windows)).toBe(true);
    expect(isComputer(ios)).toBe(false);
    expect(isComputer(android)).toBe(false);

    expect(computerDevicesOf([ios, linux, android, windows, macos]).map((d) => d.id)).toEqual([
      "c-mac",
      "c-linux",
      "c-win",
    ]);
  });

  it("hostRemoteTurnStart auto-generates a stable request_id and returns structured HostRemoteTurnAck", async () => {
    invokeMock.mockResolvedValue("signed.jws.proof");
    const sentFrames: Array<{ op: string; args: Record<string, unknown> }> = [];
    setRealtimeSender((payload) => {
      const frame = JSON.parse(payload) as {
        request_id: string;
        op: string;
        args: Record<string, unknown>;
      };
      sentFrames.push({ op: frame.op, args: frame.args });
      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        result: {
          accepted: true,
          session: frame.args.session,
          run_id: frame.args.run_id,
          request_id: frame.args.request_id,
          outcome: "started",
        },
      } as Record<string, unknown>);
      return true;
    });

    const ackAuto = await hostRemoteTurnStart("dev-linux-1", {
      session: "sess_1",
      run_id: "run_1",
      provider: "claude",
      prompt: "Run tests",
      approval_policy: "supervised",
    });

    expect(ackAuto.accepted).toBe(true);
    expect(ackAuto.session).toBe("sess_1");
    expect(ackAuto.run_id).toBe("run_1");
    expect(ackAuto.outcome).toBe("started");
    expect(ackAuto.request_id).toMatch(/^req_[0-9a-f]{32}$/);
    expect(sentFrames[0]).toMatchObject({
      op: "remote.turn.start",
      args: {
        approval_policy: "supervised",
        client_message_id: ackAuto.request_id,
        prompt: "Run tests",
        provider: "claude",
        request_id: ackAuto.request_id,
        run_id: "run_1",
        session: "sess_1",
      },
    });

    // Explicit request_id is preserved across retries.
    const ackExplicit = await hostRemoteTurnStart("dev-linux-1", {
      session: "sess_1",
      run_id: "run_2",
      request_id: "req_retry_stable_123",
      provider: "codex",
      prompt: "Retry prompt",
    });
    expect(ackExplicit.request_id).toBe("req_retry_stable_123");
    expect(sentFrames[1].args.request_id).toBe("req_retry_stable_123");
  });

  it("hostRemoteTurnAnswer normalizes legacy allow/deny and passes canonical RequestAnswer intact", async () => {
    invokeMock.mockResolvedValue("signed.jws.proof");
    const sentArgs: Record<string, unknown>[] = [];
    setRealtimeSender((payload) => {
      const frame = JSON.parse(payload) as {
        request_id: string;
        args: Record<string, unknown>;
      };
      sentArgs.push(frame.args);
      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        result: { ok: true, session: frame.args.session, request_id: frame.args.request_id },
      } as Record<string, unknown>);
      return true;
    });

    await hostRemoteTurnAnswer("dev-linux-1", {
      session: "sess_1",
      request_id: "ask_1",
      answer: { kind: "allow" },
    });
    expect(sentArgs[0].answer).toEqual({
      kind: "approval",
      answer: { decision: "allow_once" },
    });

    await hostRemoteTurnAnswer("dev-linux-1", {
      session: "sess_1",
      request_id: "ask_2",
      answer: { kind: "deny" },
    });
    expect(sentArgs[1].answer).toEqual({
      kind: "approval",
      answer: { decision: "deny" },
    });

    expect(normalizeRequestAnswer({ kind: "deny", note: "blocked by policy" })).toEqual({
      kind: "approval",
      answer: { decision: "deny_with_note", note: "blocked by policy" },
    });

    const canonicalApproval: RequestAnswer = {
      kind: "approval",
      answer: { decision: "allow_thread" },
    };
    await hostRemoteTurnAnswer("dev-linux-1", {
      session: "sess_1",
      request_id: "ask_3",
      answer: canonicalApproval,
    });
    expect(sentArgs[2].answer).toEqual(canonicalApproval);

    const canonicalInput: RequestAnswer = {
      kind: "input",
      answer: { text: "continue" },
    };
    await hostRemoteTurnAnswer("dev-linux-1", {
      session: "sess_1",
      request_id: "ask_4",
      answer: canonicalInput,
    });
    expect(sentArgs[3].answer).toEqual(canonicalInput);

    const canonicalPlan: RequestAnswer = {
      kind: "plan",
      answer: { plan: "approve" },
    };
    await hostRemoteTurnAnswer("dev-linux-1", {
      session: "sess_1",
      request_id: "ask_5",
      answer: canonicalPlan,
    });
    expect(sentArgs[4].answer).toEqual(canonicalPlan);
  });

  it("forwards SSH bridge turns and answers using the same HostRemoteTurnAck and RequestAnswer contract", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "host_bridge_turn_start") {
        return {
          accepted: true,
          session: "sess_ssh",
          run_id: "run_ssh",
          request_id: "req_ssh_1",
          outcome: "started",
        };
      }
      if (cmd === "host_bridge_turn_answer") {
        return { ok: true, session: "sess_ssh", request_id: "ask_ssh_1" };
      }
      return undefined;
    });

    const ack = await hostBridgeTurnStart("bridge-buildbox-1", {
      session: "sess_ssh",
      run_id: "run_ssh",
      request_id: "req_ssh_1",
      provider: "claude",
      prompt: "Check build",
      location: "/srv/app",
    });
    expect(ack).toEqual({
      accepted: true,
      session: "sess_ssh",
      run_id: "run_ssh",
      request_id: "req_ssh_1",
      outcome: "started",
    });
    expect(invokeMock).toHaveBeenCalledWith("host_bridge_turn_start", {
      bridgeId: "bridge-buildbox-1",
      session: "sess_ssh",
      runId: "run_ssh",
      provider: "claude",
      prompt: "Check build",
      model: null,
      location: "/srv/app",
      instructions: null,
      requestId: "req_ssh_1",
      clientMessageId: "req_ssh_1",
    });

    const answerAck = await hostBridgeTurnAnswer("bridge-buildbox-1", {
      session: "sess_ssh",
      request_id: "ask_ssh_1",
      answer: { kind: "allow" },
    });
    expect(answerAck).toEqual({ ok: true, session: "sess_ssh", request_id: "ask_ssh_1" });
    expect(invokeMock).toHaveBeenCalledWith("host_bridge_turn_answer", {
      bridgeId: "bridge-buildbox-1",
      session: "sess_ssh",
      requestId: "ask_ssh_1",
      answer: { kind: "approval", answer: { decision: "allow_once" } },
    });
  });

  it("canonicalizes unsorted sendHostRequest args before signing", async () => {
    invokeMock.mockResolvedValue("proof");
    setRealtimeSender((payload) => {
      const frame = JSON.parse(payload) as { request_id: string };
      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        result: { written: 2 },
      } as Record<string, unknown>);
      return true;
    });
    await sendHostRequest("dev-linux-1", "terminal.input", {
      id: "term_1",
      data: "hi",
    });
    expect(invokeMock).toHaveBeenCalledWith(
      "auth_host_proof",
      expect.objectContaining({
        args: '{"data":"hi","id":"term_1"}',
      }),
    );
  });
});
