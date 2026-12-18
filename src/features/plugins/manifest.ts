import {
  parsePluginManifest,
  satisfiesOrcaEngineRange,
  type PluginManifest,
} from "@plugin-protocol/plugins/manifest/plugin-manifest";
import { PLUGIN_SCHEMA_NEWEST_SINCE } from "@plugin-protocol/plugins/installation/plugin-host-version";
import { pluginExecutionProfile } from "@plugin-protocol/plugins/contributions/plugin-execution-profile";
import { pluginContributionSummary } from "@plugin-protocol/plugins/contributions/plugin-contribution-summary";
import { PLUGIN_CAPABILITY_KINDS } from "@plugin-protocol/plugins/capabilities/plugin-capabilities";
import { PLUGIN_CONTRIBUTION_POINTS } from "@plugin-protocol/plugins/contributions/plugin-contribution-points";
import { pluginCatalogTypes } from "@plugin-protocol/plugins/catalog/plugin-catalog-types";
import { parseKeybinding } from "@plugin-protocol/keybindings/parser";
import { PLUGIN_NEW_FILE_TEMPLATE_MAX_BYTES } from "@plugin-protocol/plugins/contributions/plugin-new-file-contribution";
import type { EditorSyntax } from "@/shared/lib/editor_syntax";
import { ELEVATED_TRUST_WARNING, isElevatedTrustRelease } from "./consent";
import { ENV_RECIPE_WARNING, readEnvRecipes, type EnvRecipeEntry } from "./env_recipes";
import { readFonts, type PluginFontEntry } from "./fonts";
import { readLanguagePacks, type PluginLanguagePack } from "./language_packs";
import { isReservedPublisher, normalizeMistyManifest } from "./misty_manifest";
import { readPluginSkills, type PluginSkillContribution, type PluginSkillEntry } from "./skills";
import { readSyntaxes } from "./syntax";
import { serverIssue } from "./plugin_servers";
import { readThemes, type ThemeFiles } from "./themes";

export const maxManifestBytes = 128 * 1024;
// A file can name only these navigation actions. It cannot supply a shortcut ID,
// an IPC method, code, an arbitrary route, arguments, or a workspace identity.
export const actionIds = new Map([
  ["worktree.history.back", "navigation.back"],
  ["worktree.history.forward", "navigation.forward"],
  ["workspace.openBoard", "workspace.open_board"],
  ["workspace.rename", "workspace.rename_local"],
  ["floatingWorkspace.maximize", "workspace.maximize_floating_terminal"],
  ["sidebar.right.toggle", "misty.contextual_companion"],
  ["view.tasks", "space.open_tasks"],
  ["sidebar.left.toggle", "workspace.toggle_sidebar"],
  ["sidebar.sleepingWorkspaces.toggle", "workspace.toggle_sleeping"],
  ["tab.rename", "workspace.rename_tab"],
  ["sidebar.explorer.toggle", "workspace.show_explorer"],
  ["sidebar.search.toggle", "workspace.search_files"],
  ["sidebar.sourceControl.toggle", "workspace.show_changes"],
  ["sidebar.checks.toggle", "workspace.show_checks"],
  ["sidebar.ports.toggle", "workspace.open_inspector"],
]);

const SUPPORTED_POINTS = new Set([
  "commands",
  "statusBarItems",
  "keybindings",
  "themes",
  "terminalThemes",
  "mcpServers",
  "newFiles",
  "syntaxes",
  "iconThemes",
  "fonts",
  "languagePacks",
  "settings",
  "panels",
  "customEditors",
  "events",
  "hooks",
  "vmRecipes",
]);

const ALLOWED_CAPABILITIES = new Set<string>(PLUGIN_CAPABILITY_KINDS);
const MAX_UI_ENTRY_BYTES = 2 * 1024 * 1024;
const MAX_PAGE_SCRIPT_BYTES = 256 * 1024;
const MAX_WASM_ENTRY_BYTES = 16 * 1024 * 1024;
const WASM_DATA_URI_PREFIX = "data:application/wasm;base64,";

