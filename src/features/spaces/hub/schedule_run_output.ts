// Orca's use-full-automation-run re-reads a selected preview under the
// captured owner. Misty stores that output in a scheduled thread instead.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import type { AutomationRunInspection } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch } from "@/features/app-windows";
import { threadAPI, threadPositions, visibleConversationContent } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { hubAutomation, type AutomationSchedule, type ScheduleAttempt } from "./hub_automation";
import { currentLinkedOwner, linkedOwner } from "./linked_thread";

type Output = Awaited<ReturnType<AutomationRunInspection["read"]>>;
type Message = Awaited<ReturnType<typeof threadAPI.messages>>["messages"][number];
type Channel = Pick<
  SpaceConversation,
  "id" | "space_id" | "kind" | "audience" | "readable" | "archived_at" | "project_member"
>;
const pageSize = 50;
const maxPages = 4;
const inspectable = new Set<ScheduleAttempt["status"]>(["running", "sent", "stopped", "replied"]);

function check(value: unknown): asserts value {
  if (!value) throw new Error("Run unavailable");
}
function record(value: unknown) {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}
function count(value: unknown) {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : undefined;
}

// Match the schedule history query in space_schedule_history.go. No guess by
// position, prompt similarity, latest response or the current schedule's error.
function project(rows: Message[], task: AutomationSchedule, attempt: ScheduleAttempt): Output {
  const { unsaid } = threadPositions(
    rows.map((row) => ({
      row: { ...row, body: undefined },
      nonce: (row.kind === "agent" ? row.turn_nonce : row.client_nonce) || row.id,
    })),
  );
  const requests = rows.filter((row) => row.kind === "person" && row.client_nonce === attempt.id);
  const request = requests[0];
  check(
    requests.length === 1 &&
      request &&
      !unsaid.has(request.id) &&
      request.sender_user_id === task.created_by,
  );
  const sent = record(request.body);
  check(sent?.v === 1 && typeof sent.text === "string");
  const prompt = visibleConversationContent(sent.text, "user");
  check(prompt);
  const original = { prompt, promptChanged: sent.text !== task.message };
  const replies = rows.filter((row) => row.kind === "agent" && row.reply_to === request.id);
  const row = replies[0];
  if (!row) {
    check(attempt.status !== "replied");
    return {
      ...original,
      state:
        attempt.status === "stopped"
          ? "stopped"
          : attempt.status === "running"
            ? "running"
            : "waiting",
    };
  }
  check(
    replies.length === 1 &&
      !unsaid.has(row.id) &&
      row.seq > request.seq &&
      row.runner_user_id === task.created_by &&
      row.sender_user_id === task.created_by,
  );
  const body = record(row.body);
  const message = record(body?.message);
  check(
    (body?.v === 1 || body?.v === 2) &&
      typeof body.done === "boolean" &&
      message?.role === "assistant" &&
      typeof message.content === "string",
  );
  const text = visibleConversationContent(message.content, "assistant");
  const usage = record(message.usage);
  const cost = usage?.costUsd;
  const state =
    attempt.status === "stopped" || message.state === "canceled"
      ? "stopped"
      : message.state === "failed"
        ? "failed"
        : body.done
          ? "completed"
          : "running";
  return {
    ...original,
    state,
    outputSnapshot: text && state !== "failed" ? { content: text } : undefined,
    error: state === "failed" && text ? text : undefined,
    durationMs: count(message.durationMs),
    input: count(usage?.input),
    output: count(usage?.output),
    costUsd: typeof cost === "number" && Number.isFinite(cost) && cost >= 0 ? cost : undefined,
    model:
      typeof message.model === "string" && message.model.length <= 128
        ? message.model.trim()
        : undefined,
  };
}

