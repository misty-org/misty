export type ShortcutPlatform = "macos" | "windows";

export type ShortcutScope =
  | "global"
  | "workspace"
  | "tool:space"
  | "tool:browser"
  | "tool:files"
  | "tool:terminal"
  | "tool:model-picker"
  | "tool:usage"
  | "tool:settings"
  | "tool:page";

export interface ShortcutBindingPair {
  primary: string | null;
  alternate: string | null;
}

interface ShortcutPlatformDefaults {
  macos: ShortcutBindingPair;
  windows: ShortcutBindingPair;
}

export interface ShortcutCommandDefinition {
  id: string;
  label: string;
  description: string;
  category: string;
  scope: ShortcutScope;
  aliases: string[];
  defaults: ShortcutPlatformDefaults;
  allowInEditable: boolean;
  repeatable: boolean;
  nativeMenu: boolean;
  allowShadowing: boolean;
  /** Local renderer actions excluded from native guest-page forwarding. */
  desktopOnly?: boolean;
}
