export interface UserSidebarSection {
  id: string;
  name: string;
  position: number;
  conversation_ids: string[];
  collapsed?: boolean;
}

export interface UserSpaceSidebarPrefs {
  sections: UserSidebarSection[];
  favorites: string[];
  hide_muted: boolean;
}

export const GENERAL_CHANNEL_KEY = "general";

export function emptySidebarPrefs(): UserSpaceSidebarPrefs {
  return { sections: [], favorites: [], hide_muted: false };
}
