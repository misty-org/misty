import { settingsBoolean, useSettingsStore } from "@/features/settings";
import { browserCommands, visibleBrowserSurface } from "@/shared/shortcuts/browser_commands";
import { pageSearchSurface } from "./page_search";
import { shortcutSurface } from "./shortcut_surface";
import { createPort } from "@/shared/lib/seams";
import { useEffect, useRef } from "react";
import {
  bindingPairMatchesEvent,
  detectShortcutPlatform,
  formatShortcutLabel,
  isEditableShortcutTarget,
} from "@/shared/shortcuts/bindings";
import {
  defaultBindingsFor,
  shortcutCommandsById,
  shortcutCommandRegistry,
  type ShortcutCommandDefinition,
  type ShortcutScope,
} from "@/shared/shortcuts/registry";

export interface ShortcutInvocation {
  command: ShortcutCommandDefinition;
  event: KeyboardEvent;
  scope: ShortcutScope;
  /** Set only when the native browser forwarded this keystroke. */
  browserPageId?: string;
}

type ShortcutHandler = (invocation: ShortcutInvocation) => boolean | void;

interface HandlerRegistration {
  token: symbol;
  handler: ShortcutHandler;
  enabled: () => boolean;
  priority: number;
  order: number;
}

const handlers = new Map<string, HandlerRegistration[]>();
const claims = new Map<Element, (event: KeyboardEvent) => boolean>();
const fallbacks = new Set<(event: KeyboardEvent) => boolean>();

/** Contributed bindings run only for unclaimed workspace chords. */
export function registerShortcutFallback(handler: (event: KeyboardEvent) => boolean) {
  fallbacks.add(handler);
  return () => {
    fallbacks.delete(handler);
  };
}

export function claimShortcuts(
  element: Element,
  claim: (event: KeyboardEvent) => boolean,
): () => void {
  claims.set(element, claim);
  return () => {
    if (claims.get(element) === claim) claims.delete(element);
  };
}

function claimedByPage(event: KeyboardEvent): boolean {
  const target = event.target instanceof Node ? event.target : null;
  if (!target) return false;
  for (const [element, claim] of claims) {
    if (element.contains(target) && claim(event)) return true;
  }
  return false;
}
let nextHandlerOrder = 0;
export const shortcutScope = createPort<() => ShortcutScope>("the focused shortcut scope");
const defaultScope = (): ShortcutScope => "workspace";

export function registerShortcutHandler(
  commandId: string,
  handler: ShortcutHandler,
  enabled: () => boolean = () => true,
  priority = 0,
): () => void {
  const registration = {
    token: Symbol(commandId),
    handler,
    enabled,
    priority,
    order: nextHandlerOrder++,
  };
  handlers.set(commandId, [...(handlers.get(commandId) ?? []), registration]);
  return () => {
    const next = (handlers.get(commandId) ?? []).filter(
      (candidate) => candidate.token !== registration.token,
    );
    if (next.length) handlers.set(commandId, next);
    else handlers.delete(commandId);
  };
}

export function useShortcutHandler(
  commandId: string,
  handler: ShortcutHandler,
  enabled: boolean | (() => boolean) = true,
  priority = 0,
): void {
  const handlerRef = useRef(handler);
  const enabledRef = useRef(enabled);
  handlerRef.current = handler;
  enabledRef.current = enabled;
  useEffect(
    () =>
      registerShortcutHandler(
        commandId,
        (invocation) => handlerRef.current(invocation),
        () => {
          const current = enabledRef.current;
          return typeof current === "function" ? current() : current;
        },
        priority,
      ),
    [commandId, priority],
  );
}

