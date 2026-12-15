import { useEffect, useMemo, useState } from "react";
import {
  BellOff,
  FolderPlus,
  Link2,
  LogOut,
  MoreHorizontal,
  Plus,
  SlidersHorizontal,
  ShieldCheck,
  Trash2,
  UserPlus,
  Users,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  ErrorState,
  LargeTitleHeader,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  NavGroupHeading,
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  RenameItemDialog,
  StackPage,
  notify,
  spaceIcons,
  useConfirmDelete,
  useStack,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { CallDock, joinVoiceChannel } from "@/features/voice";
import {
  channelLayout,
  spaceCan,
  spaceNavigationName,
  spacesAPI,
  useBlockedBySecondFactor,
  useSpaceConversations,
  useSpaceThreads,
  useSpacesStore,
  watchVoicePresence,
  type Space,
  type SpaceConversation,
} from "@/features/spaces";
import { setMutedWithNotice, useMessageNotices } from "@/shared/lib/message_notices";
import { openMobilePlace, useMobileNavigation } from "@/mobile/shell/mobile_navigation";
import { MissingSpace } from "./MissingSpace";
import { MobileChannelDialog } from "./MobileChannelDialog";
import { ChannelRow, EveryoneRow } from "./SpaceChannelRows";
import { LeaveSpaceConfirmDialog, SpaceInviteDialog } from "./SpaceDialogs";
import { pushSpaceSettingsSection, type SpaceSettingsSection } from "./SpaceSettingsScreen";

type CategoryDialogState = { kind: "create" } | { kind: "edit"; id: string; name: string } | null;

export function SpaceScreen({
  spaceId,
  onJoinInvite,
}: {
  spaceId: string;
  onJoinInvite?: () => void;
}) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  if (!space)
    return (
      <StackPage>
        <LargeTitleHeader title="Space" />
        <MissingSpace inline />
      </StackPage>
    );
  return <SpacePage space={space} onJoinInvite={onJoinInvite} />;
}

