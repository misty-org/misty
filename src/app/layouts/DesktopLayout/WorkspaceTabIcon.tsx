import type { LucideIcon } from "lucide-react";
import { AgentAvatar, defaultAgentOf, usePersonalAgentsStore } from "@/features/agents";
import { spaceWorkspaceToolFromRoute, type WorkspaceView } from "@/features/app-windows";
import { appIcons, spaceIcons } from "@misty/ui";

const agentPlaces: Record<string, LucideIcon> = {
  memory: appIcons.memory,
};

function Glyph({ icon: Icon }: { icon: LucideIcon }) {
  return <Icon aria-hidden="true" />;
}

function AgentTabFace({ agentId }: { agentId: string | null }) {
  const agent = usePersonalAgentsStore((state) =>
    agentId
      ? state.agents.find((item) => item.id === agentId)
      : (state.agents.find(
          (item) => item.id === state.selected.global && item.enabled && !item.system_managed,
        ) ??
        state.agents.find((item) => item.engine && item.enabled) ??
        defaultAgentOf(state.agents)),
  );
  return <AgentAvatar agent={agent} size="xs" />;
}

export function WorkspaceTabIcon({ view }: { view?: WorkspaceView }) {
  if (!view || view.placeholder) return null;
  const url = new URL(view.route, "https://misty.local");
  const parts = url.pathname.split("/").filter(Boolean);
  if (view.surfaceId === "agents") {
    const place = url.searchParams.get("view");
    if (!place) return <AgentTabFace agentId={url.searchParams.get("agent")} />;
    const icon = agentPlaces[place];
    return icon ? <Glyph icon={icon} /> : null;
  }
  if (view.surfaceId === "space") {
    if (!parts[1]) return <Glyph icon={spaceIcons.space} />;
    if (parts[2] === "voice") return <Glyph icon={spaceIcons.voice} />;
    if (parts[2] === "docs") return <Glyph icon={spaceIcons.docs} />;
    const tool = spaceWorkspaceToolFromRoute(view.route);
    if (tool === "tasks") return <Glyph icon={spaceIcons.projects} />;
    if (tool === "artifacts") return <Glyph icon={spaceIcons.artifacts} />;
    return <Glyph icon={spaceIcons.channel} />;
  }
  return null;
}
