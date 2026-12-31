import { ConfirmDeleteDialog, RenameItemDialog, notify } from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { Space, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import {
  SpaceDialogs,
  type SpaceDialog,
} from "@/features/spaces/components/space-row/SpaceDialogs";
import { CreateEditConversationDialog } from "./CreateEditConversationDialog";
import { AddChannelMembersDialog } from "./AddChannelMembersDialog";
import { GroupSettingsDialog } from "./GroupSettingsDialog";
import type { useSpaceSidebarPrefs } from "./useSidebarPrefs";

export function ChannelMenuDialogs(props: {
  spaceId: string;
  space?: Space;
  conversation?: SpaceConversation;
  name: string;
  dialog: SpaceDialog | null;
  setDialog(next: SpaceDialog | null): void;
  editing: boolean;
  setEditing(next: boolean): void;
  deleting: boolean;
  setDeleting(next: boolean): void;
  addingPeople: boolean;
  setAddingPeople(next: boolean): void;
  groupSettingsOpen: boolean;
  setGroupSettingsOpen(next: boolean): void;
  creatingSection: boolean;
  setCreatingSection(next: boolean): void;
  canRenameDefault: boolean;
  canAddPeople: boolean;
  isGroup: boolean;
  canEdit: boolean;
  canDeleteDirect: boolean;
  sidebarPrefs: ReturnType<typeof useSpaceSidebarPrefs>;
  upsert(item: SpaceConversation): void;
  remove(id: string): void;
  onDeleted?: () => void;
}) {
  const { conversation, name } = props;
  return (
    <>
      {props.space ? (
        <SpaceDialogs
          space={props.space}
          open={props.dialog}
          onClose={() => props.setDialog(null)}
        />
      ) : null}
      {props.editing && props.canRenameDefault ? (
        <RenameItemDialog
          key={props.spaceId}
          title="Rename channel"
          initialName={props.space?.general_channel_name || "general"}
          onClose={() => props.setEditing(false)}
          onConfirm={async (title) => {
            if (Array.from(title).length > 80) throw new Error("Use 80 characters or fewer.");
            const saved = await spacesAPI.renameGeneralChannel(props.spaceId, title);
            useSpacesStore.setState((state) => ({
              spaces: state.spaces.map((space) =>
                space.id === props.spaceId
                  ? { ...space, general_channel_name: saved.general_channel_name }
                  : space,
              ),
            }));
          }}
        />
      ) : null}
      {props.creatingSection && conversation ? (
        <RenameItemDialog
          key={`new-sec:${conversation.id}`}
          title="New sidebar section"
          confirmLabel="Create"
          initialName=""
          onConfirm={async (sectionName) => {
            await props.sidebarPrefs.createSection(sectionName, [conversation.id]);
          }}
          onClose={() => props.setCreatingSection(false)}
        />
      ) : null}
      {conversation && props.canAddPeople ? (
        <AddChannelMembersDialog
          spaceId={props.spaceId}
          conversation={conversation}
          open={props.addingPeople}
          onOpenChange={props.setAddingPeople}
        />
      ) : null}
      {conversation && isGroup(props.isGroup) && props.groupSettingsOpen ? (
        <GroupSettingsDialog
          spaceId={props.spaceId}
          conversation={conversation}
          open={props.groupSettingsOpen}
          onOpenChange={props.setGroupSettingsOpen}
          onUpdated={props.upsert}
        />
      ) : null}
      {conversation && (props.canEdit || props.canDeleteDirect) ? (
        <>
          <CreateEditConversationDialog
            spaceId={props.spaceId}
            open={props.editing && props.canEdit}
            onOpenChange={props.setEditing}
            conversation={conversation}
            onSaved={(saved) => {
              props.upsert(saved);
              props.setEditing(false);
            }}
          />
          <ConfirmDeleteDialog
            open={props.deleting}
            onOpenChange={props.setDeleting}
            title={props.canDeleteDirect ? "Delete this chat?" : "Delete this channel?"}
            what={
              props.canDeleteDirect
                ? `Your chat with ${name} and its messages.`
                : `${conversation.kind === "text" ? "#" : ""}${name} and its messages, for everyone.`
            }
            onConfirm={async () => {
              try {
                await spacesAPI.deleteOrClearConversation(props.spaceId, conversation.id);
                props.remove(conversation.id);
                props.onDeleted?.();
              } catch {
                notify({ message: "The channel couldn't be deleted. Try again.", tone: "error" });
              }
            }}
          />
        </>
      ) : null}
    </>
  );
}

function isGroup(value: boolean): boolean {
  return value;
}
