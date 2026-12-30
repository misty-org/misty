import {
  ArchiveRestore,
  FolderPlus,
  FolderSearch,
  History,
  ListChecks,
  ListFilter,
  Plus,
  Search,
  Server,
  SquarePen,
  Users,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  Button,
  ButtonStack,
  Text,
} from "@misty/ui";
import { spaceWindow, type WorkspaceView } from "@/features/app-windows";
import { restoreBuildThread, type BuildThread } from "./build_threads";
import { openBuildHistoryDialog } from "./BuildHistoryDialog";
import { openChatSearchDialog } from "./ChatSearchDialog";
import { changeBuildListView, type useBuildListView } from "./list/list_view";
import { ArchivedSharedMenu, type useSharedRows } from "./shared/SharedRows";
import { shareWorkspace } from "./shared/shared_actions";
import { sharedHere } from "./shared/shared_native";
import { discoverNestedRepos } from "./workspaces_helpers";

/** The buttons beside the heading of Build's list. */
export function BuildSidebarTools({
  scope,
  view,
  archivedThreads,
  archivedShared,
  onNewThread,
  onAddProject,
  onAddFolderElsewhere,
  onSelectChats,
  onOpenThread,
  onOpen,
}: {
  scope: string;
  view: ReturnType<typeof useBuildListView>;
  archivedThreads: readonly BuildThread[];
  archivedShared: ReturnType<typeof useSharedRows>["archived"];
  onNewThread?: () => void;
  onAddProject(): void;
  onAddFolderElsewhere(): void;
  onSelectChats(): void;
  onOpenThread(thread: BuildThread): void;
  onOpen(view: WorkspaceView): void;
}) {
  return (
    <>
      {onNewThread ? (
        <IconButton label="New thread" onClick={onNewThread}>
          <SquarePen />
        </IconButton>
      ) : null}
      <IconButton label="Search all chats" onClick={() => openChatSearchDialog()}>
        <Search />
      </IconButton>
      <IconButton label="Build history" onClick={() => openBuildHistoryDialog()}>
        <History />
      </IconButton>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="View">
            <ListFilter />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <MenuCheckItem
            label="Group by project"
            checked={view.group === "folder"}
            closeOnSelect
            onCheckedChange={() => changeBuildListView(scope, { group: "folder" })}
          />
          <MenuCheckItem
            label="Group by state"
            checked={view.group === "state"}
            closeOnSelect
            onCheckedChange={() => changeBuildListView(scope, { group: "state" })}
          />
          <MenuSeparator />
          <MenuCheckItem
            label="Show chats from automations"
            checked={view.automations}
            onCheckedChange={(automations) => changeBuildListView(scope, { automations })}
          />
          <MenuSeparator />
          <MenuItem icon={ListChecks} label="Select chats" onSelect={onSelectChats} />
        </DropdownMenuContent>
      </DropdownMenu>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Add project">
            <Plus />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <MenuItem icon={FolderPlus} label="Add project" onSelect={onAddProject} />
          <MenuItem
            icon={Server}
            label="Add folder on another computer"
            onSelect={onAddFolderElsewhere}
          />
          <MenuItem
            icon={FolderSearch}
            label="Discover nested repos"
            onSelect={() => void discoverNestedRepos(scope, () => {})}
          />
          {sharedHere.available() && spaceWindow().spaceId ? (
            <>
              <MenuSeparator />
              <MenuItem
                icon={Users}
                label="New shared workspace"
                onSelect={() => shareWorkspace()}
              />
            </>
          ) : null}
          {archivedThreads.length > 0 ? (
            <>
              <MenuSeparator />
              <MenuSubmenu label="Archived threads" icon={ArchiveRestore}>
                {archivedThreads.map((item) => (
                  <MenuItem
                    key={item.id}
                    label={item.title}
                    onSelect={() => {
                      restoreBuildThread(scope, item.id);
                      onOpenThread(item);
                    }}
                  />
                ))}
              </MenuSubmenu>
            </>
          ) : null}
          <ArchivedSharedMenu archived={archivedShared} onOpen={onOpen} />
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}

/** What stands in the list before there is a project. */
export function BuildSidebarEmpty({ onAddProject }: { onAddProject?(): void }) {
  return (
    <div className="flex flex-col gap-3 px-2 py-4">
      <Text size="meta" tone="muted" wrap>
        Add a project to start building with agents.
      </Text>
      {onAddProject ? (
        <ButtonStack>
          <Button variant="secondary" icon={FolderPlus} onClick={onAddProject}>
            Add project
          </Button>
        </ButtonStack>
      ) : null}
    </div>
  );
}
