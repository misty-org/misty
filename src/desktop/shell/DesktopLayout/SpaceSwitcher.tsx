import { House, Layers, Plus } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { create } from "zustand";
import { useAuth } from "@/features/account";
import { switchSpaceWindow, useSpaceWindowStore } from "@/features/app-windows";
import {
  GlobalCreateSpaceDialog,
  SpaceAvatar,
  SpaceInvitations,
  SpaceRailNav,
  spaceArtifactsPath,
  spaceChatPath,
  useSpacesStore,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { useAccountDirectory } from "@/features/spaces/messages";
import { useShortcutHandler } from "@/features/shortcuts";
import { shellOpenRoute } from "@/shell/shell_navigation_port";
import {
  CountMark,
  IconButton,
  IndicatorDot,
  inwardSide,
  MenuTrigger,
  MistyMark,
  NavRow,
  OverflowFadeText,
  PickerList,
  PickerSearch,
  Popover,
  PopoverContent,
  PopoverTrigger,
  StateMark,
} from "@misty/ui";
import { useAttentionCounts } from "./attention";
import { lastSocialSection, socialSectionKey, useNavigationOwner } from "./shell_modes";

export const useSpaceSwitcher = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function SpaceSwitcher({
  compact = false,
  side = "left",
}: {
  compact?: boolean;
  side?: "left" | "right";
}) {
  const { account, profile } = useNavigationOwner();
  const open = useSpaceSwitcher((state) => state.open);
  const setOpen = useSpaceSwitcher((state) => state.setOpen);
  const currentId = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const personalId = useSpacesStore(
    (state) => state.spaces.find((item) => item.is_personal)?.id ?? null,
  );
  const home = currentId === null || currentId === personalId;
  const name = home ? "Personal" : (space?.name ?? "Spaces");
  const label = `Switch Space, ${name}`;
  const { user } = useAuth();
  const { friends, conversations } = useAccountDirectory(user?.id ?? "");
  const personalCount = (conversations ?? []).reduce(
    (n, dm) => n + Math.max(0, dm.last_seq - dm.read_seq),
    friends?.incoming.length ?? 0,
  );
  const counts = useAttentionCounts();
  const activity = counts.total + personalCount > 0;
  const personalMark = personalId ? counts.bySpace.get(personalId) : undefined;
  const unread = personalCount + (personalMark?.count ?? 0);
  const [query, setQuery] = useState("");
  const list = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const words = query.trim().toLocaleLowerCase();
  useShortcutHandler("app.switch_space", () => setOpen(!useSpaceSwitcher.getState().open));

  // An invitation can switch the window without selecting a picker row.
  const previousId = useRef(currentId);
  useEffect(() => {
    if (currentId !== previousId.current) setOpen(false);
    previousId.current = currentId;
  }, [currentId, setOpen]);
  useEffect(() => {
    if (!open) setQuery("");
  }, [open]);

  const close = () => setOpen(false);
  const openSocialFor = (targetSpaceId: string | null) => {
    const isPersonal = !targetSpaceId || targetSpaceId === personalId;
    const section = lastSocialSection.get(
      socialSectionKey(account, profile, isPersonal ? null : targetSpaceId),
    );
    const route =
      section === "library"
        ? isPersonal
          ? "/home/library"
          : spaceArtifactsPath(targetSpaceId!)
        : isPersonal
          ? "/home/friends"
          : spaceChatPath(targetSpaceId!);
    shellOpenRoute(route);
  };
  const navigate = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.nativeEvent.isComposing) return;
    const fromSearch = event.target === search.current;
    const rows = Array.from(
      list.current?.querySelectorAll<HTMLButtonElement>("[data-space-picker-row]") ?? [],
    );
    if (fromSearch && event.key === "Enter") {
      event.preventDefault();
      rows.find((row) => row.dataset.spacePickerRow !== "group")?.click();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const index = rows.findIndex((row) => row === event.target);
    if (!fromSearch && index === -1) return;
    event.preventDefault();
    const next = event.key === "ArrowDown" ? index + 1 : fromSearch ? rows.length - 1 : index - 1;
    (rows[next] ?? search.current)?.focus();
  };
  return (
    <GlobalCreateSpaceDialog>
      {(createSpace) => (
        <Popover open={open} onOpenChange={setOpen}>
          {compact ? (
            <PopoverTrigger asChild>
              <IconButton
                label={label}
                tooltipSide={inwardSide[side]}
                data-misty-window-drag-block="true"
                aria-description={activity ? "Space activity" : undefined}
                className="relative"
              >
                {home ? (
                  <House />
                ) : space ? (
                  <SpaceAvatar space={space} className="size-5" />
                ) : (
                  <Layers />
                )}
                {activity && <IndicatorDot className="top-1 right-1" />}
              </IconButton>
            </PopoverTrigger>
          ) : (
            <MenuTrigger
              kind="popover"
              heading
              label={label}
              data-misty-window-drag-block="true"
              value={
                <>
                  {name}
                  {activity && (
                    <StateMark
                      kind="unread"
                      label="Space activity"
                      className="inline-grid align-middle"
                    />
                  )}
                </>
              }
            />
          )}
          <PopoverContent
            kind="flush"
            side={compact ? inwardSide[side] : "bottom"}
            align={compact || side === "left" ? "start" : "end"}
            aria-label="Switch Space"
            onKeyDown={navigate}
          >
            <PickerSearch
              ref={search}
              aria-label="Search Spaces"
              placeholder="Search Spaces"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
            <PickerList ref={list}>
              <SpaceRailNav
                side={side}
                picker={{
                  query: words,
                  onPick: (picked?: Space) => {
                    close();
                    if (picked) openSocialFor(picked.id);
                  },
                }}
                start={
                  "personal home".includes(words) ? (
                    <NavRow
                      tone="page"
                      face
                      current={home}
                      aria-label="Personal"
                      data-space-picker-row="space"
                      onClick={() => {
                        close();
                        if (currentId !== personalId) switchSpaceWindow(personalId);
                        openSocialFor(personalId);
                      }}
                    >
                      <MistyMark className="size-6" />
                      <OverflowFadeText className="min-w-0 flex-1">Personal</OverflowFadeText>
                      <CountMark count={unread} label={`${unread} unread`} />
                      {personalMark?.state ? <StateMark kind={personalMark.state} /> : null}
                    </NavRow>
                  ) : null
                }
              />
              {!words ? (
                <>
                  <SpaceInvitations />
                  <NavRow
                    tone="page"
                    onClick={() => {
                      close();
                      createSpace();
                    }}
                  >
                    <Plus /> New Space
                  </NavRow>
                </>
              ) : null}
            </PickerList>
          </PopoverContent>
        </Popover>
      )}
    </GlobalCreateSpaceDialog>
  );
}
