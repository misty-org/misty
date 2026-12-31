import {
  Bell,
  BellOff,
  CheckCheck,
  FolderPlus,
  Plus,
  Pencil,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { useMemo, useRef, useState, type ReactNode } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavGroupHeading,
  notify,
  RenameItemDialog,
  RowActions,
  RowTools,
  Text,
  useConfirmDelete,
  usePointerDrag,
  usePointerDropTarget,
  usePointerReorder,
} from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import {
  MUTE_DURATIONS,
  categoryNoticeKey,
  isOverrideMuted,
  setTargetMuted,
  useMessageNotices,
} from "@/shared/lib/messageNotices";
import { useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
import {
  applyRoleAccess,
  readAllowedRoles,
  type RoleAccess,
} from "@misty/work/spaces/channelRoleAccess";
import { ChannelAccessRows } from "./ChannelAccessRows";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { conversationPath } from "@/features/spaces/chat/chatRoute";
import {
  canDragChannel,
  canDropChannel,
  categoryDragScope,
  channelDragScope,
  dropCategory,
  dropChannel,
  neighbour,
} from "./channelDrag";
import type { ChannelCategoryGroup, ChannelLayout } from "@misty/work/spaces/channelLayout";
import { toggleCategory, useCollapsedCategories } from "./collapsedCategories";
import { CreateEditConversationDialog } from "./CreateEditConversationDialog";
import { useCanCreateChannels, useCanManageChannels } from "./NewChannelButton";
import { useChannelHover } from "./useChannelHover";
import { useSpaceConversations } from "./useSpaceConversations";

type CategoryDialog = "create" | "edit" | null;

export function ChannelHeadingTools(props: {
  spaceId: string;
  category?: SpaceChannelCategory | null;
  hovered?: boolean;
  categories: SpaceChannelCategory[];
  onCreated(conversation: SpaceConversation): void;
}) {
  const category = props.category ?? null;
  const manage = useCanManageChannels(props.spaceId);
  const create = useCanCreateChannels(props.spaceId);
  const { upsert, upsertCategory, removeCategory, reload } = useSpaceConversations(props.spaceId);
  const [creating, setCreating] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const showTools = props.hovered || menuOpen;
  const [dialog, setDialog] = useState<CategoryDialog>(null);
  const [accessOpen, setAccessOpen] = useState(false);
  const { user } = useAuth();
  const roles = useSpaceRoles(props.spaceId);
  const defaultRole = useMemo(() => roles?.find((role) => role.is_default), [roles]);
  const customRoles = useMemo(() => (roles ?? []).filter((role) => !role.is_default), [roles]);
  const categoryAccess = useMemo<RoleAccess>(
    () =>
      readAllowedRoles(
        category ? { overwrites: category.overwrites } : undefined,
        defaultRole?.id ?? "",
        customRoles,
      ),
    [category, defaultRole?.id, customRoles],
  );
  const saveCategoryAccess = async (next: RoleAccess) => {
    if (!category || !defaultRole) return;
    const prevOverwrites = category.overwrites ?? [];
    const nextOverwrites = applyRoleAccess(
      prevOverwrites,
      defaultRole.id,
      customRoles,
      next,
      user?.id,
    );
    try {
      const saved = await spacesAPI.setCategoryOverwrites(
        props.spaceId,
        category.id,
        nextOverwrites,
      );
      upsertCategory(saved);
      void reload().catch(() => undefined);
      notify({
        message: `Updated access for ${category.name}.`,
        action: {
          label: "Undo",
          onSelect: () =>
            void spacesAPI
              .setCategoryOverwrites(props.spaceId, category.id, prevOverwrites)
              .then((restored) => {
                upsertCategory(restored);
                void reload().catch(() => undefined);
              })
              .catch(() => undefined),
        },
      });
    } catch {
      notify({ message: "Could not update category access.", tone: "error" });
    }
  };
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const remove = () => {
    if (!category) return;
    void confirm({
      title: `Delete "${category.name}"?`,
      what: "Its channels move out of it to the top, and keep their messages.",
      onConfirm: async () => {
        await spacesAPI.deleteCategory(props.spaceId, category.id);
        removeCategory(category.id);
        void reload().catch(() => undefined);
      },
    });
  };

  const categoryNotice = category ? categoryNoticeKey(props.spaceId, category.id) : "";
  const categoryMuted = useMessageNotices((state) =>
    categoryNotice ? isOverrideMuted(state.value.overrides?.[categoryNotice]) : false,
  );
  const markCategoryRead = async () => {
    try {
      await spacesAPI.markSpaceReadAll(props.spaceId, {
        categoryId: category?.id,
        includeGeneral: Boolean(category?.default || !category),
      });
      void reload().catch(() => undefined);
    } catch {
      notify({ message: "Could not mark category as read.", tone: "error" });
    }
  };

  return (
    <>
      <RowTools reveal={showTools ? "always" : "hover"}>
        {create ? (
          <IconButton label="Create channel" onClick={() => setCreating(true)}>
            <Plus />
          </IconButton>
        ) : null}
        {manage ? (
          <RowActions
            label={category ? "Category actions" : "Channel actions"}
            onOpenChange={setMenuOpen}
            className={showTools ? "opacity-100" : undefined}
          >
            {() => (
              <>
                <MenuItem
                  icon={CheckCheck}
                  label={category ? "Mark category as read" : "Mark Space as read"}
                  onSelect={() => void markCategoryRead()}
                />
                {category ? (
                  categoryMuted ? (
                    <MenuItem
                      icon={Bell}
                      label="Unmute category"
                      onSelect={() => setTargetMuted(categoryNotice, false, category.name)}
                    />
                  ) : (
                    <MenuSubmenu icon={BellOff} label="Mute category">
                      {MUTE_DURATIONS.map((dur) => (
                        <MenuItem
                          key={dur.label}
                          label={`For ${dur.label}`}
                          onSelect={() =>
                            setTargetMuted(categoryNotice, true, category.name, dur.ms, dur.label)
                          }
                        />
                      ))}
                      <MenuSeparator />
                      <MenuItem
                        label="Until I turn it back on"
                        onSelect={() => setTargetMuted(categoryNotice, true, category.name)}
                      />
                    </MenuSubmenu>
                  )
                ) : null}
                <MenuSeparator />
                <MenuItem
                  icon={FolderPlus}
                  label="Create category"
                  onSelect={() => setDialog("create")}
                />
                {category ? (
                  <>
                    <MenuItem
                      icon={Pencil}
                      label="Rename category"
                      onSelect={() => setDialog("edit")}
                    />
                    <MenuItem
                      icon={ShieldCheck}
                      label="Category access"
                      onSelect={() => setAccessOpen(true)}
                    />
                  </>
                ) : null}
                {category && !category.default ? (
                  <>
                    <MenuSeparator />
                    <MenuItem icon={Trash2} label="Delete category" danger onSelect={remove} />
                  </>
                ) : null}
              </>
            )}
          </RowActions>
        ) : null}
      </RowTools>
      <CreateEditConversationDialog
        spaceId={props.spaceId}
        open={creating}
        onOpenChange={setCreating}
        conversation={null}
        categoryId={category?.id ?? null}
        onSaved={(saved) => {
          upsert(saved);
          setCreating(false);
          props.onCreated(saved);
        }}
      />
      {dialog ? (
        <RenameItemDialog
          key={dialog === "edit" ? category?.id : "create"}
          title={dialog === "edit" ? "Rename category" : "Create category"}
          confirmLabel={dialog === "edit" ? "Save" : "Create"}
          initialName={dialog === "edit" ? (category?.name ?? "") : ""}
          onConfirm={async (name) => {
            const trimmed = name.slice(0, 80);
            const saved =
              dialog === "edit" && category
                ? await spacesAPI.updateCategory(props.spaceId, category.id, { name: trimmed })
                : await spacesAPI.createCategory(props.spaceId, trimmed);
            upsertCategory(saved);
          }}
          onClose={() => setDialog(null)}
        />
      ) : null}
      {category && defaultRole ? (
        <Dialog open={accessOpen} onOpenChange={setAccessOpen}>
          <DialogContent size="md">
            <DialogHeader>
              <DialogTitle>{`Access for ${category.name}`}</DialogTitle>
            </DialogHeader>
            <DialogBody className="grid gap-4">
              <Text size="meta" tone="muted" wrap>
                Channels in this category follow these rules unless overridden per channel. Changes
                save automatically.
              </Text>
              <ChannelAccessRows
                defaultRole={defaultRole}
                customRoles={customRoles}
                access={categoryAccess}
                onChange={(next) => void saveCategoryAccess(next)}
              />
            </DialogBody>
          </DialogContent>
        </Dialog>
      ) : null}
      {confirmDialog}
    </>
  );
}

export function ChannelList(props: {
  spaceId: string;
  categoryId: string | null;
  channels: SpaceConversation[];
  shown?: SpaceConversation[];
  className?: string;
  row(conversation: SpaceConversation): ReactNode;
}) {
  const manage = useCanManageChannels(props.spaceId);
  const drop = (moving: string, target: string, after: boolean) =>
    dropChannel(props.spaceId, props.categoryId, props.channels, moving, target, after);
  const reorder = usePointerReorder({
    scope: channelDragScope(props.spaceId),
    axis: "y",
    getDrag: (id) => {
      const channel = props.channels.find((item) => item.id === id);
      return channel && canDragChannel(channel, manage)
        ? {
            id,
            label: channel.title,
            carries: { "workspace-place": conversationPath(props.spaceId, channel) },
          }
        : null;
    },
    onDrop: (drag, target, after) => drop(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const target = neighbour(props.channels, id, direction);
      if (target) drop(id, target.id, direction === 1);
    },
  });
  return (
    <div {...reorder} className={props.className}>
      {(props.shown ?? props.channels).map((channel) =>
        canDragChannel(channel, manage) ? (
          <div key={channel.id} data-reorder-item={channel.id} data-reorder-handle="">
            {props.row(channel)}
          </div>
        ) : (
          <PlacedChannel
            key={channel.id}
            path={conversationPath(props.spaceId, channel)}
            channel={channel}
          >
            {props.row(channel)}
          </PlacedChannel>
        ),
      )}
    </div>
  );
}

/** A channel that keeps its place in the list, but can be dropped beside another one. */
function PlacedChannel(props: { channel: SpaceConversation; path: string; children: ReactNode }) {
  const drag = usePointerDrag({
    id: props.channel.id,
    label: props.channel.title,
    scope: "sidebar-chat",
    carries: { "workspace-place": props.path },
  });
  return (
    <div data-reorder-handle="" onPointerDown={drag}>
      {props.children}
    </div>
  );
}

type CategorySectionProps = {
  spaceId: string;
  group: ChannelCategoryGroup;
  categories: SpaceChannelCategory[];
  keepShown: (string | null | undefined)[];
  className?: string;
  listClassName?: string;
  before?: ReactNode;
  keepBefore?: boolean;
  after?: ReactNode;
  row(conversation: SpaceConversation): ReactNode;
  onCreated(conversation: SpaceConversation): void;
};

export function ChannelCategorySection(props: CategorySectionProps) {
  const manage = useCanManageChannels(props.spaceId);
  if (!manage && !props.group.channels.length && !props.before) return null;
  return <CategorySection {...props} manage={manage} />;
}

function CategorySection(props: CategorySectionProps & { manage: boolean }) {
  const { category, channels } = props.group;
  const manage = props.manage;
  const collapsed = useCollapsedCategories((state) => state.value.includes(category.id));
  const heading = useRef<HTMLDivElement>(null);
  const { hovered, events } = useChannelHover();
  usePointerDropTarget(heading, {
    scope: channelDragScope(props.spaceId),
    hit: (_x, _y, drag) => {
      const rect = heading.current?.getBoundingClientRect();
      return rect && canDropChannel(props.spaceId, drag.id, manage)
        ? { id: "", after: true, rect, axis: "y", box: true }
        : null;
    },
    drop: (drag) => dropChannel(props.spaceId, category.id, channels, drag.id, "", true),
  });
  const shown = collapsed
    ? channels.filter((channel) => props.keepShown.includes(channel.id))
    : channels;
  return (
    <section
      className={props.className}
      aria-label={category.name}
      data-reorder-item={manage ? category.id : undefined}
    >
      <NavGroupHeading
        ref={heading}
        name={category.name}
        collapsible={{ open: !collapsed, onToggle: () => toggleCategory(category.id) }}
        className="group/row relative"
        {...events}
        data-reorder-handle={manage ? "" : undefined}
      >
        <ChannelHeadingTools
          spaceId={props.spaceId}
          category={category}
          hovered={hovered}
          categories={props.categories}
          onCreated={props.onCreated}
        />
      </NavGroupHeading>
      {collapsed && !props.keepBefore ? null : props.before}
      <ChannelList
        spaceId={props.spaceId}
        categoryId={category.id}
        channels={channels}
        shown={shown}
        className={props.listClassName}
        row={props.row}
      />
      {collapsed ? null : props.after}
    </section>
  );
}

export function ChannelCategoryList(props: {
  spaceId: string;
  layout: ChannelLayout;
  keepShown: (string | null | undefined)[];
  className?: string;
  sectionClassName?: string;
  slots?(category: SpaceChannelCategory): {
    before?: ReactNode;
    after?: ReactNode;
    keepBefore?: boolean;
  };
  row(conversation: SpaceConversation): ReactNode;
  onCreated(conversation: SpaceConversation): void;
}) {
  const manage = useCanManageChannels(props.spaceId);
  const categories = props.layout.categories.map((group) => group.category);
  const drop = (moving: string, target: string, after: boolean) =>
    dropCategory(props.spaceId, categories, moving, target, after);
  const reorder = usePointerReorder({
    scope: categoryDragScope(props.spaceId),
    axis: "y",
    getDrag: (id) => {
      if (!manage) return null;
      const category = categories.find((item) => item.id === id);
      return category ? { id, label: category.name } : null;
    },
    onDrop: (drag, target, after) => drop(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const target = neighbour(categories, id, direction);
      if (target) drop(id, target.id, direction === 1);
    },
  });
  if (!props.layout.categories.length) return null;
  return (
    <div {...reorder} className={props.className}>
      {props.layout.categories.map((group) => (
        <ChannelCategorySection
          key={group.category.id}
          spaceId={props.spaceId}
          group={group}
          categories={categories}
          keepShown={props.keepShown}
          className={props.sectionClassName}
          listClassName={props.sectionClassName}
          {...props.slots?.(group.category)}
          row={props.row}
          onCreated={props.onCreated}
        />
      ))}
    </div>
  );
}
