import type { CoreChatMessage } from "./home_relay";
import type { SpaceCoreMemory, SpaceCoreMessage, SpaceOrchestrator } from "./home_api";

const historyLimit = 20;
const memoryLimit = 40;

export function coreSystemPrompt(core: SpaceOrchestrator, memories: SpaceCoreMemory[]): string {
  const parts = [`You are ${core.name}, the Core of this Space in Misty.`];
  if (core.instructions.trim()) parts.push(core.instructions.trim());
  if (core.context_text.trim()) parts.push(`Context:\n${core.context_text.trim()}`);
  const remembered = memories
    .slice(0, memoryLimit)
    .map((memory) => `- ${memory.title}: ${memory.content}`)
    .join("\n");
  if (remembered) parts.push(`What this Space asked you to remember:\n${remembered}`);
  return parts.join("\n\n");
}

export function coreConversation(
  core: SpaceOrchestrator,
  memories: SpaceCoreMemory[],
  history: SpaceCoreMessage[],
  content: string,
): CoreChatMessage[] {
  const ordered = [...history].sort((a, b) => a.created_at.localeCompare(b.created_at));
  const latest = ordered.at(-1);
  const earlier =
    latest?.role === "user" && latest.content === content ? ordered.slice(0, -1) : ordered;
  return [
    { role: "system", content: coreSystemPrompt(core, memories) },
    ...earlier.slice(-historyLimit).map((message): CoreChatMessage => ({
      role: message.role,
      content:
        message.role === "user" && message.sender_name
          ? `${message.sender_name}: ${message.content}`
          : message.content,
    })),
    { role: "user", content },
  ];
}