export function dispatchShortcutEvent(
  event: KeyboardEvent,
  editableOverride?: boolean,
  browserPageId?: string,
): boolean {
  if (event.defaultPrevented || document.documentElement.dataset.shortcutCapture === "true")
    return false;
  const editable = editableOverride ?? isEditableShortcutTarget(event.target);
  // Only workspace traversal can claim an unmodified function key in a text field.
  const inField = editable && !event.metaKey && !event.ctrlKey && !event.altKey;
  if (inField && event.key !== "F6") return false;
  if (claimedByPage(event)) return false;
  const browser = browserPageId
    ? Array.from(document.querySelectorAll<HTMLElement>("[data-browser-shortcuts]")).find(
        (section) =>
          section.dataset.browserShortcuts === browserPageId && visibleBrowserSurface(section),
      )
    : event.target instanceof Element && event.target.closest("[data-browser-shortcuts]");
  // Delayed webview events must never operate on another tab or Space.
  if (browserPageId && !browser) return false;
  const snapshot = useSettingsStore.getState().shortcuts;
  const platform = snapshot?.detectedPlatform ?? detectShortcutPlatform();
  const effectiveById = new Map(
    snapshot?.effectiveBindings.map((binding) => [binding.commandId, binding]) ?? [],
  );

  const matches = (definition: ShortcutCommandDefinition) => {
    const storedOverride = snapshot?.overrides.find(
      (override) => override.commandId === definition.id,
    );
    const defaults = defaultBindingsFor(definition, platform);
    const effective = effectiveById.get(definition.id) ?? {
      primary: storedOverride?.primary !== undefined ? storedOverride.primary : defaults.primary,
      alternate:
        storedOverride?.alternate !== undefined ? storedOverride.alternate : defaults.alternate,
    };
    return bindingPairMatchesEvent(effective, event);
  };
  const owner = browser ? undefined : shortcutSurface(event.target);
  const search =
    !browser && !inField && (!owner || owner.scope === "tool:threads")
      ? pageSearchSurface(event, matches)
      : undefined;
  const surface = search ?? owner;
  if (surface && (event.isComposing || event.keyCode === 229 || event.getModifierState("AltGraph")))
    return false;
  const activeScope = browser
    ? "tool:browser"
    : (surface?.scope ?? (shortcutScope.maybe() ?? defaultScope)());
  const commands = browser
    ? [...browserCommands, ...shortcutCommandRegistry]
    : shortcutCommandRegistry;
  // The floating terminal is a dialog. Only its own local tab handlers
  // can use these commands there. Keep nested dialogs and PTY input intact.
  const reserved =
    event.target instanceof Element
      ? event.target.closest(
          ".xterm,.cm-editor,[data-private-editor],[role=dialog],[role=alertdialog],[role=menu]",
        )
      : null;
  const floating = reserved?.hasAttribute("data-floating-terminal-panel");
  const candidates = commands
    .filter(
      (definition) =>
        !inField ||
        definition.id === "workspace.focusNext" ||
        definition.id === "workspace.focusPrevious",
    )
    .filter((definition) => scopeIsActive(definition.scope, activeScope))
    .filter(
      (definition) =>
        !definition.desktopOnly ||
        (!browser &&
          !event.isComposing &&
          !event.getModifierState("AltGraph") &&
          (!reserved ||
            surface?.actions.has(definition.id) ||
            (floating &&
              [
                "workspace.rename_tab",
                "workspace.next_terminal_tab",
                "workspace.previous_terminal_tab",
              ].includes(definition.id)))),
    )
    .filter(
      (definition) => definition.repeatable || !event.repeat || surface?.actions.has(definition.id),
    )
    .filter((definition) => definition.allowInEditable || !editable)
    .filter(matches)
    .sort(
      (left, right) => scopeRank(right.scope, activeScope) - scopeRank(left.scope, activeScope),
    );

  for (const definition of candidates) {
    const action = surface?.actions.get(definition.id);
    if (action) {
      // Repeats and absent numbered rows stay in the open picker, even if a
      // tab command shares the chord at the workspace level.
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) action(event);
      return true;
    }
    const registrations = orderedRegistrations(definition.id);
    for (const registration of registrations) {
      if (floating && definition.desktopOnly && registration.priority < 100) continue;
      if (!registration.enabled()) continue;
      const handled = registration.handler({
        command: definition,
        event,
        scope: activeScope,
        browserPageId,
      });
      if (handled === false) continue;
      event.preventDefault();
      event.stopPropagation();
      return true;
    }
  }
  if (
    !candidates.length &&
    !editable &&
    !event.repeat &&
    !event.isComposing &&
    activeScope !== "global"
  ) {
    for (const handle of fallbacks) {
      if (!handle(event)) continue;
      event.preventDefault();
      event.stopPropagation();
      return true;
    }
  }
  return false;
}

