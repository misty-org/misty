import { getCurrentWindow } from "@tauri-apps/api/window";
import { notify } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { spaceWindow, useWorkspaceStore, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { agentThreadPath } from "@/features/agents/channel-threads/thread_route";
import { findThreadPlace } from "@/features/agents/channel-threads/thread_store";
import { agentChannels, findAgentThread, knownAgentChannel } from "./agent_channel";
import { offerPrivateChannel } from "./offer_private_channel";

function openInWindow(route: string) {
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  if (hasTauriInternals()) {
    const window = getCurrentWindow();
    void window
      .show()
      .then(() => window.setFocus())
      .catch(() => undefined);
  }
  const workspace = useWorkspaceStore.getState();
  const view = workspace.openDestination(surface);
  if (view.route !== route) workspace.updateViewRoute(view.id, route, true);
}

export function agentThreadRoute(agentId: string, threadId?: string): string | undefined {
  const place = threadId ? findThreadPlace(threadId) : undefined;
  if (place) return agentThreadPath(place.spaceId, place.channelId, place.threadId);
  if (threadId) return undefined;
  const channel = knownAgentChannel(agentId);
  return channel ? agentThreadPath(channel.spaceId, channel.channelId) : undefined;
}

export async function resolveAgentThreadRoute(
  agentId: string,
  threadId?: string,
): Promise<string | undefined> {
  const known = agentThreadRoute(agentId, threadId);
  if (known || !agentId) return known;
  if (threadId) {
    const place = await findAgentThread(agentId, threadId);
    if (place) return agentThreadPath(place.spaceId, place.channelId, place.threadId);
  }
  const channel = (await agentChannels(agentId))[0];
  return channel ? agentThreadPath(channel.spaceId, channel.channelId) : undefined;
}

export function openAgentThread(agentId: string, threadId?: string, open = openInWindow) {
  const session = readAPISessionGeneration();
  const side = spaceWindow().key;
  const current = () => session === readAPISessionGeneration() && side === spaceWindow().key;
  void resolveAgentThreadRoute(agentId, threadId)
    .then((route) => {
      if (!current()) return;
      if (route) open(route);
      else if (threadId || !offerPrivateChannel(agentId, open)) {
        notify({ message: "This agent has no agent channel you can open." });
      }
    })
    .catch((error: unknown) => {
      if (current())
        notify({ message: error instanceof Error ? error.message : String(error), tone: "error" });
    });
}
