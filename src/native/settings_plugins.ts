import type {
  LaunchOnLoginSnapshot,
  NativeShortcutsSnapshot,
  SaveSettingsRequest,
  SettingsSnapshot,
  ShortcutsSnapshot,
} from "@/native/ipc";
import { detectShortcutPlatform, normalizeShortcut } from "@/shared/shortcuts/bindings";
import { browserCommands } from "@/shared/shortcuts/browser_commands";
import { defaultBindingsFor, shortcutCommandRegistry } from "@/shared/shortcuts/registry";

import { invoke } from "@/native/invoke";
export function settingsSnapshot(): Promise<SettingsSnapshot> {
  return invoke("settings_snapshot");
}

export function settingsSave(request: SaveSettingsRequest): Promise<SettingsSnapshot> {
  return invoke("settings_save", { request });
}

export function settingsLaunchOnLoginSnapshot(): Promise<LaunchOnLoginSnapshot> {
  return invoke("settings_launch_on_login_snapshot");
}

export function settingsApplyLaunchOnLogin(enabled: boolean): Promise<LaunchOnLoginSnapshot> {
  return invoke("settings_apply_launch_on_login", { enabled });
}

export async function shortcutsSnapshot(): Promise<ShortcutsSnapshot> {
  return hydrateShortcutsSnapshot(await invoke<NativeShortcutsSnapshot>("shortcuts_snapshot"));
}

export async function shortcutsReplace(
  overrides: NativeShortcutsSnapshot["overrides"],
): Promise<ShortcutsSnapshot> {
  return hydrateShortcutsSnapshot(
    await invoke<NativeShortcutsSnapshot>("shortcuts_replace", { overrides }),
  );
}

export function hydrateShortcutsSnapshot(snapshot: NativeShortcutsSnapshot): ShortcutsSnapshot {
  const detectedPlatform = detectShortcutPlatform();
  const overrides = new Map(snapshot.overrides.map((entry) => [entry.commandId, entry]));
  // Orca's implicit defaults yield to the person's existing assignments.
  // Do not persist these omissions. Clearing the override restores the default.
  const assigned = new Set(
    snapshot.overrides
      .flatMap((item) => [item.primary, item.alternate])
      .map(normalizeShortcut)
      .filter(Boolean),
  );
  const effectiveBindings = shortcutCommandRegistry.map((definition) => {
    const defaults = defaultBindingsFor(definition, detectedPlatform);
    const override = overrides.get(definition.id);
    const implicit = (key: string | null) =>
      definition.desktopOnly && assigned.has(normalizeShortcut(key)) ? null : key;
    return {
      commandId: definition.id,
      primary: override?.primary !== undefined ? override.primary : implicit(defaults.primary),
      alternate:
        override?.alternate !== undefined ? override.alternate : implicit(defaults.alternate),
      primarySource: override?.primary !== undefined ? ("user" as const) : ("default" as const),
      alternateSource: override?.alternate !== undefined ? ("user" as const) : ("default" as const),
    };
  });
  const hydrated: ShortcutsSnapshot = {
    detectedPlatform,
    commandDefinitions: [...shortcutCommandRegistry],
    effectiveBindings,
    configPath: snapshot.path,
    overrides: snapshot.overrides,
  };
  const forwarded = hydrated.commandDefinitions
    .filter(
      (definition) =>
        !definition.desktopOnly &&
        (definition.scope === "global" || definition.scope === "workspace"),
    )
    .flatMap((definition) => {
      const binding = hydrated.effectiveBindings.find(
        (candidate) => candidate.commandId === definition.id,
      );
      return [binding?.primary, binding?.alternate]
        .map(normalizeShortcut)
        .filter((value): value is string => Boolean(value))
        .map((shortcut) => ({ shortcut, allowInEditable: definition.allowInEditable }));
    });
  for (const definition of browserCommands) {
    // Cmd+C belongs to native copy inside web pages. Element picking may
    // claim it only from the browser toolbar with no text selected.
    if (definition.id === "browser.grab_element") continue;
    const shortcut = normalizeShortcut(defaultBindingsFor(definition, detectedPlatform).primary);
    if (shortcut) forwarded.push({ shortcut, allowInEditable: definition.allowInEditable });
  }
  const forwardedByShortcut = new Map<string, { shortcut: string; allowInEditable: boolean }>();
  for (const binding of forwarded) {
    const current = forwardedByShortcut.get(binding.shortcut);
    forwardedByShortcut.set(binding.shortcut, {
      shortcut: binding.shortcut,
      allowInEditable: binding.allowInEditable || Boolean(current?.allowInEditable),
    });
  }
  void invoke("browser_shortcuts_update", { bindings: [...forwardedByShortcut.values()] }).catch(
    () => undefined,
  );
  return hydrated;
}