export function invokeShortcutCommand(commandId: string, origin?: "palette"): boolean {
  const definition = shortcutCommandsById.get(commandId);
  if (!definition) return false;
  const activeScope = (shortcutScope.maybe() ?? defaultScope)();
  if (!scopeIsActive(definition.scope, activeScope)) return false;
  const target = document.activeElement;
  const editable = isEditableShortcutTarget(target);
  if (!definition.allowInEditable && editable && !(definition.desktopOnly && origin === "palette"))
    return false;
  const event = new KeyboardEvent("keydown", { cancelable: true });
  for (const registration of orderedRegistrations(commandId)) {
    if (!registration.enabled()) continue;
    const handled = registration.handler({ command: definition, event, scope: activeScope });
    if (handled === false) continue;
    return true;
  }
  return false;
}

export function canInvokeShortcutCommand(commandId: string): boolean {
  const definition = shortcutCommandsById.get(commandId);
  if (!definition) return false;
  const activeScope = (shortcutScope.maybe() ?? defaultScope)();
  if (!scopeIsActive(definition.scope, activeScope)) return false;
  return orderedRegistrations(commandId).some((registration) => registration.enabled());
}

function orderedRegistrations(commandId: string): HandlerRegistration[] {
  return [...(handlers.get(commandId) ?? [])].sort(
    (left, right) => right.priority - left.priority || right.order - left.order,
  );
}

function effectiveShortcut(commandId: string): {
  primary: string | null;
  alternate: string | null;
} {
  const snapshot = useSettingsStore.getState().shortcuts;
  const effective = snapshot?.effectiveBindings.find((binding) => binding.commandId === commandId);
  if (effective) return effective;
  const definition = shortcutCommandsById.get(commandId);
  return definition
    ? defaultBindingsFor(definition, snapshot?.detectedPlatform ?? detectShortcutPlatform())
    : { primary: null, alternate: null };
}

export function shortcutBindingMatches(commandId: string, event: KeyboardEvent) {
  return bindingPairMatchesEvent(effectiveShortcut(commandId), event);
}

export function shortcutSearchTerms(commandId: string) {
  const platform =
    useSettingsStore.getState().shortcuts?.detectedPlatform ?? detectShortcutPlatform();
  const { primary, alternate } = effectiveShortcut(commandId);
  return [primary, alternate].flatMap((key) =>
    key ? [key, key.replaceAll("+", " "), formatShortcutLabel(key, platform)] : [],
  );
}

function useEffectiveShortcut(commandId: string) {
  useSettingsStore((state) => state.shortcuts);
  return effectiveShortcut(commandId);
}

export function useShortcutLabel(commandId: string): string {
  const hintsEnabled = useSettingsStore((state) =>
    settingsBoolean(state.settings?.document ?? {}, "shortcuts", "shortcut_hints_enabled", true),
  );
  const binding = useEffectiveShortcut(commandId);
  const platform =
    useSettingsStore((state) => state.shortcuts?.detectedPlatform) ?? detectShortcutPlatform();
  const label = formatShortcutLabel(binding.primary, platform);
  return hintsEnabled && label ? label : "";
}

export function ShortcutText(props: { commandId: string; className?: string }) {
  const label = useShortcutLabel(props.commandId);
  if (!label) return null;
  return <span className={props.className}>{label}</span>;
}

function inScope(scope: ShortcutScope, activeScope: ShortcutScope): boolean {
  return scope === activeScope;
}

function scopeIsActive(scope: ShortcutScope, activeScope: ShortcutScope): boolean {
  return scope === "global" || scope === "workspace" || inScope(scope, activeScope);
}

function scopeRank(scope: ShortcutScope, activeScope: ShortcutScope): number {
  if (inScope(scope, activeScope) && scope.startsWith("tool:")) return 3;
  if (scope === "workspace") return 2;
  return 1;
}
