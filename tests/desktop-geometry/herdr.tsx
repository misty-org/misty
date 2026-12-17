import { useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  Headphones,
  House,
  Layers,
  Mic,
  MonitorUp,
  PhoneOff,
  PictureInPicture2,
  Settings,
  Smile,
  Video,
} from "lucide-react";
import {
  AppRail,
  AppWorkspaceShell,
  Avatar,
  AvatarFallback,
  Button,
  CallControl,
  CallDockCard,
  IconButton,
  MenuItem,
  PaneFrame,
  Popover,
  PopoverContent,
  PopoverTrigger,
  PresenceFace,
  RailAudioControls,
  RailModeMenu,
  StatusBarSurface,
  TerminalTitleSlot,
  TooltipProvider,
} from "@misty/ui";
import { RailAccount } from "../../src/desktop/shell/DesktopLayout/SidebarAccountBar";
import { WorkspaceTabBar } from "../../src/desktop/shell/DesktopLayout/WorkspaceTabBar";
import { SidebarDrawer } from "../../src/desktop/shell/DesktopLayout/SidebarDrawer";
import { TopEdge } from "../../src/desktop/shell/DesktopLayout/TopEdge";
import { dockingGeometry } from "../../src/desktop/shell/DesktopLayout/docking_geometry";
import { desktopTitlebarNavigationGeometry } from "../../src/desktop/shell/DesktopLayout/styles";
import { useMergedTitlebar } from "../../src/desktop/shell/DesktopLayout/use_merged_titlebar";
import { HerdrTerminal } from "../../src/features/agents/context-panel/terminal/HerdrTerminal";
import "./herdr.css";

const noop = () => {};
const root = document.getElementById("root")!;
const side = root.hasAttribute("data-right") ? "right" : "left";
const left = side === "left";
const { frame } = dockingGeometry({
  tabs: side,
  navigation: left ? "right" : "left",
  sideTabsWidth: 276,
});
const metrics = Object.fromEntries(Object.entries(frame).filter(([key]) => key.startsWith("--")));

// Exercise the compact account stack in the same scrolling lane as the
// Space picker. At high zoom both the rail and the active call must scroll.
function ActiveCallAccount() {
  const select = (label: string) => () => {
    document.body.dataset.railAction = label;
  };
  const call = (
    <CallDockCard
      title="Design"
      state="connected"
      line="Voice connected"
      onOpen={select("Return to call")}
    >
      <IconButton label="Camera" onClick={select("Camera")}>
        <Video />
      </IconButton>
      <IconButton label="Share" onClick={select("Share")}>
        <MonitorUp />
      </IconButton>
      <IconButton label="React" onClick={select("React")}>
        <Smile />
      </IconButton>
      <IconButton label="Leave" onClick={select("Leave")}>
        <PhoneOff />
      </IconButton>
    </CallDockCard>
  );
  return (
    <RailAccount side={side} call={call}>
      <div data-account-island="" className="flex flex-col items-center gap-1">
        <div className="flex flex-col items-center gap-0.5">
          <IconButton label="Settings" onClick={select("Settings")}>
            <Settings />
          </IconButton>
          <RailAudioControls call={call}>
            <CallControl
              quiet
              label="Deafen"
              menu={<MenuItem label="Default output" onSelect={noop} />}
              onClick={select("Deafen")}
            >
              <Headphones />
            </CallControl>
            <CallControl
              quiet
              label="Mute"
              menu={<MenuItem label="Default input" onSelect={noop} />}
              onClick={select("Mute")}
            >
              <Mic />
            </CallControl>
          </RailAudioControls>
        </div>
        <Button
          variant="quiet"
          className="size-8 p-0"
          aria-label="Account"
          aria-haspopup="menu"
          onClick={select("Account")}
        >
          <PresenceFace presence="online" face="sm">
            <Avatar size="sm">
              <AvatarFallback>A</AvatarFallback>
            </Avatar>
          </PresenceFace>
        </Button>
      </div>
    </RailAccount>
  );
}

function HerdrFixture() {
  const [slot, setSlot] = useState<HTMLDivElement | null>(null);
  const host = useRef(root);
  // ModeTerminal keys the local workspace by account, profile, window and
  // Space. Exercise that exact remount boundary with isolated test identities.
  const [space, setSpace] = useState("space");
  const scope = JSON.stringify(["test", "test", "window", space]);
  useLayoutEffect(() => {
    const observer = new MutationObserver(() =>
      setSpace(root.dataset.space === "other" ? "other" : "space"),
    );
    observer.observe(root, { attributes: true, attributeFilter: ["data-space"] });
    return () => observer.disconnect();
  }, []);
  // Widths below the native 640px minimum model increased webview zoom.
  const zoom = () => Math.max(1, 640 / window.innerWidth);
  const [scale, setScale] = useState(zoom);
  useLayoutEffect(() => {
    const resize = () => setScale(zoom());
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  useMergedTitlebar(host, side, true, desktopTitlebarNavigationGeometry(scale).left, 0, left);
  return (
    <TooltipProvider>
      <AppWorkspaceShell
        side={side}
        className="h-screen"
        style={metrics}
        data-shell-mode="terminal"
        data-rail-only=""
        header={
          <>
            <PaneFrame data-shell-edge="" aria-hidden railSide={side} />
            <TopEdge gridColumn={left ? 2 : 1} side={side} />
            <WorkspaceTabBar
              side={side}
              gridColumn="1 / -1"
              railOnly
              onOpen={noop}
              onClosed={noop}
              terminalTools={<TerminalTitleSlot ref={setSlot} />}
            />
          </>
        }
        navigation={
          <SidebarDrawer
            side={side}
            railOnly
            gridColumn={left ? 1 : 2}
            rail={
              <AppRail
                side={side}
                start={<RailModeMenu mode="terminal" side={side} onModeChange={noop} />}
                space={
                  <Popover>
                    <PopoverTrigger asChild>
                      <IconButton label="Switch Space, A very long Space name across the entire team">
                        <Layers />
                      </IconButton>
                    </PopoverTrigger>
                    <PopoverContent
                      side={left ? "right" : "left"}
                      align="start"
                      aria-label="Switch Space"
                    >
                      Current Space
                    </PopoverContent>
                  </Popover>
                }
                end={root.hasAttribute("data-presence") ? <ActiveCallAccount /> : undefined}
                pinned={["home"]}
                items={[{ id: "home", icon: <House />, label: "Home", onSelect: noop }]}
                onPinnedChange={noop}
              />
            }
          >
            {null}
          </SidebarDrawer>
        }
        statusBar={
          <StatusBarSurface style={{ gridColumn: "1 / -1", gridRow: 4 }} start="Terminal" />
        }
      >
        <PaneFrame
          role="tabpanel"
          className="relative flex min-h-0 min-w-0"
          railSide={side}
          style={{ gridColumn: left ? 2 : 1, gridRow: 3 }}
        >
          <div className="relative z-[1] min-h-0 min-w-0 flex-1">
            <HerdrTerminal
              key={scope}
              scope={scope}
              titleSlot={slot}
              onChooseComputer={() => {
                document.body.dataset.action = "computer";
              }}
              workbenchAction={
                <IconButton
                  label="Continue in Workbench"
                  onClick={() => {
                    document.body.dataset.action = "workbench";
                  }}
                >
                  <PictureInPicture2 />
                </IconButton>
              }
            />
          </div>
          {root.hasAttribute("data-split") && <aside data-chat-pane="" style={{ width: 360 }} />}
        </PaneFrame>
      </AppWorkspaceShell>
    </TooltipProvider>
  );
}
createRoot(root).render(<HerdrFixture />);
