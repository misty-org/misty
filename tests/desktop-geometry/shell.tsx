import { DensityCheck } from "./density";
import { ControlCheck } from "./control_check";
import { SidebarCheck } from "./sidebar";
import { BotRows } from "./bot_rows";
import { useState } from "react";
import { createRoot } from "react-dom/client";
import {
  ArrowLeft,
  ArrowRight,
  Headphones,
  Mic,
  MessagesSquare,
  SquareKanban,
  MonitorUp,
  PanelLeft,
  Plus,
  PanelsTopLeft,
  PhoneOff,
  Smile,
  Video,
} from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  Button,
  PresenceFace,
  MemberRow,
  CallControl,
  CallDockCard,
  MenuItem,
  TerminalChatView,
  RailAudioControls,
  AppWorkspaceShell,
  StatusBarSurface,
  AppRail,
  RailModeMenu,
  IconButton,
  PaneFrame,
  TabStrip,
  WorkspaceToolbar,
  WorkingTreeToolbar,
  GitBranchPicker,
} from "@misty/ui";
import { RailAccount } from "../../src/desktop/shell/DesktopLayout/SidebarAccountBar";
import { dockingGeometry } from "../../src/desktop/shell/DesktopLayout/docking_geometry";
import "./shell.css";

const { frame } = dockingGeometry({ tabs: "left", navigation: "right", sideTabsWidth: 228 });
const metrics = Object.fromEntries(Object.entries(frame).filter(([key]) => key.startsWith("--")));

const tabs = ["Hub", "Terminal", "general"].map((label) => ({
  label,
  id: label,
  icon: <PanelsTopLeft />,
  closeLabel: "Close " + label,
}));
const select = (name: string) => {
  document.body.dataset.selected = name;
};
function Call({ active }: { active: boolean }) {
  if (!active) return null;
  return (
    <CallDockCard
      title="Marketing and planning weekly meeting"
      state="connected"
      line="Voice connected"
      onOpen={() => select("Call")}
    >
      <IconButton label="Camera">
        <Video />
      </IconButton>
      <IconButton label="Share">
        <MonitorUp />
      </IconButton>
      <IconButton label="React">
        <Smile />
      </IconButton>
      <IconButton label="Leave">
        <PhoneOff />
      </IconButton>
    </CallDockCard>
  );
}

function AccountStatus() {
  return (
    <div hidden data-profile-check="">
      <div data-shell-mode="workbench">
        <RailAccount side="left">
          <div data-account-island="" className="flex flex-col items-center gap-1">
            <IconButton label="Microphone">
              <Mic />
            </IconButton>
            <Button
              variant="quiet"
              className="size-8 p-0"
              aria-label="Account"
              aria-haspopup="menu"
              onClick={() => select("account")}
            >
              <PresenceFace presence="dnd" face="sm">
                <Avatar size="sm">
                  <AvatarFallback>A</AvatarFallback>
                </Avatar>
              </PresenceFace>
            </Button>
          </div>
        </RailAccount>
      </div>
      <div data-team-profiles="">
        <MemberRow
          avatar={
            <Avatar size="sm">
              <AvatarFallback>B</AvatarFallback>
            </Avatar>
          }
          presence="dnd"
          name="Betty"
        />
        {(["xs", "sm", "default", "lg", "xl"] as const).map((size) => (
          <PresenceFace key={size} presence="online" face={size}>
            <Avatar size={size}>
              <AvatarFallback>C</AvatarFallback>
            </Avatar>
          </PresenceFace>
        ))}
      </div>
    </div>
  );
}

function Audio({ side, active }: { side: "left" | "right"; active: boolean }) {
  return (
    <div data-audio={side + "-" + active} style={{ position: "fixed", bottom: 18, [side]: 0 }}>
      <RailAccount side={side}>
        <RailAudioControls call={<Call active={active} />}>
          <CallControl
            quiet
            label="Mute"
            menuLabel="Microphone settings"
            menu={<MenuItem label="Default input" onSelect={() => select("input")} />}
            onClick={() => select("Mute")}
          >
            <Mic />
          </CallControl>
          <CallControl
            quiet
            label="Deafen"
            menuLabel="Sound settings"
            menu={<MenuItem label="Default speakers" onSelect={() => select("output")} />}
            onClick={() => select("Deafen")}
          >
            <Headphones />
          </CallControl>
        </RailAudioControls>
      </RailAccount>
    </div>
  );
}

