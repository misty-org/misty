import { useLayoutEffect } from "react";
import {
  PluginStatusBarItems,
  usePluginFileIcons,
  usePluginPalette,
  type PluginStatusContribution,
} from "@misty/ui";
import { commandRegistry } from "@/features/commands";
import {
  detectShortcutPlatform,
  invokeShortcutCommand,
  registerShortcutFallback,
} from "@/features/shortcuts";
import { keyMatches, modifierStateMatches } from "@plugin-protocol/keybindings/matching-key";
import { parseKeybinding } from "@plugin-protocol/keybindings/parser";
import { pluginCommandKeybindingActionId } from "@plugin-protocol/plugins/contributions/plugin-command-actions";
import { registerBrowserActionRenderer } from "@/shared/lib/plugin_browser_actions";
import { syncExtensionPageScripts } from "./browser_scripts";
import { usePluginLibrary, type Installation } from "./library";
import { registerPluginFonts } from "./fonts";
import { registerLanguagePacks } from "./language_packs";
import { PluginPanelHost } from "./PluginPanelHost";
import { registerPluginSurfaces } from "./plugin_surfaces";
import { registerExtensionTools } from "./plugin_tools_bridge";
import { PluginNewFiles } from "./PluginNewFiles";
import { registerSyntaxes } from "./syntax";
import { actionIds } from "./manifest";

function active(installed: Installation[], workspace: boolean) {
  return installed.flatMap(({ release, enabled }) => {
    if (!enabled || release.unsupported.length) return [];
    const commands = new Map<string, { title: string; target: string }>();
    for (const c of release.manifest.contributes.commands) {
      const target = c.action && actionIds.get(c.action);
      if (!target || (!workspace && (c.when === "workspace" || c.action === "view.tasks")))
        continue;
      commands.set(c.id, { title: c.title, target });
    }
    return [{ release, commands }];
  });
}

export function activatePlugins(installed: Installation[], workspace: boolean, scope = "") {
  const disposers: (() => void)[] = [];
  const bindings: { parsed: NonNullable<ReturnType<typeof parseKeybinding>>; target: string }[] =
    [];
  disposers.push(registerSyntaxes(installed));
  disposers.push(registerPluginFonts(installed));
  disposers.push(registerLanguagePacks(installed));
  disposers.push(registerPluginSurfaces(installed));
  disposers.push(registerExtensionTools(installed, scope));
  for (const row of installed) {
    if (!row.release.pageScripts.length) continue;
    const key = row.release.key;
    if (row.enabled && !row.release.unsupported.length) {
      const scripts = row.release.pageScripts.flatMap((ps) => {
        const code = row.release.assets[ps.entry];
        if (typeof code !== "string") return [];
        const css = ps.css ? row.release.assets[ps.css] : undefined;
        return [{ id: ps.id, matches: ps.matches, runAt: ps.runAt, code, ...(css ? { css } : {}) }];
      });
      void syncExtensionPageScripts(key, scripts);
      disposers.push(() => {
        void syncExtensionPageScripts(key, []);
      });
    } else {
      void syncExtensionPageScripts(key, []);
    }
  }
  let live = true;
  for (const { release, commands } of active(installed, workspace)) {
    const { manifest: m, key } = release;
    for (const [id, { title, target }] of commands) {
      disposers.push(
        commandRegistry.register({
          id: pluginCommandKeybindingActionId(key, id),
          title: () => `${m.name} / ${title}`,
          keywords: () => ["plugin", key, title],
          run: () =>
            requestAnimationFrame(() => {
              if (live) invokeShortcutCommand(target);
            }),
        }),
      );
    }
    for (const panel of m.contributes.panels) {
      const panelKey = `${key}:${panel.id}`;
      disposers.push(
        commandRegistry.register({
          id: `plugin:panel:${panelKey}`,
          title: () => `${m.name} / Open ${panel.title}`,
          keywords: () => ["plugin", "panel", key, panel.title],
          run: () => {
            if (live) {
              window.dispatchEvent(
                new CustomEvent("misty:open-plugin-panel", { detail: { panelKey } }),
              );
            }
          },
        }),
      );
    }
    for (const tui of release.tuiPanels) {
      const panelKey = `${key}:tui:${tui.id}`;
      disposers.push(
        commandRegistry.register({
          id: `plugin:panel:${panelKey}`,
          title: () => `${m.name} / Open ${tui.title}`,
          keywords: () => ["plugin", "panel", "tui", "herdr", key, tui.title],
          run: () => {
            if (live) {
              window.dispatchEvent(
                new CustomEvent("misty:open-plugin-panel", { detail: { panelKey } }),
              );
            }
          },
        }),
      );
    }
    for (const binding of m.contributes.keybindings) {
      const command = commands.get(binding.command);
      const parsed = parseKeybinding(binding.key);
      if (command && parsed && !parsed.doubleTapModifier)
        bindings.push({ parsed, target: command.target });
    }
  }
  if (bindings.length)
    disposers.push(
      registerShortcutFallback((event) => {
        if (
          !live ||
          (event.target instanceof Element &&
            event.target.closest(".xterm,[role=dialog],[role=alertdialog]"))
        )
          return false;
        const platform = detectShortcutPlatform() === "macos" ? "darwin" : "win32";
        for (const { parsed, target } of bindings) {
          if (
            modifierStateMatches(parsed, event, platform) &&
            keyMatches(parsed.key, event, parsed, platform)
          )
            return invokeShortcutCommand(target);
        }
        return false;
      }),
    );
  return () => {
    live = false;
    disposers.forEach((dispose) => dispose());
  };
}

type RuntimeProps = { scope: string; workspace: boolean };
export function PluginRuntime({ scope, workspace }: RuntimeProps) {
  const { installed } = usePluginLibrary(scope);
  const selected = installed.flatMap((row) =>
    row.enabled ? row.release.palettes.filter((p) => row.selected?.[p.kind] === p.id) : [],
  );
  usePluginFileIcons(selected.find((p) => p.kind === "icons")?.icons);
  usePluginPalette(
    selected.find((p) => p.kind === "app")?.colors,
    selected.find((p) => p.kind === "terminal")?.colors,
  );
  useLayoutEffect(
    () =>
      registerBrowserActionRenderer((action) => (
        <PluginPanelHost panel={{ ...action, whenHidden: "close" }} />
      )),
    [],
  );
  useLayoutEffect(
    () => activatePlugins(installed, workspace, scope),
    [scope, installed, workspace],
  );
  return <PluginNewFiles key={scope} installed={installed} />;
}

export function InstalledPluginStatus({
  scope,
  workspace,
  alignment,
}: RuntimeProps & { alignment: "left" | "right" }) {
  const { installed } = usePluginLibrary(scope);
  const actions = new Map<string, () => void>();
  const contributions: PluginStatusContribution[] = active(installed, workspace).map(
    ({ release, commands }, i) => {
      const { manifest: m } = release;
      return {
        id: `installed-${i}`,
        name: m.name,
        items: m.contributes.statusBarItems.map((item, j) => {
          if (!item.command) return item;
          const target = commands.get(item.command)?.target;
          const id = `installed.${i}.${j}`;
          if (target)
            actions.set(id, () => {
              if (!invokeShortcutCommand(target)) throw new Error("Action unavailable");
            });
          return { ...item, command: id };
        }),
      };
    },
  );
  return (
    <PluginStatusBarItems alignment={alignment} contributions={contributions} commands={actions} />
  );
}
