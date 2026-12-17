import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import {
  Bell,
  FilePenLine,
  BookOpen,
  CalendarClock,
  ListChecks,
  ListTree,
  PanelsTopLeft,
  Bot,
  Puzzle,
  SquareTerminal,
  Waypoints,
  type LucideIcon,
} from "lucide-react";
import { glyphSize, MistyMark } from "@misty/ui";
import { AgentAvatar, defaultAgentOf, usePersonalAgentsStore } from "@/features/agents";
import { spaceWorkspaceToolFromRoute, type WorkspaceView } from "@/features/app-windows";
import { appIcons, spaceIcons } from "@misty/ui";
import { roomKinds } from "@/features/spaces";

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
  return <AgentAvatar agent={agent} glyph />;
}

export function WorkspaceTabIcon({ view }: { view?: WorkspaceView }) {
  if (!view) return null;
  if (view.placeholder || view.route === "/new") return <MistyMark size={glyphSize.standard} />;
  if (agentDraftRoute(view.route)) return <Glyph icon={FilePenLine} />;
  const url = new URL(view.route, "https://misty.local");
  const parts = url.pathname.split("/").filter(Boolean);
  const page = view.surfaceId === "home" ? parts[1] : parts[2];
  if (page === "terminal") return <Glyph icon={SquareTerminal} />;
  if (page === "workbench") return <Glyph icon={PanelsTopLeft} />;
  if (page === "activity") return <Glyph icon={Bell} />;
  if (page === "skills") return <Glyph icon={BookOpen} />;
  if (page === "automations") return <Glyph icon={CalendarClock} />;
  if (page === "agent-tasks") return <Glyph icon={ListChecks} />;
  if (page === "agent-threads") return <Glyph icon={ListTree} />;
  if (page === "plugins") return <Glyph icon={Puzzle} />;
  if (page === "hub") return <Glyph icon={Waypoints} />;
  if (view.surfaceId === "home") return <MistyMark size={glyphSize.standard} />;
  if (view.surfaceId === "agents") {
    const place = url.searchParams.get("view");
    if (!place) return <AgentTabFace agentId={url.searchParams.get("agent")} />;
    const icon = agentPlaces[place];
    return icon ? <Glyph icon={icon} /> : null;
  }
  if (view.surfaceId === "space") {
    if (!parts[1]) return <Glyph icon={spaceIcons.space} />;
    if (parts[2] === "ai") return <Glyph icon={Bot} />;
    if (parts[2] === "voice") return <Glyph icon={spaceIcons.voice} />;
    if (parts[2] === "docs") return <Glyph icon={spaceIcons.docs} />;
    if (parts[2] === "slides") return <Glyph icon={roomKinds.slides.icon} />;
    if (parts[2] === "sheets") return <Glyph icon={roomKinds.sheets.icon} />;
    if (parts[2] === "canvas") return <Glyph icon={roomKinds.canvas.icon} />;
    if (parts[2] === "whiteboard") return <Glyph icon={roomKinds.whiteboard.icon} />;
    const tool = spaceWorkspaceToolFromRoute(view.route);
    if (tool === "agents") return <Glyph icon={spaceIcons.agents} />;
    if (tool === "tasks") return <Glyph icon={spaceIcons.projects} />;
    if (tool === "artifacts") return <Glyph icon={spaceIcons.artifacts} />;
    return <Glyph icon={spaceIcons.channel} />;
  }
  return null;
}