function unsupported(manifest: PluginManifest, source: Source, extraCount: number) {
  const reasons: string[] = [];
  if (!satisfiesOrcaEngineRange(PLUGIN_SCHEMA_NEWEST_SINCE, manifest.engines.orca))
    reasons.push("Requires a newer manifest format.");
  if (manifest.capabilities.some((cap) => !ALLOWED_CAPABILITIES.has(cap.kind)))
    reasons.push("This plugin requests additional permissions.");
  if (source === "file" && isReservedPublisher(manifest.publisher, manifest.id))
    reasons.push("This publisher or plugin ID is reserved for official releases.");
  const points = PLUGIN_CONTRIBUTION_POINTS.filter(
    (point) => manifest.contributes[point].length && !SUPPORTED_POINTS.has(point),
  );
  if (points.length) reasons.push(`Unsupported contributions include ${points.join(", ")}.`);
  const commands = manifest.contributes.commands;
  if (manifest.contributes.keybindings.some((b) => parseKeybinding(b.key)?.doubleTapModifier))
    reasons.push("Double-tap shortcuts are unavailable.");
  if (commands.some((c) => !c.action || !actionIds.has(c.action) || c.replaces))
    reasons.push("One or more commands require unavailable actions.");
  if (
    !commands.length &&
    !manifest.contributes.statusBarItems.length &&
    !points.length &&
    !manifest.contributes.mcpServers.length &&
    !manifest.contributes.newFiles.length &&
    !manifest.contributes.syntaxes.length &&
    !manifest.contributes.themes.length &&
    !manifest.contributes.iconThemes.length &&
    !manifest.contributes.terminalThemes.length &&
    !manifest.contributes.fonts.length &&
    !manifest.contributes.languagePacks.length &&
    !manifest.contributes.settings.length &&
    !manifest.contributes.panels.length &&
    !manifest.contributes.customEditors.length &&
    !manifest.contributes.events.length &&
    !manifest.contributes.hooks.length &&
    !manifest.contributes.vmRecipes.length &&
    !extraCount
  )
    reasons.push("There are no contributions to install.");
  return reasons;
}