async function readMessages(
  spaceId: string,
  channel: string,
  threadId: string,
  lastSequence: number,
  signal: AbortSignal,
  verify: () => void,
) {
  const ids = new Set<string>();
  const sequences = new Set<number>();
  const rows: Message[] = [];
  let before: number | undefined;
  for (let page = 0; page < maxPages; page++) {
    const { messages } = await threadAPI.messages(
      spaceId,
      channel,
      threadId,
      before,
      pageSize,
      undefined,
      signal,
    );
    verify();
    check(Array.isArray(messages) && messages.length <= pageSize);
    for (const row of messages) {
      check(
        row.id &&
          !ids.has(row.id) &&
          row.thread_id === threadId &&
          Number.isSafeInteger(row.seq) &&
          row.seq > 0 &&
          !sequences.has(row.seq) &&
          (before === undefined || row.seq < before),
      );
      ids.add(row.id);
      sequences.add(row.seq);
      rows.push(row);
    }
    if (page === 0) check(lastSequence === Math.max(...sequences));
    // Sequences are global. Only a short page or sequence 1 proves we
    // reached the beginning, including any move markers affecting this run.
    before = Math.min(...sequences);
    if (messages.length < pageSize || before === 1) return rows.sort((a, b) => a.seq - b.seq);
  }
  throw new Error("Open the thread to read a longer history");
}

function pathPart(id: string): boolean {
  return typeof id === "string" && id !== "." && id !== ".." && /^[^/?#\\\s]+$/.test(id);
}

export function scheduleRunInspection(
  task: AutomationSchedule,
  attempt: ScheduleAttempt,
  channel: Channel | undefined,
): AutomationRunInspection | undefined {
  const { space_id: space, id, config_version: version, channel_id: channelId } = task;
  const threadId = attempt.thread_id;
  if (
    !channel ||
    channel.kind !== "agent" ||
    channel.audience !== "single" ||
    channel.readable === false ||
    channel.project_member === false ||
    channel.archived_at ||
    channel.id !== channelId ||
    channel.space_id !== space ||
    attempt.channel_id !== channelId ||
    !threadId ||
    ![space, channelId, id, threadId, attempt.id].every(pathPart) ||
    !version ||
    !/^[0-9a-f]{64}$/.test(version) ||
    !inspectable.has(attempt.status)
  )
    return;
  const owner = linkedOwner(task.created_by, space);
  const current = () => currentLinkedOwner(owner);
  return {
    key: JSON.stringify([
      owner,
      channelId,
      id,
      version,
      threadId,
      attempt.id,
      attempt.status,
      attempt.attempted_at,
      attempt.automatic,
    ]),
    current,
    onInvalidate(clear) {
      const unsubscribe = onSpaceWindowSwitch(clear);
      window.addEventListener(apiSessionInvalidEvent, clear);
      return () => {
        unsubscribe();
        window.removeEventListener(apiSessionInvalidEvent, clear);
      };
    },
    async read(signal) {
      function verify() {
        signal.throwIfAborted();
        check(current());
      }
      verify();
      const fresh = await hubAutomation.scheduleAttempt(
        space,
        id,
        channelId,
        version,
        signal,
        attempt.id,
      );
      verify();
      check(
        fresh &&
          fresh.thread_id === threadId &&
          fresh.channel_id === channelId &&
          fresh.automatic === attempt.automatic &&
          fresh.attempted_at === attempt.attempted_at &&
          inspectable.has(fresh.status),
      );
      const { threads } = await threadAPI.list(space, channelId, undefined, signal);
      verify();
      const candidates = threads.filter((thread) => thread.id === threadId);
      const thread = candidates[0];
      // The server sets "open" for all threads. The single-agent audience,
      // channel access and creator are the authority for scheduled runs.
      check(
        candidates.length === 1 &&
          thread &&
          thread.space_id === space &&
          thread.conversation_id === channelId &&
          thread.maker_user_id === owner.account &&
          thread.main === false &&
          !thread.imported &&
          !thread.importing,
      );
      const rows = await readMessages(space, channelId, threadId, thread.last_seq, signal, verify);
      verify();
      return project(rows, task, fresh);
    },
  };
}
