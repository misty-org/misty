import type { ReactNode } from "react";
import { Bell, BellOff, CheckCheck, Pencil, Trash2 } from "lucide-react";
import {
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavGroupHeading,
  RowActions,
  RowTools,
  notify,
} from "@misty-ui/desktop";
import type { UserSidebarSection } from "@misty/work/spaces/sidebarPrefsTypes";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  MUTE_DURATIONS,
  isOverrideMuted,
  sectionNoticeKey,
  setTargetMuted,
  type MessageNoticePrefs,
} from "@/shared/lib/messageNotices";

export function SpaceCustomSections(props: {
  spaceId: string;
  sections: readonly UserSidebarSection[];
  conversationById: Map<string, SpaceConversation>;
  favoriteSet: Set<string>;
  isHiddenByMute: (item: SpaceConversation) => boolean;
  notices: MessageNoticePrefs;
  sectionClassName: string;
  reload(): Promise<unknown>;
  onToggleCollapsed(sectionId: string): Promise<void>;
  onRename(section: UserSidebarSection): void;
  onDelete(sectionId: string): Promise<void>;
  renderConversation: (item: SpaceConversation) => ReactNode;
}) {
  return (
    <>
      {props.sections.map((section) => {
        const items = section.conversation_ids
          .map((id) => props.conversationById.get(id))
          .filter(
            (item): item is SpaceConversation =>
              item !== undefined && !props.favoriteSet.has(item.id) && !props.isHiddenByMute(item),
          );
        const secKey = sectionNoticeKey(props.spaceId, section.id);
        const secMuted = isOverrideMuted(props.notices.overrides?.[secKey]);
        return (
          <section key={section.id} className={props.sectionClassName} aria-label={section.name}>
            <NavGroupHeading
              name={section.name}
              collapsible={{
                open: !section.collapsed,
                onToggle: () => void props.onToggleCollapsed(section.id),
              }}
              className="group/row relative"
            >
              <RowTools reveal="hover">
                <RowActions label={`${section.name} actions`}>
                  {() => (
                    <>
                      {items.length > 0 ? (
                        <MenuItem
                          icon={CheckCheck}
                          label="Mark section as read"
                          onSelect={() =>
                            void spacesAPI
                              .markSpaceReadAll(props.spaceId, {
                                conversationIds: items.map((item) => item.id),
                                includeGeneral: false,
                              })
                              .then(() => void props.reload().catch(() => undefined))
                              .catch(() =>
                                notify({
                                  message: "Could not mark section as read.",
                                  tone: "error",
                                }),
                              )
                          }
                        />
                      ) : null}
                      {secMuted ? (
                        <MenuItem
                          icon={Bell}
                          label="Unmute section"
                          onSelect={() => setTargetMuted(secKey, false, section.name)}
                        />
                      ) : (
                        <MenuSubmenu icon={BellOff} label="Mute section">
                          {MUTE_DURATIONS.map((dur) => (
                            <MenuItem
                              key={dur.label}
                              label={`For ${dur.label}`}
                              onSelect={() =>
                                setTargetMuted(secKey, true, section.name, dur.ms, dur.label)
                              }
                            />
                          ))}
                          <MenuSeparator />
                          <MenuItem
                            label="Until I turn it back on"
                            onSelect={() => setTargetMuted(secKey, true, section.name)}
                          />
                        </MenuSubmenu>
                      )}
                      <MenuItem
                        icon={Pencil}
                        label="Rename section"
                        onSelect={() => props.onRename(section)}
                      />
                      <MenuSeparator />
                      <MenuItem
                        icon={Trash2}
                        label="Delete section"
                        danger
                        onSelect={() => void props.onDelete(section.id)}
                      />
                    </>
                  )}
                </RowActions>
              </RowTools>
            </NavGroupHeading>
            {section.collapsed ? null : items.map(props.renderConversation)}
          </section>
        );
      })}
    </>
  );
}