function SpaceMenu({
  space,
  canCreateChannel,
  canManageChannels,
  onOpenSettings,
  onInvite,
  onNewChannel,
  onNewCategory,
  onLeave,
  onJoinInvite,
}: {
  space: Space;
  canCreateChannel: boolean;
  canManageChannels: boolean;
  onOpenSettings: (section: SpaceSettingsSection) => void;
  onInvite: () => void;
  onNewChannel: () => void;
  onNewCategory: () => void;
  onLeave: () => void;
  onJoinInvite?: () => void;
}) {
  const muted = useMessageNotices((state) => state.value.muted.includes(space.id));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const canInvite = !referenceOnly && spaceCan(space, "space.invite");
  const canLeave = !referenceOnly && space.role !== "owner" && spaceCan(space, "space.leave");

  return (
    <DropdownMenu>
      <MenuTrigger label={`${spaceNavigationName(space)} actions`} icon={MoreHorizontal} iconOnly />
      <DropdownMenuContent align="end" aria-label={spaceNavigationName(space)}>
        {canInvite ? (
          <MenuItem icon={<UserPlus />} label="Invite people" onSelect={onInvite} />
        ) : null}
        {canCreateChannel ? (
          <MenuItem icon={<Plus />} label="New channel" onSelect={onNewChannel} />
        ) : null}
        {canManageChannels ? (
          <MenuItem icon={<FolderPlus />} label="New category" onSelect={onNewCategory} />
        ) : null}
        {canInvite || canCreateChannel || canManageChannels ? <MenuSeparator /> : null}
        <MenuItem icon={<Users />} label="Members" onSelect={() => onOpenSettings("people")} />
        <MenuItem
          icon={<ShieldCheck />}
          label="Roles & access"
          onSelect={() => onOpenSettings("roles")}
        />
        <MenuItem
          icon={<SlidersHorizontal />}
          label="Space settings"
          onSelect={() => onOpenSettings("root")}
        />
        <MenuCheckItem
          icon={<BellOff />}
          label="Mute notifications"
          checked={muted}
          onSelect={() => setMutedWithNotice(space.id, !muted, "this Space")}
        />
        {onJoinInvite ? (
          <MenuItem icon={<Link2 />} label="Join with an invite" onSelect={onJoinInvite} />
        ) : null}
        {canLeave ? (
          <>
            <MenuSeparator />
            <MenuItem icon={<LogOut />} label="Leave Space" danger onSelect={onLeave} />
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function SpacePage({ space, onJoinInvite }: { space: Space; onJoinInvite?: () => void }) {
  const { user } = useAuth();
  const stack = useStack();
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const {
    conversations,
    categories,
    error,
    retry,
    upsert,
    upsertCategory,
    removeCategory,
    reload,
  } = useSpaceConversations(space.id);
  const threads = useSpaceThreads(space.id);
  const blockedBySecondFactor = useBlockedBySecondFactor(
    space.id,
    Boolean(error && !conversations.length),
    retry,
  );

  const [inviteOpen, setInviteOpen] = useState(false);
  const [leaveOpen, setLeaveOpen] = useState(false);
  const [channelDialog, setChannelDialog] = useState<{ open: boolean; categoryId: string | null }>({
    open: false,
    categoryId: null,
  });
  const [categoryDialog, setCategoryDialog] = useState<CategoryDialogState>(null);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const canManageChannels =
    !space.is_personal &&
    !referenceOnly &&
    (space.role === "owner" || spaceCan(space, "channels.manage"));
  const canCreateChannel =
    !space.is_personal &&
    !referenceOnly &&
    (canManageChannels ||
      spaceCan(space, "channels.create_single") ||
      spaceCan(space, "direct.start"));

  const layout = useMemo(
    () => channelLayout(conversations, categories),
    [conversations, categories],
  );
  useEffect(() => watchVoicePresence(space.id), [space.id]);
  const name = spaceNavigationName(space);

  const openSettings = (section: SpaceSettingsSection) => {
    if (stack) {
      pushSpaceSettingsSection(stack, space, section);
      return;
    }
    openMobilePlace(
      section === "people"
        ? { kind: "space-members", spaceId: space.id }
        : { kind: "space-settings", spaceId: space.id },
      true,
    );
  };

  const deleteCategory = (category: { id: string; name: string }) => {
    void confirm({
      title: `Delete "${category.name}"?`,
      what: "Its channels move out of it to the top, and keep their messages.",
      onConfirm: async () => {
        try {
          await spacesAPI.deleteCategory(space.id, category.id);
          removeCategory(category.id);
          void reload().catch(() => undefined);
        } catch {
          notify({ message: "The category couldn’t be deleted. Try again.", tone: "error" });
        }
      },
    });
  };

  const row = (conversation: SpaceConversation) => (
    <ChannelRow key={conversation.id} space={space} conversation={conversation} threads={threads} />
  );

  return (
    <StackPage>
      <LargeTitleHeader
        title={name}
        actions={
          <SpaceMenu
            space={space}
            canCreateChannel={canCreateChannel}
            canManageChannels={canManageChannels}
            onOpenSettings={openSettings}
            onInvite={() => setInviteOpen(true)}
            onNewChannel={() => setChannelDialog({ open: true, categoryId: null })}
            onNewCategory={() => setCategoryDialog({ kind: "create" })}
            onLeave={() => setLeaveOpen(true)}
            onJoinInvite={onJoinInvite}
          />
        }
      />

      {blockedBySecondFactor ? (
        <ErrorState
          inline
          title={`${name} asks for two-factor authentication`}
          line="Turn on two-factor authentication in Security settings to open this Space."
          action={{
            label: "Turn on",
            variant: "primary",
            onClick: () => useMobileNavigation.getState().setTab("you"),
          }}
        />
      ) : (
        <>
          <div className="px-2 pb-2">
            <NavList>
              <NavRow
                tone="page"
                onClick={() =>
                  openMobilePlace({ kind: "section", spaceId: space.id, section: "agents" }, true)
                }
              >
                <spaceIcons.agents aria-hidden="true" />
                <NavRowLabel className="min-w-0 flex-1">Agents</NavRowLabel>
              </NavRow>
              <NavRow
                tone="page"
                onClick={() =>
                  openMobilePlace({ kind: "section", spaceId: space.id, section: "tasks" }, true)
                }
              >
                <spaceIcons.projects aria-hidden="true" />
                <NavRowLabel className="min-w-0 flex-1">Projects</NavRowLabel>
              </NavRow>
              <NavRow
                tone="page"
                onClick={() =>
                  openMobilePlace(
                    { kind: "section", spaceId: space.id, section: "artifacts" },
                    true,
                  )
                }
              >
                <spaceIcons.artifacts aria-hidden="true" />
                <NavRowLabel className="min-w-0 flex-1">Library</NavRowLabel>
              </NavRow>
            </NavList>
          </div>
          {space.is_personal ? null : error && !conversations.length ? (
            <ErrorState
              inline
              title="Channels couldn’t load"
              line={error}
              action={{ label: "Try again", variant: "secondary", onClick: retry }}
            />
          ) : !conversations.length && !categories.length ? (
            <PaneLoading label="Loading channels" inline />
          ) : (
            <nav aria-label={`${name} channels`} className="flex flex-col gap-3 px-2 pb-4">
              {layout.loose.length ? <NavList>{layout.loose.map(row)}</NavList> : null}
              {layout.categories.map((group) =>
                group.channels.length || group.category.default || canManageChannels ? (
                  <section key={group.category.id} aria-label={group.category.name}>
                    <NavGroupHeading name={group.category.name} tone="page">
                      {canCreateChannel || canManageChannels ? (
                        <DropdownMenu>
                          <MenuTrigger
                            label={`${group.category.name} actions`}
                            icon={MoreHorizontal}
                            iconOnly
                          />
                          <DropdownMenuContent align="end" aria-label={group.category.name}>
                            {canCreateChannel ? (
                              <MenuItem
                                icon={Plus}
                                label="New channel"
                                onSelect={() =>
                                  setChannelDialog({ open: true, categoryId: group.category.id })
                                }
                              />
                            ) : null}
                            {canManageChannels ? (
                              <MenuItem
                                icon={FolderPlus}
                                label="New category"
                                onSelect={() => setCategoryDialog({ kind: "create" })}
                              />
                            ) : null}
                            {canManageChannels && !group.category.default ? (
                              <>
                                <MenuItem
                                  icon={SlidersHorizontal}
                                  label="Rename category"
                                  onSelect={() =>
                                    setCategoryDialog({
                                      kind: "edit",
                                      id: group.category.id,
                                      name: group.category.name,
                                    })
                                  }
                                />
                                <MenuSeparator />
                                <MenuItem
                                  icon={Trash2}
                                  label="Delete category"
                                  danger
                                  onSelect={() => deleteCategory(group.category)}
                                />
                              </>
                            ) : null}
                          </DropdownMenuContent>
                        </DropdownMenu>
                      ) : null}
                    </NavGroupHeading>
                    <NavList>
                      {group.category.default ? (
                        <EveryoneRow space={space} threads={threads} />
                      ) : null}
                      {group.channels.map(row)}
                    </NavList>
                  </section>
                ) : null,
              )}
            </nav>
          )}
          <div className="px-2 pb-4">
            <CallDock />
          </div>
        </>
      )}

      <SpaceInviteDialog space={space} open={inviteOpen} onOpenChange={setInviteOpen} />
      <LeaveSpaceConfirmDialog space={space} open={leaveOpen} onOpenChange={setLeaveOpen} />
      <MobileChannelDialog
        spaceId={space.id}
        open={channelDialog.open}
        onOpenChange={(open) => setChannelDialog((current) => ({ ...current, open }))}
        categoryId={channelDialog.categoryId}
        onSaved={(saved) => {
          upsert(saved);
          setChannelDialog({ open: false, categoryId: null });
          if (saved.kind === "voice") {
            if (user?.id) {
              void joinVoiceChannel(
                { spaceId: space.id, channelId: saved.id, name: saved.title },
                user.id,
              );
            }
            openMobilePlace(
              { kind: "section", spaceId: space.id, section: "voice", itemId: saved.id },
              true,
            );
            return;
          }
          openMobilePlace({ kind: "channel", spaceId: space.id, conversationId: saved.id }, true);
        }}
      />
      {categoryDialog ? (
        <RenameItemDialog
          key={categoryDialog.kind === "edit" ? categoryDialog.id : "create"}
          title={categoryDialog.kind === "edit" ? "Rename category" : "New category"}
          confirmLabel={categoryDialog.kind === "edit" ? "Save" : "Create"}
          initialName={categoryDialog.kind === "edit" ? categoryDialog.name : ""}
          onConfirm={async (nextName) => {
            const trimmed = nextName.slice(0, 80);
            const saved =
              categoryDialog.kind === "edit"
                ? await spacesAPI.updateCategory(space.id, categoryDialog.id, { name: trimmed })
                : await spacesAPI.createCategory(space.id, trimmed);
            upsertCategory(saved);
          }}
          onClose={() => setCategoryDialog(null)}
        />
      ) : null}
      {confirmDialog}
    </StackPage>
  );
}
