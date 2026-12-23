import type { ShortcutCommandDefinition, ShortcutScope } from "./shortcut_types";

interface CommandOptions {
  description: string;
  category: string;
  scope?: ShortcutScope;
  aliases?: string[];
  mac?: string | null;
  macAlternate?: string | null;
  windows?: string | null;
  windowsAlternate?: string | null;
  allowInEditable?: boolean;
  repeatable?: boolean;
  nativeMenu?: boolean;
  desktopOnly?: boolean;
  allowShadowing?: boolean;
}

export function command(
  id: string,
  label: string,
  options: CommandOptions,
): ShortcutCommandDefinition {
  const windows = options.windows === undefined ? (options.mac ?? null) : options.windows;
  const windowsAlternate =
    options.windowsAlternate === undefined
      ? (options.macAlternate ?? null)
      : options.windowsAlternate;
  return {
    id,
    label,
    description: options.description,
    category: options.category,
    scope: options.scope ?? "global",
    aliases: options.aliases ?? [],
    defaults: {
      macos: { primary: options.mac ?? null, alternate: options.macAlternate ?? null },
      windows: { primary: windows, alternate: windowsAlternate },
    },
    allowInEditable: options.allowInEditable ?? false,
    repeatable: options.repeatable ?? false,
    nativeMenu: options.nativeMenu ?? false,
    ...(options.desktopOnly ? { desktopOnly: true } : {}),
    allowShadowing: options.allowShadowing ?? false,
  };
}
