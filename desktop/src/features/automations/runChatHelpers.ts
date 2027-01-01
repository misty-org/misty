import { useEffect } from "react";
import { create } from "zustand";
import { asText } from "@misty/agent-kit/workflows";
import { errorText } from "@shared/lib/format";
import type { Said } from "./panel/builder";
import { newId } from "./workflowGraph";
import { askHost, onWorkflowEvent, startRun, type Run, type RunDetails } from "./workflowHost";

interface Chat {
  conversation: string;
  said: Said[];
  /** The run whose answer it waits for. */
  run: Pick<Run, "id" | "status" | "asks"> | null;
  sending: boolean;
}
const fresh = (): Chat => ({ conversation: newId(), said: [], run: null, sending: false });

export const useRunChats = create<{ chats: Record<string, Chat> }>(() => ({ chats: {} }));

const change = (key: string, make: (chat: Chat) => Partial<Chat>) =>
  useRunChats.setState(({ chats }) => {
    const chat = chats[key] ?? fresh();
    return { chats: { ...chats, [key]: { ...chat, ...make(chat) } } };
  });
const say = (key: string, message: Said) =>
  change(key, ({ said }) => ({ said: [...said, message], run: null, sending: false }));

export const chatKey = (workflow: string, live: boolean) =>
  `${live ? "live" : "draft"}:${workflow}`;
export const startOver = (key: string) => change(key, fresh);

/** What a run answers in a chat: its `content` when it has one. */
export function answerText(output: unknown): string {
  if (output && typeof output === "object") {
    const { content, data, error } = output as Record<string, unknown>;
    if (typeof content === "string" && content) return content;
    if (typeof data === "string" && data) return data;
    if (typeof error === "string" && error) return error;
    if (!Object.keys(output).length) return "Done.";
    return `\`\`\`json\n${JSON.stringify(output, null, 2)}\n\`\`\``;
  }
  return asText(output) || "Done.";
}

async function finish(key: string, run: Run) {
  try {
    const { output, error } = await askHost<RunDetails>("run.get", { run: run.id });
    if (run.status === "done") say(key, { from: "agent", text: answerText(output) });
    else
      say(key, {
        from: "agent",
        failed: true,
        text: error ?? (run.status === "cancelled" ? "It was stopped." : "It failed."),
      });
  } catch (error) {
    say(key, { from: "agent", failed: true, text: errorText(error) });
  }
}

/** Runs a workflow with a message, as its chat does. */
export async function sendToWorkflow(workflow: string, live: boolean, text: string) {
  const key = chatKey(workflow, live);
  change(key, ({ said }) => ({ said: [...said, { from: "person", text }], sending: true }));
  const { conversation } = useRunChats.getState().chats[key]!;
  try {
    const { id: run } = await startRun({
      id: workflow,
      live,
      trigger: "chat",
      conversation,
      input: { input: text, conversationId: conversation },
    });
    // A short one can be done before its ID gets here.
    const now = await askHost<RunDetails>("run.get", { run });
    if (now.endedAt) await finish(key, now);
    else
      change(key, () => ({ run: { id: run, status: now.status, asks: now.asks }, sending: false }));
  } catch (error) {
    say(key, { from: "agent", failed: true, text: errorText(error) });
  }
}

/** Hears what the runs of the chats come to while the page is open. */
export function useRunChatAnswers() {
  useEffect(
    () =>
      onWorkflowEvent((event) => {
        if (event.kind !== "run") return;
        for (const [key, chat] of Object.entries(useRunChats.getState().chats)) {
          if (chat.run?.id !== event.run.id) continue;
          if (event.run.endedAt) {
            change(key, () => ({ run: null, sending: true }));
            void finish(key, event.run);
          } else {
            const { id, status, asks } = event.run;
            change(key, () => ({ run: { id, status, asks } }));
          }
        }
      }),
    [],
  );
}
