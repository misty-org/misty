import type { LucideIcon } from "lucide-react";
import { AgentAvatar, defaultAgentOf, usePersonalAgentsStore } from "@/features/agents";
import { spaceWorkspaceToolFromRoute, type WorkspaceView } from "@/features/app-windows";
import { catalogLogoUrl, useRegistryApps } from "@/features/spaces";
import { AppLogoImage, appIcons, spaceIcons } from "@misty/ui";

const agentPlaces: Record<string, LucideIcon> = {
  memory: appIcons.memory,
};

function decoded(part: string | undefined): string {
  try {
    return decodeURIComponent(part ?? "");
  } catch {
    return "";
  }
}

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

function AppTabLogo({ appId }: { appId: string }) {
  const entry = useRegistryApps().find((item) => item.id === appId);
  if (!entry) return null;
  return (
    <AppLogoImage
      src={catalogLogoUrl(entry) || undefined}
      name={entry.name}
      size="tab"
      render={entry.icon_render}
      crop={entry.icon_crop}
    />
  );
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
    if (parts[2] === "app") return <AppTabLogo appId={decoded(parts[3])} />;
    if (parts[2] === "voice") return <Glyph icon={spaceIcons.voice} />;
    const tool = spaceWorkspaceToolFromRoute(view.route);
    if (tool === "explore") return <Glyph icon={spaceIcons.explore} />;
    if (tool === "tasks") return <Glyph icon={spaceIcons.projects} />;
    if (tool === "artifacts") return <Glyph icon={spaceIcons.artifacts} />;
    return <Glyph icon={spaceIcons.channel} />;
  }
  return null;
}