function ModeCheck() {
  const [mode, setMode] = useState<"workbench" | "terminal" | "humans">("workbench");
  return (
    <div
      data-shell-mode={mode}
      className="h-screen"
      onKeyDownCapture={(event) => {
        // An external shortcut can change modes while the pointer stays on the logo.
        if (event.key === "F6") setMode("workbench");
      }}
    >
      <AppRail
        side="left"
        pinned={["chat", "projects", "activity"]}
        onPinnedChange={() => {}}
        start={<RailModeMenu mode={mode} side="left" onModeChange={setMode} />}
        items={[
          { id: "chat", label: "Chats", icon: <MessagesSquare />, count: 2, onSelect: () => {} },
          { id: "projects", label: "Projects", icon: <SquareKanban />, active: true, onSelect: () => {} },
          { id: "activity", label: "Activity", icon: <MonitorUp />, onSelect: () => {} },
        ]}
        end={
          <RailAccount side="left">
            <div data-account-island="" className="flex flex-col items-center">
              <IconButton label="Mute"><Mic /></IconButton>
              <IconButton label="Deafen"><Headphones /></IconButton>
            </div>
          </RailAccount>
        }
      />
    </div>
  );
}
const root = document.getElementById("root")!;
createRoot(root).render(
  root.hasAttribute("data-density-check") ? (
    <DensityCheck />
  ) : root.hasAttribute("data-control-check") ? (
    <ControlCheck />
  ) : root.hasAttribute("data-mode-check") ? (
    <ModeCheck />
  ) : (
    <>
      <BotRows />
      <AccountStatus />
      <div hidden data-review="">
        <WorkingTreeToolbar
          branch={
            <GitBranchPicker
              branch={"feature/" + "long".repeat(30)}
              load={async () => ({ current: null, head: "", branches: [] })}
              onPick={() => {}}
            />
          }
          ahead={123}
          behind={45}
          busy={false}
          tree={false}
          scope="all"
          query="src"
          onScope={(scope) => select(scope)}
          onQuery={select}
          onTree={() => select("tree")}
          onHistory={() => select("history")}
          onPullRequests={() => select("prs")}
          onIssues={() => select("issues")}
          onPull={() => select("pull")}
          onPush={() => select("push")}
          onWeb={() => select("web")}
          onRefresh={() => select("refresh")}
        />
      </div>
      <Audio side="left" active={false} />
      <Audio side="left" active={true} />
      <Audio side="right" active={false} />
      <Audio side="right" active={true} />

      <AppWorkspaceShell
        side="left"
        className="h-40"
        statusBar={
          <StatusBarSurface
            style={{ gridRow: 4, gridColumn: "1 / -1" }}
            start={<Button size="sm" icon={Smile}>Usage</Button>}
            end={<IconButton size="sm" label="Panel"><PanelLeft /></IconButton>}
          />
        }
        style={metrics}
        data-shell-mode="workbench"
        navigation={
          <div className="misty-sidebar-drawer" style={{ gridRow: 3, gridColumn: 1 }}>
            <PaneFrame railSide="left" joinedSide="right" className="h-full w-48">
              <div data-page-start="" />
            </PaneFrame>
          </div>
        }
        header={
          <WorkspaceToolbar
            gridColumn="1 / -1"
            clearsLights
            sidebarButton={
              <IconButton label="Hide the sidebar">
                <PanelLeft />
              </IconButton>
            }
            history={
              <div className="flex gap-0.5" data-browser-toolbar>
                <IconButton label="Back">
                  <ArrowLeft />
                </IconButton>
                <IconButton label="Forward">
                  <ArrowRight />
                </IconButton>
              </div>
            }
            onSearch={() => select("Search")}
          >
            <TabStrip
              label="Open pages"
              tabs={tabs}
              active="Hub"
              onSelect={select}
              onClose={select}
              windowEdge
              after={
                <IconButton label="New tab">
                  <Plus />
                </IconButton>
              }
            />
          </WorkspaceToolbar>
        }
      >
        <PaneFrame joinedSide="left" style={{ gridRow: 3, gridColumn: 2 }}>
          <div data-page-start="" />
        </PaneFrame>
      </AppWorkspaceShell>
      <div style={{ width: 225, height: 360 }}>
        <TerminalChatView
          title="Review customer changes to search and archived notes"
          agent="Codex"
          messages={[{ role: "user", text: "Review this project." }]}
          onTerminal={() => select("Terminal")}
        />
      </div>
      <SidebarCheck />
    </>
  ),
);
