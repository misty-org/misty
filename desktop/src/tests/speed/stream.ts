import { emit } from "@tauri-apps/api/event";
import { account, answer, folder } from "./world";

const chunkEvery = 30;
const words = Array.from({ length: 40 }, (_, turn) => answer(turn))
  .join("\n\n")
  .match(/\S+\s*/g)!;

/** An agent that answers in a Build chat, two words at a time, until `stop`. */
export async function startTurn(chat: string) {
  const turn = `run_${chat}_live`;
  const item = {
    id: `${turn}_answer`,
    threadId: chat,
    turnId: turn,
    ordinal: 1,
    status: "running",
    type: "assistant_message",
    text: "",
    streaming: true,
  };
  let sent = 0;
  let told = 0;
  const tell = (event: Record<string, unknown>) =>
    emit("misty://agent-run-event", {
      runId: turn,
      from: "host",
      event: { id: `${turn}_${++told}`, ...event },
    });
  const items = (output: Record<string, unknown>) => tell({ type: "engine.items", output });
  await emit("misty://threads", {
    type: "ticket",
    ticket: {
      id: turn,
      account: account.id,
      thread: chat,
      engine: "claude",
      folder,
      state: "running",
      why: "",
      held: "",
      position: 0,
      startedBy: "person",
      createdAt: Date.now(),
      startedAt: Date.now(),
      writtenBy: { human: account.id },
      work: { shown: "Now the receipt, please." },
    },
  });
  await new Promise((done) => setTimeout(done, 300));
  await items({ type: "item_upserted", data: item });
  const next = async () => {
    const chunk = words.slice(sent, sent + 2).join("");
    sent = (sent + 2) % words.length;
    await tell({ type: "response.delta", delta: chunk });
    await items({ type: "item_delta", data: { itemId: item.id, field: "text", chunk } });
  };
  const timer = setInterval(() => void next(), chunkEvery);
  return {
    async stop() {
      clearInterval(timer);
      await tell({ type: "invocation.completed" });
    },
  };
}
