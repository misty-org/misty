// WorkspaceTabBar receives deterministic local state. No profile, webview,
// network, shortcuts or avatar reads enter the isolated page.
import { Avatar, AvatarFallback, IconButton } from "@misty/ui";
import { ArrowLeft, ArrowRight, Plus, SquareTerminal } from "lucide-react";

const tabs = ["Terminal", "Hub", "general"].map((label) => ({
  id: label,
  root: [{ id: label, route: "/home/" + label.toLowerCase() }],
}));
type Tab = (typeof tabs)[number];
const layout = { tabs, activeTabId: "Terminal" };
export const layoutTabs = () => tabs;
export const tabLabel = (tab: Tab) => tab.id;
export const activeLayoutView = (tab: Tab) => tab.root[0];
export const dockTreeViews = (root: Tab["root"]) => root;
export const isEmptyTab = () => false;
export const useWorkspaceStore = Object.assign(
  (select: (state: { layout: typeof layout }) => unknown) => select({ layout }),
  { getState: () => ({ layout }) },
);
export const useSearchDialog = { getState: () => ({ setOpen: () => {} }) };
export const useWindowSpace = () => ({ id: "fixture" });
export const useSpacesStore = (select: (state: unknown) => unknown) =>
  select({
    presenceBySpace: {
      fixture: document.getElementById("root")?.hasAttribute("data-presence")
        ? Array.from({ length: 12 }, (_, i) => ({ user_id: "sample-" + i, place: "hub" }))
        : [],
    },
    membersBySpace: {
      fixture: Array.from({ length: 12 }, (_, i) => ({
        user_id: "sample-" + i,
        name: "A person with a long display name " + i,
      })),
    },
  });
export const useUserStore = (select: (state: unknown) => unknown) =>
  select({ accountId: "fixture" });
export const useAgentPaceStore = () => ({});
export const useMemberPicture = () => undefined;
export const usePageMedia = () => ({});
export const usePlayingSources = () => [];
export const artifactIdFromRoute = () => undefined;
export const avatarOutline = () => undefined;
export const personInitials = () => "A";
export const platform = () => "macos";
export const setViewingPlace = () => {};
export const setPageMuted = () => {};
export const openWorkspaceRoute = (route: string) => {
  document.body.dataset.route = route;
};
export const preloadWorkspaceSurface = () => {};
export const windowsCaptionSlotId = "caption";
export const GroupMenu = () => null;
export const TabMenu = () => null;
// The offline page has neither a tab menu nor a profile command registry.
// The real tab bar still lays out its tabs, controls and terminal title slot.
export const useWorkspaceTabRename = () => ({
  open: () => false,
  dialog: null,
  shortcut: "",
});
export const SidebarButton = () => null;
export const WorkspaceTabIcon = () => <SquareTerminal />;
export const NewTabButton = () => (
  <IconButton label="New tab">
    <Plus />
  </IconButton>
);
export const ChatAvatar = () => (
  <Avatar size="xs">
    <AvatarFallback>A</AvatarFallback>
  </Avatar>
);
export function SidebarNav() {
  return (
    <div className="flex items-center gap-0.5" data-browser-toolbar data-sidebar>
      <IconButton label="Back">
        <ArrowLeft />
      </IconButton>
      <IconButton label="Forward">
        <ArrowRight />
      </IconButton>
    </div>
  );
}
