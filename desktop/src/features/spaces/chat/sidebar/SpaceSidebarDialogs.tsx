import { CheckCheck, Clock, Compass, Eye, EyeOff, FolderPlus, ListChecks } from "lucide-react";
import {
  CountMark,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  NavRow,
  NavRowLabel,
  RenameItemDialog,
  RowActions,
  RowTools,
} from "@misty-ui/desktop";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { BrowseChannelsDialog } from "./BrowseChannelsDialog";
import { DraftsAndScheduledDialog } from "./DraftsAndScheduledDialog";
import { ChannelsAndRolesDialog } from "@/features/spaces/chat/components/SpaceWelcomeBanner";
import { sidebarMarkSlotClass } from "./styles";

export function SpaceSidebarTopRows(props: {
  hideMuted: boolean;
  hasOnboarding: boolean;
  draftCount: number;
  onBrowse: () => void;
  onMarkAllRead: () => void;
  onNewSection: () => void;
  onToggleHideMuted: () => void;
  onOpenOnboarding: () => void;
  onOpenDrafts: () => void;
}) {
  return (
    <>
      <div className="group/row relative flex items-center">
        <NavRow className="flex-1 gap-(--ui-row-gap)" onClick={props.onBrowse}>
          <span className={sidebarMarkSlotClass}>
            <Compass aria-hidden="true" />
          </span>
          <NavRowLabel className="flex-1">Browse channels</NavRowLabel>
        </NavRow>
        <RowTools reveal="cover" ground="chrome">
          <RowActions label="Sidebar options">
            {() => (
              <>
                <MenuItem
                  icon={CheckCheck}
                  label="Mark Space as read"
                  onSelect={props.onMarkAllRead}
                />
                <MenuItem icon={FolderPlus} label="New section" onSelect={props.onNewSection} />
                <MenuSeparator />
                <MenuCheckItem
                  icon={props.hideMuted ? Eye : EyeOff}
                  label="Hide muted channels"
                  checked={props.hideMuted}
                  closeOnSelect
                  onCheckedChange={props.onToggleHideMuted}
                />
              </>
            )}
          </RowActions>
        </RowTools>
      </div>
      {props.hasOnboarding ? (
        <NavRow className="gap-(--ui-row-gap)" onClick={props.onOpenOnboarding}>
          <span className={sidebarMarkSlotClass}>
            <ListChecks aria-hidden="true" />
          </span>
          <NavRowLabel className="flex-1">Channels &amp; roles</NavRowLabel>
        </NavRow>
      ) : null}
      <NavRow className="gap-(--ui-row-gap)" onClick={props.onOpenDrafts}>
        <span className={sidebarMarkSlotClass}>
          <Clock aria-hidden="true" />
        </span>
        <NavRowLabel className="flex-1">Drafts &amp; scheduled</NavRowLabel>
        <CountMark count={props.draftCount} label={`${props.draftCount} drafts`} />
      </NavRow>
    </>
  );
}

export function SpaceSidebarDialogs(props: {
  spaceId: string;
  generalName: string;
  conversations: SpaceConversation[];
  currentUserId?: string;
  browseOpen: boolean;
  setBrowseOpen(next: boolean): void;
  draftsOpen: boolean;
  setDraftsOpen(next: boolean): void;
  onboardingOpen: boolean;
  setOnboardingOpen(next: boolean): void;
  sectionDialog: { mode: "create" | "rename"; id?: string; name?: string } | null;
  setSectionDialog(next: { mode: "create" | "rename"; id?: string; name?: string } | null): void;
  onOpenChannel(channel: SpaceConversation): void;
  onNavigate(path: string): void;
  onSaveSection(mode: "create" | "rename", name: string, id?: string): Promise<void>;
}) {
  return (
    <>
      <BrowseChannelsDialog
        spaceId={props.spaceId}
        open={props.browseOpen}
        onOpenChange={props.setBrowseOpen}
        onOpenChannel={props.onOpenChannel}
      />
      <DraftsAndScheduledDialog
        spaceId={props.spaceId}
        generalName={props.generalName}
        conversations={props.conversations}
        currentUserId={props.currentUserId}
        open={props.draftsOpen}
        onOpenChange={props.setDraftsOpen}
        onNavigate={props.onNavigate}
      />
      <ChannelsAndRolesDialog
        spaceId={props.spaceId}
        open={props.onboardingOpen}
        onOpenChange={props.setOnboardingOpen}
      />
      {props.sectionDialog ? (
        <RenameItemDialog
          key={props.sectionDialog.id ?? "new-section"}
          title={props.sectionDialog.mode === "rename" ? "Rename section" : "New sidebar section"}
          confirmLabel={props.sectionDialog.mode === "rename" ? "Save" : "Create"}
          initialName={props.sectionDialog.name ?? ""}
          onConfirm={(name) =>
            props.onSaveSection(props.sectionDialog!.mode, name, props.sectionDialog!.id)
          }
          onClose={() => props.setSectionDialog(null)}
        />
      ) : null}
    </>
  );
}
