import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { LocalToolRejected } from "@features/agents";
import { WINDOW_ACTIONS, type WindowAction } from "@misty/agent-kit/tools/windowActionsGenerated";
import { hasTauriInternals } from "@shared/platform/tauri";
import { checkWindowOwner } from "./windowOwner";
import { windowTools, type Shown } from "./windowTools";

interface Asked {
  id: string;
  run_id: string;
  /** `app.misty.` and the domain. The action is in the input. */
  name: string;
  input: Record<string, unknown>;
}

type Answer =
  | { state: "received" }
  | { state: "done"; result: { content: { type: "text"; text: string }[]; isError?: true } }
  | { state: "failed"; code: string; message: string }
  | { state: "uncertain"; message: string };

const messageOf = (error: unknown) => (error instanceof Error ? error.message : String(error));
const reply = (text: string, isError?: true): Answer => ({
  state: "done",
  result: { content: [{ type: "text", text }], ...(isError ? { isError } : {}) },
});

/** Each domain and its actions, which is all the native side needs to know which window can do what. */
function offeredTools() {
  const actions = new Map<string, string[]>();
  for (const name of WINDOW_ACTIONS) {
    const [domain, action] = name.split(".") as [string, string];
    actions.set(domain, [...(actions.get(domain) ?? []), action]);
  }
  return [...actions].map(([name, names]) => ({
    name,
    inputSchema: { type: "object", properties: { action: { type: "string", enum: names } } },
  }));
}

async function answer(asked: Asked, here: Shown, cancelled: () => boolean): Promise<Answer> {
  const { action, ...input } = asked.input;
  const name = `${asked.name.replace("app.misty.", "")}.${String(action)}`;
  if (!Object.hasOwn(windowTools, name))
    return { state: "failed", code: "tool_unavailable", message: `This window has no ${name}.` };
  try {
    await checkWindowOwner(asked.run_id, cancelled);
  } catch (error) {
    return error instanceof LocalToolRejected
      ? { state: "failed", code: error.code, message: error.message }
      : { state: "uncertain", message: messageOf(error) };
  }
  try {
    const answered = await windowTools[name as WindowAction](input, {
      ...here,
      runId: asked.run_id,
      cancelled,
    });
    return reply(JSON.stringify(answered, null, 2));
  } catch (error) {
    return reply(messageOf(error), true);
  }
}

/** Lets this computer's agents use this window, until the returned function is called. */
export function serveWindowTools(here: () => Shown): () => void {
  if (!hasTauriInternals()) return () => undefined;
  let stopped = false;
  const running = new Set<string>();
  const webview = getCurrentWebview();
  const finish = (id: string, answer: Answer) => invoke("agent_tool_finish", { id, answer });
  const listening = [
    webview.listen<Asked>("misty://agent-app-tool-call", async ({ payload }) => {
      const { id } = payload;
      const gone = () => stopped || !running.has(id);
      running.add(id);
      try {
        // Refused when Misty no longer waits for this call. Then nothing may be done.
        await finish(id, { state: "received" });
        if (!gone()) await finish(id, await answer(payload, here(), gone));
      } catch {
        // Nobody waits for the answer anymore.
      } finally {
        running.delete(id);
      }
    }),
    webview.listen<{ id: string }>("misty://agent-tool-cancel", ({ payload }) => {
      running.delete(payload.id);
    }),
  ];
  void invoke("space_tools_offer", { tools: offeredTools() }).catch(() => undefined);
  return () => {
    stopped = true;
    for (const stop of listening) void stop.then((unlisten) => unlisten());
    void invoke("space_tools_withdraw").catch(() => undefined);
  };
}
