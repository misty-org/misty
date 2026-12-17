import { useState } from "react";
import { Bell, Keyboard, Layers, Settings } from "lucide-react";
import {
  AppRail,
  AppWorkspaceShell,
  Button,
  CustomizableBar,
  IconButton,
  FramedPage,
  MenuTrigger,
  PaneFrame,
  Popover,
  PopoverContent,
  RailModeMenu,
  StatusBarSurface,
  Surface,
} from "@misty/ui";
import { SidebarDrawer } from "../../src/desktop/shell/DesktopLayout/SidebarDrawer";
import { dockingGeometry } from "../../src/desktop/shell/DesktopLayout/docking_geometry";
import { MistyPanelDock } from "../../src/features/agents/panel/MistyPanelDock";
import { ChatPanelFrame, ChatPanelBar } from "../../src/features/spaces/chat/ChatPanelFrame";
import type { SpaceConversation } from "../../src/features/spaces/api/dto/entities";
import { HubWorkspaceLayout } from "../../src/features/spaces/hub/HubWorkspaceLayout";
import { useSidebarCollapsedStore } from "../../src/shell/sidebar_collapsed";

export function SidebarCheck() {
  const [side, setSide] = useState<"left" | "right">("left");
  const [autoHide, setAutoHide] = useState(false);
  const [showStatus, setShowStatus] = useState(true);
  const [railOnly, setRailOnly] = useState(false);
  const closed = useSidebarCollapsedStore((state) => state.collapsed);
  const collapsed = closed || railOnly;
  const close = () => {
    document.body.dataset.chatAction = "close";
  };
  const chatBar = (
    <ChatPanelBar
      conversations={[
        { id: "general", kind: "text", title: "Long name ".repeat(16) } as SpaceConversation,
      ]}
      selected="general"
      onSelect={() => {}}
      onOpen={() => {
        document.body.dataset.chatAction = "open";
      }}
      onClose={close}
    />
  );
  const left = side === "left";
  const opposite = left ? "right" : "left";
  const { frame } = dockingGeometry({ tabs: side, navigation: opposite, sideTabsWidth: 276 });
  const metrics = Object.fromEntries(Object.entries(frame).filter(([key]) => key.startsWith("--")));
  return (
    <div data-sidebar-check="" hidden className="h-screen">
      <AppWorkspaceShell
        side={side}
        style={metrics}
        data-shell-mode="workbench"
        statusBar={
          showStatus && (
            <StatusBarSurface
              style={{ gridColumn: "1 / -1", gridRow: 4 }}
              usage={<Button>Usage</Button>}
              end={
                <CustomizableBar
                  label="Window bar end"
                  axis="x"
                  contextMenu={false}
                  items={{
                    host: { label: "Host", node: <Button>Misty Cloud</Button> },
                    keys: {
                      label: "Keys",
                      node: (
                        <IconButton label="Keys">
                          <Keyboard />
                        </IconButton>
                      ),
                    },
                  }}
                  layout={{ order: ["host", "keys"], hidden: [] }}
                  onChange={() => {}}
                  onReset={() => {}}
                />
              }
              attention={
                <IconButton label="Alerts">
                  <Bell />
                </IconButton>
              }
            />
          )
        }
        header={
          <>
            <PaneFrame data-shell-edge="" aria-hidden railSide={side} />
            <div style={{ gridRow: 2, gridColumn: "1 / -1" }}>
              <button onClick={() => useSidebarCollapsedStore.getState().toggle()}>Fold</button>
              <button onClick={() => setSide(opposite)}>Mirror</button>
              <button onClick={() => setAutoHide(!autoHide)}>Auto-hide</button>
              <button onClick={() => setRailOnly(!railOnly)}>Rail only</button>
              <button onClick={() => setShowStatus(!showStatus)}>Status</button>
            </div>
          </>
        }
        navigation={
          <SidebarDrawer
            side={side}
            railOnly={railOnly}
            gridColumn={left ? 1 : 2}
            rail={
              <AppRail
                side={side}
                autoHide={autoHide}
                start={<RailModeMenu mode="workbench" side={side} onModeChange={() => {}} />}
                space={
                  collapsed && (
                    <Popover>
                      <MenuTrigger kind="popover" label="Switch Space" iconOnly icon={Layers} />
                      <PopoverContent side={left ? "right" : "left"}>Space picker</PopoverContent>
                    </Popover>
                  )
                }
                items={[{ id: "home", icon: <Layers />, label: "Home", onSelect() {} }]}
                pinned={["home"]}
                onPinnedChange={() => {}}
                end={
                  <div data-rail-account="" className="flex justify-center">
                    <IconButton label="Settings">
                      <Settings />
                    </IconButton>
                  </div>
                }
              />
            }
          >
            <header className="misty-workspace-tabs flex w-full flex-col">
              <PaneFrame railSide={side} joinedSide={opposite} className="flex-1">
                <button data-sidebar-search="">Search</button>
              </PaneFrame>
            </header>
          </SidebarDrawer>
        }
      >
        <PaneFrame
          className="flex min-h-0 min-w-0"
          role="tabpanel"
          style={{ gridRow: 3, gridColumn: left ? 2 : 1 }}
          railSide={collapsed ? side : undefined}
          joinedSide={collapsed ? undefined : side}
        >
          <div className="flex min-h-0 min-w-0 flex-1" data-workspace-pane="">
            <HubWorkspaceLayout
              spaceId="fixture"
              activeWorkspace={{
                id: "test",
                name: "Fixture",
                panes: [
                  { key: "a", kind: "projects" },
                  { key: "b", kind: "devices" },
                ],
              }}
              renderPane={(pane) => (
                <Surface tone="page" data-hub-pane={pane.key} className="h-full flex-1">
                  {pane.key}
                </Surface>
              )}
            />
          </div>
          <MistyPanelDock
            views={["chat"]}
            chat={
              <ChatPanelFrame onClose={close}>
                <FramedPage toolbar={chatBar}>Everyone</FramedPage>
              </ChatPanelFrame>
            }
          />
        </PaneFrame>
      </AppWorkspaceShell>
    </div>
  );
}