export type Release = ReturnType<typeof inspect>;
export type Source = "bundled" | "file" | "catalog";
export type CatalogPin = { commit: string; contentHash: string };
export function inspect(
  text: string,
  source: Source = "file",
  files: ThemeFiles = {},
  pin?: CatalogPin,
) {
  if (
    source === "catalog" &&
    (!pin || !/^[a-f0-9]{40}$/.test(pin.commit) || !/^[a-f0-9]{64}$/.test(pin.contentHash))
  )
    throw Error("Missing catalog release information.");
  if (new TextEncoder().encode(text).length > maxManifestBytes)
    throw new Error("The manifest exceeds 128 KB.");
  const {
    normalized,
    skills: declaredSkills,
    tuiPanels,
    sdkRoomEditorIds,
    declaredTools,
    mistyCapabilities,
    workerSpec,
    mistyHooks,
    mistyEvents,
    connectors,
    pageScripts,
    browserActions,
    browserScriptHosts,
    mistyNative,
  } = normalizeMistyManifest(JSON.parse(text));
  const parsed = parsePluginManifest(normalized);
  if (!parsed.ok) throw new Error(parsed.error);
  const m = parsed.manifest;
  const names = new Set<string>();
  for (const server of m.contributes.mcpServers) {
    const issue = serverIssue(server);
    if (issue) throw new Error(issue);
    if (names.has(server.name.toLowerCase())) throw new Error("MCP server names must be unique.");
    names.add(server.name.toLowerCase());
  }
  const { palettes, issues, warnings, assets } = readThemes(m, files);
  for (const { template, title } of m.contributes.newFiles) {
    if (template === undefined) continue;
    const value = Object.hasOwn(files, template) ? files[template] : undefined;
    if (typeof value !== "string") {
      issues.push(title + " needs its template. Import the plugin folder.");
    } else if (
      value.includes("\0") ||
      new TextEncoder().encode(value).length > PLUGIN_NEW_FILE_TEMPLATE_MAX_BYTES
    ) {
      issues.push(title + " needs a UTF-8 text template up to 256 KB.");
    } else assets[template] = value;
  }
  for (const uiSurface of [...m.contributes.panels, ...m.contributes.customEditors]) {
    const value = Object.hasOwn(files, uiSurface.entry) ? files[uiSurface.entry] : undefined;
    if (typeof value !== "string") {
      issues.push(`${uiSurface.title} needs ${uiSurface.entry}. Import the plugin folder.`);
    } else if (
      value.includes("\0") ||
      new TextEncoder().encode(value).length > MAX_UI_ENTRY_BYTES
    ) {
      issues.push(`${uiSurface.title} entry ${uiSurface.entry} must be UTF-8 text up to 2 MB.`);
    } else {
      assets[uiSurface.entry] = value;
    }
  }
  const profile = pluginExecutionProfile(m);
  const workerEntry = workerSpec?.entry ?? (profile === "trusted-worker" ? m.main : undefined);
  if (workerEntry) {
    const value = Object.hasOwn(files, workerEntry) ? files[workerEntry] : undefined;
    const isWasm = workerEntry.toLowerCase().endsWith(".wasm");
    if (typeof value !== "string") {
      issues.push(`Worker requires ${workerEntry}. Import the plugin folder.`);
    } else if (isWasm) {
      if (!value.startsWith(WASM_DATA_URI_PREFIX)) {
        issues.push(`Worker entry ${workerEntry} must be a valid WebAssembly binary.`);
      } else {
        const b64 = value.slice(WASM_DATA_URI_PREFIX.length);
        const estimatedBytes = Math.floor((b64.length * 3) / 4);
        if (estimatedBytes > MAX_WASM_ENTRY_BYTES) {
          issues.push(`Worker entry ${workerEntry} exceeds 16 MB.`);
        } else {
          assets[workerEntry] = value;
        }
      }
    } else if (
      value.includes("\0") ||
      new TextEncoder().encode(value).length > MAX_UI_ENTRY_BYTES
    ) {
      issues.push(`Worker entry ${workerEntry} must be UTF-8 text up to 2 MB.`);
    } else {
      assets[workerEntry] = value;
    }
  }
  for (const connector of connectors) {
    const value = Object.hasOwn(files, connector.openapi) ? files[connector.openapi] : undefined;
    if (typeof value !== "string") {
      issues.push(`${connector.name} needs ${connector.openapi}. Import the plugin folder.`);
    } else if (
      value.includes("\0") ||
      new TextEncoder().encode(value).length > MAX_UI_ENTRY_BYTES
    ) {
      issues.push(`${connector.name} OpenAPI spec must be UTF-8 JSON up to 2 MB.`);
    } else {
      assets[connector.openapi] = value;
    }
  }
  for (const ps of pageScripts) {
    const code = Object.hasOwn(files, ps.entry) ? files[ps.entry] : undefined;
    if (typeof code !== "string") {
      issues.push(`Page script ${ps.id} needs ${ps.entry}. Import the plugin folder.`);
    } else if (
      code.includes("\0") ||
      new TextEncoder().encode(code).length > MAX_PAGE_SCRIPT_BYTES
    ) {
      issues.push(`Page script ${ps.id} must be UTF-8 text up to 256 KB.`);
    } else {
      assets[ps.entry] = code;
    }
    if (ps.css) {
      const css = Object.hasOwn(files, ps.css) ? files[ps.css] : undefined;
      if (typeof css !== "string") {
        issues.push(`Page script ${ps.id} needs ${ps.css}. Import the plugin folder.`);
      } else if (
        css.includes("\0") ||
        new TextEncoder().encode(css).length > MAX_PAGE_SCRIPT_BYTES
      ) {
        issues.push(`Page script CSS ${ps.css} must be UTF-8 text up to 256 KB.`);
      } else {
        assets[ps.css] = css;
      }
    }
  }
  for (const action of browserActions) {
    const popup = Object.hasOwn(files, action.popup) ? files[action.popup] : undefined;
    if (typeof popup !== "string") {
      issues.push(`${action.title} needs ${action.popup}. Import the plugin folder.`);
    } else if (
      popup.includes("\0") ||
      new TextEncoder().encode(popup).length > MAX_UI_ENTRY_BYTES
    ) {
      issues.push(`${action.title} popup ${action.popup} must be UTF-8 text up to 2 MB.`);
    } else {
      assets[action.popup] = popup;
    }
  }
  for (const [path, value] of Object.entries(files)) {
    if (Object.hasOwn(assets, path) || typeof value !== "string") continue;
    if (
      m.contributes.panels.length ||
      m.contributes.customEditors.length ||
      browserActions.length
    ) {
      assets[path] = value;
    }
  }
  let syntaxes: EditorSyntax[] = [];
  try {
    syntaxes = readSyntaxes(m, files, assets);
  } catch {
    issues.push(
      "Include valid TextMate grammars and language configurations in the plugin folder.",
    );
  }
  // Never let publisher text supplied by a local file impersonate a bundled signer.
  const key = `${source}.${m.id}`;
  const { fonts, issues: fontIssues } = readFonts(m, files, assets, key);
  const { languagePacks, issues: packIssues } = readLanguagePacks(m, files, assets, key);
  const { skills, issues: skillIssues } = readPluginSkills(declaredSkills, files, assets);
  const { recipes: envRecipes, issues: recipeIssues } = readEnvRecipes(
    m.contributes.vmRecipes.map((r) => r.path),
    files,
    assets,
  );
  issues.push(...fontIssues, ...packIssues, ...skillIssues, ...recipeIssues);
  const baseContributions = pluginContributionSummary(m);
  const contributions = [
    ...baseContributions,
    ...skills.map((skill) => ({
      kind: "skills" as const,
      name: skill.name,
      detail: skill.path,
    })),
    ...tuiPanels.map((panel) => ({
      kind: "panels" as const,
      name: panel.title,
      detail: `tui (${panel.command[0]})`,
    })),
    ...declaredTools.map((tool) => ({
      kind: "tools" as const,
      name: tool.name,
      detail: tool.safety,
    })),
    ...mistyHooks.map((hook) => ({
      kind: "hooks" as const,
      name: hook.event,
      detail: hook.onError ?? "pass",
    })),
    ...mistyEvents.map((event) => ({
      kind: "events" as const,
      name: event,
      detail: undefined,
    })),
    ...connectors.map((connector) => ({
      kind: "connectors" as const,
      name: connector.name,
      detail: connector.openapi,
    })),
    ...pageScripts.map((ps) => ({
      kind: "pageScripts" as const,
      name: ps.id,
      detail: ps.matches.join(", "),
    })),
    ...browserActions.map((action) => ({
      kind: "browserActions" as const,
      name: action.title,
      detail: action.ui,
    })),
  ];
  const extraCount =
    declaredSkills.length +
    tuiPanels.length +
    declaredTools.length +
    mistyHooks.length +
    mistyEvents.length +
    connectors.length +
    pageScripts.length +
    browserActions.length;
  const allWarnings = [
    ...(parsed.warnings ?? []),
    ...warnings,
    ...(isElevatedTrustRelease(profile, workerSpec?.runtime) ? [ELEVATED_TRUST_WARNING] : []),
    ...(envRecipes.length > 0 ? [ENV_RECIPE_WARNING] : []),
  ];
  return {
    key,
    assets,
    palettes,
    syntaxes,
    fonts: fonts as PluginFontEntry[],
    languagePacks: languagePacks as PluginLanguagePack[],
    skills: skills as PluginSkillEntry[],
    declaredSkills: declaredSkills as PluginSkillContribution[],
    tuiPanels,
    sdkRoomEditorIds,
    declaredTools,
    mistyCapabilities,
    workerSpec,
    mistyHooks,
    mistyEvents,
    connectors,
    pageScripts,
    browserActions,
    browserScriptHosts,
    envRecipes: envRecipes as EnvRecipeEntry[],
    mistyNative,
    pin,
    identity: JSON.stringify([
      text,
      Object.keys(assets)
        .sort()
        .map((key) => [key, assets[key]]),
      pin?.commit,
      pin?.contentHash,
    ]),
    text,
    source,
    manifest: m,
    profile,
    types: pluginCatalogTypes(m),
    contributions,
    warnings: allWarnings,
    unsupported: [...unsupported(m, source, extraCount), ...issues],
  };
}

