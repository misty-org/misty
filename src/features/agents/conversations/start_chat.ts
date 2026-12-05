import { startRun } from "./start_run";

export async function askInNewChat(agentId: string, prompt: string) {
  const title = prompt.trim().replace(/\s+/g, " ").slice(0, 80);
  const started = await startRun({ agentId, title, prompt, mode: "act", background: false });
  if (started.error) throw new Error(started.error);
  return started.conversationId;
}
