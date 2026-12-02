import { invoke } from "@tauri-apps/api/core";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { LocalToolHandler, LocalToolRequest } from "@/features/agents/tools/host";
import { loadRunEntry } from "@/features/agents/tools/run_contexts";
import { refuse } from "./api";
import { text } from "./args";
import { routedTool } from "./routing";

const UNAVAILABLE = "Files can't be reached from here.";

async function chatOf(request: LocalToolRequest) {
  const run = await loadRunEntry(request.runId).catch(() => null);
  if (!run?.conversationId)
    throw refuse("Only a chat's agent has a folder to fetch media into.", "not_allowed");
  return run;
}

const fetchMedia = routedTool("read", async (request, space) => {
  const itemId = text(request.input, "item_id", { max: 200 }).trim();
  if (!itemId) throw refuse("item_id is required");
  const gateway = spacesGateway.maybe();
  if (!gateway) throw refuse(UNAVAILABLE, "unavailable");
  const run = await chatOf(request);
  const file = await gateway.artifactFile(space.id, itemId);
  const path = await invoke<string>("chat_media_save", new Uint8Array(await file.arrayBuffer()), {
    headers: {
      "x-account": encodeURIComponent(run.account),
      "x-conversation": encodeURIComponent(run.conversationId),
      "x-file-name": encodeURIComponent(file.name),
    },
  });
  return { path, name: file.name, type: file.type, bytes: file.size };
});

export const mediaTools: Record<string, LocalToolHandler> = {
  "media.fetch": fetchMedia,
};