function bundle(
  id: string,
  name: string,
  description: string,
  actions: {
    title: string;
    action: string;
    text: string;
    icon: string;
    alignment?: "left" | "right";
  }[],
) {
  return inspect(
    JSON.stringify({
      manifestVersion: 2,
      execution: "declarative",
      id,
      name,
      description,
      version: "1.0.0",
      engines: { orca: ">=1.4.300" },
      capabilities: [],
      contributes: {
        commands: actions.map(({ title, action }, i) => ({ id: `open-${i}`, title, action })),
        statusBarItems: actions.map(({ title, text, icon, alignment }, i) => ({
          id: `item-${i}`,
          text,
          icon,
          tooltip: title,
          command: `open-${i}`,
          alignment,
        })),
      },
    }),
    "bundled",
  );
}
export const bundled = [
  bundle(
    "history",
    "Workspace history",
    "Go back or forward from the left edge of the status bar.",
    [
      {
        title: "Go back",
        action: "worktree.history.back",
        text: "Back",
        icon: "layers",
        alignment: "left",
      },
      {
        title: "Go forward",
        action: "worktree.history.forward",
        text: "Forward",
        icon: "next",
        alignment: "left",
      },
    ],
  ),
  bundle("chat", "Chat panel", "Open or close the chat panel without leaving your current view.", [
    { title: "Toggle chat panel", action: "sidebar.right.toggle", text: "Chat", icon: "bell" },
  ]),
  bundle("projects", "Project shortcut", "Open the current Space’s projects from the status bar.", [
    { title: "Open projects", action: "view.tasks", text: "Projects", icon: "folder" },
  ]),
];
