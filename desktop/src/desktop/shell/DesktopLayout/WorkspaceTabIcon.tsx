import {
  BookOpen,
  Bot,
  CalendarClock,
  CalendarDays,
  Folder,
  Globe,
  Hammer,
  MessagesSquare,
  PanelsTopLeft,
  Waypoints,
  type LucideIcon,
} from "lucide-react";
import { glyphSize, MistyMark } from "@misty/ui";
import {
  desktopPageFromRoute,
  spaceWorkspaceToolFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import { spaceIcons } from "@misty/ui";
import { roomKinds } from "@/features/spaces";

function Glyph({ icon: Icon }: { icon: LucideIcon }) {
  return <Icon aria-hidden="true" />;
}

export function WorkspaceTabIcon({ view }: { view?: WorkspaceView }) {
  if (!view) return null;
  if (view.placeholder || view.route === "/new") return <MistyMark size={glyphSize.standard} />;
  const parts = new URL(view.route, "https://misty.local").pathname.split("/").filter(Boolean);
  const page = desktopPageFromRoute(view.route);
  if (page === "bots") return <Glyph icon={Bot} />;
  if (page === "automations") return <Glyph icon={CalendarClock} />;
  if (page === "workbench") return <Glyph icon={Hammer} />;
  if (page === "skills") return <Glyph icon={BookOpen} />;
  if (page === "agent-tasks") return <Glyph icon={PanelsTopLeft} />;
  if (page === "calendar") return <Glyph icon={CalendarDays} />;
  if (page === "browser") return <Glyph icon={Globe} />;
  if (page === "files") return <Glyph icon={Folder} />;
  if (page === "hub") return <Glyph icon={Waypoints} />;
  if (view.surfaceId === "chats") return <Glyph icon={MessagesSquare} />;
  if (view.surfaceId === "agents") return <Glyph icon={spaceIcons.agents} />;
  if (view.surfaceId === "space") {
    if (!parts[1]) return <Glyph icon={spaceIcons.space} />;
    if (parts[2] === "voice") return <Glyph icon={spaceIcons.voice} />;
    if (parts[2] === "docs") return <Glyph icon={spaceIcons.docs} />;
    if (parts[2] === "slides") return <Glyph icon={roomKinds.slides.icon} />;
    if (parts[2] === "sheets") return <Glyph icon={roomKinds.sheets.icon} />;
    if (parts[2] === "page" || parts[2] === "canvas") return <Glyph icon={roomKinds.page.icon} />;
    if (parts[2] === "whiteboard") return <Glyph icon={roomKinds.whiteboard.icon} />;
    const tool = spaceWorkspaceToolFromRoute(view.route);
    if (tool === "agents") return <Glyph icon={spaceIcons.agents} />;
    if (tool === "tasks") return <Glyph icon={spaceIcons.projects} />;
    if (tool === "artifacts") return <Glyph icon={spaceIcons.artifacts} />;
    return <Glyph icon={spaceIcons.channel} />;
  }
  return null;
}
