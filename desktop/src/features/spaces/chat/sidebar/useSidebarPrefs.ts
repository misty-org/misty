import { useEffect } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import {
  emptySidebarPrefs,
  type UserSidebarSection,
  type UserSpaceSidebarPrefs,
} from "@misty/work/spaces/sidebarPrefsTypes";
import { readAPIAccountId } from "@/api/client/session";
import { spacesAPI } from "@/features/spaces/api/api";

interface SidebarPrefsState {
  byKey: Record<string, UserSpaceSidebarPrefs>;
  loaded: Record<string, boolean>;
  setPrefs(key: string, prefs: UserSpaceSidebarPrefs): void;
  markLoaded(key: string): void;
}

const useSidebarPrefsStore = create<SidebarPrefsState>((set) => ({
  byKey: {},
  loaded: {},
  setPrefs: (key, prefs) =>
    set((state) => ({
      byKey: { ...state.byKey, [key]: prefs },
      loaded: { ...state.loaded, [key]: true },
    })),
  markLoaded: (key) => set((state) => ({ loaded: { ...state.loaded, [key]: true } })),
}));

const prefsKey = (spaceId: string) => `${readAPIAccountId()}:${spaceId}`;
const EMPTY = emptySidebarPrefs();

async function loadSidebarPrefs(spaceId: string): Promise<void> {
  if (!spaceId) return;
  const key = prefsKey(spaceId);
  try {
    const prefs = await spacesAPI.sidebarPrefs(spaceId);
    useSidebarPrefsStore.getState().setPrefs(key, prefs);
  } catch {
    useSidebarPrefsStore.getState().markLoaded(key);
  }
}

async function persistSidebarPrefs(
  spaceId: string,
  updater: (current: UserSpaceSidebarPrefs) => UserSpaceSidebarPrefs,
  undoLabel?: string,
): Promise<void> {
  if (!spaceId) return;
  const key = prefsKey(spaceId);
  const previous = useSidebarPrefsStore.getState().byKey[key] ?? emptySidebarPrefs();
  const next = updater(previous);
  useSidebarPrefsStore.getState().setPrefs(key, next);
  try {
    const saved = await spacesAPI.saveSidebarPrefs(spaceId, next);
    useSidebarPrefsStore.getState().setPrefs(key, saved);
    if (undoLabel) {
      notify({
        message: undoLabel,
        action: {
          label: "Undo",
          onSelect: () => void persistSidebarPrefs(spaceId, () => previous),
        },
      });
    }
  } catch (error) {
    useSidebarPrefsStore.getState().setPrefs(key, previous);
    notify({
      message: error instanceof Error ? error.message : "Could not save sidebar layout.",
      tone: "error",
    });
  }
}

export function useSpaceSidebarPrefs(spaceId: string) {
  const key = prefsKey(spaceId);
  const prefs = useSidebarPrefsStore((state) => state.byKey[key] ?? EMPTY);
  const isLoaded = useSidebarPrefsStore((state) => Boolean(state.loaded[key]));

  useEffect(() => {
    if (!spaceId) return;
    if (!isLoaded) void loadSidebarPrefs(spaceId);
    const onReadEvent = (event: Event) => {
      const detail = (
        event as CustomEvent<{ space_id?: string; type?: string; prefs?: UserSpaceSidebarPrefs }>
      ).detail;
      if (detail?.space_id === spaceId && detail?.type === "read.sidebar_prefs" && detail.prefs) {
        useSidebarPrefsStore.getState().setPrefs(prefsKey(spaceId), detail.prefs);
      }
    };
    window.addEventListener("misty:space-read-event", onReadEvent);
    return () => window.removeEventListener("misty:space-read-event", onReadEvent);
  }, [spaceId, isLoaded]);

  return {
    prefs,
    toggleFavorite: (id: string) =>
      persistSidebarPrefs(spaceId, (current) => {
        const has = current.favorites.includes(id);
        return {
          ...current,
          favorites: has
            ? current.favorites.filter((item) => item !== id)
            : [...current.favorites, id],
        };
      }),
    toggleHideMuted: () =>
      persistSidebarPrefs(spaceId, (current) => ({
        ...current,
        hide_muted: !current.hide_muted,
      })),
    createSection: (name: string, initialConversationIds: string[] = []) => {
      const trimmed = name.trim().slice(0, 80);
      if (!trimmed) return Promise.resolve();
      const newSection: UserSidebarSection = {
        id: `sec_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
        name: trimmed,
        position: prefs.sections.length,
        conversation_ids: initialConversationIds,
      };
      return persistSidebarPrefs(spaceId, (current) => ({
        ...current,
        sections: [
          ...current.sections.map((sec) => ({
            ...sec,
            conversation_ids: sec.conversation_ids.filter(
              (cid) => !initialConversationIds.includes(cid),
            ),
          })),
          newSection,
        ],
      }));
    },
    renameSection: (sectionId: string, name: string) => {
      const trimmed = name.trim().slice(0, 80);
      if (!trimmed) return Promise.resolve();
      return persistSidebarPrefs(spaceId, (current) => ({
        ...current,
        sections: current.sections.map((sec) =>
          sec.id === sectionId ? { ...sec, name: trimmed } : sec,
        ),
      }));
    },
    deleteSection: (sectionId: string) =>
      persistSidebarPrefs(
        spaceId,
        (current) => ({
          ...current,
          sections: current.sections.filter((sec) => sec.id !== sectionId),
        }),
        "Section removed.",
      ),
    toggleSectionCollapsed: (sectionId: string) =>
      persistSidebarPrefs(spaceId, (current) => ({
        ...current,
        sections: current.sections.map((sec) =>
          sec.id === sectionId ? { ...sec, collapsed: !sec.collapsed } : sec,
        ),
      })),
    moveConversationToSection: (conversationId: string, targetSectionId: string | null) =>
      persistSidebarPrefs(spaceId, (current) => ({
        ...current,
        sections: current.sections.map((sec) => {
          const without = sec.conversation_ids.filter((id) => id !== conversationId);
          if (targetSectionId && sec.id === targetSectionId) {
            return { ...sec, conversation_ids: [...without, conversationId] };
          }
          return { ...sec, conversation_ids: without };
        }),
      })),
  };
}
