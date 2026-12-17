// Adapted from T3 Code ThemeEditorHost.tsx and themeEditorStore.ts at 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { useLayoutEffect, useState, useSyncExternalStore } from "react";
import {
  ThemeEditorDialog,
  chromeColorTokens,
  parseChromePalette,
  type ChromePalette,
} from "@misty/ui";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { appThemeChangedEvent, useAppThemeStore } from "@/features/settings";
import { shortcutBindingMatches, isEditableShortcutTarget } from "@/features/shortcuts";

// Like theme mode, these literal colors are a device preference. No account,
// project, theme name, user CSS or provider data goes into the cache.
const key = "misty.device:workspace-colors-v1";
const updated = "misty:workspace-colors-changed";
function read(): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}
function decode(raw: string | null): ChromePalette {
  if (!raw || raw.length > 512) return {};
  try {
    return parseChromePalette(JSON.parse(raw)) ?? {};
  } catch {
    return {};
  }
}
function subscribe(refresh: () => void) {
  const stored = (event: StorageEvent) => {
    if (!event.key || event.key === key) refresh();
  };
  window.addEventListener("storage", stored);
  window.addEventListener(updated, refresh);
  return () => {
    window.removeEventListener("storage", stored);
    window.removeEventListener(updated, refresh);
  };
}

export function DesktopColors() {
  const mode = useAppThemeStore((state) => state.resolvedTheme);
  const saved = useSyncExternalStore(subscribe, read, () => null);
  useLayoutEffect(() => {
    const style = document.documentElement.style;
    const tokens = chromeColorTokens(mode, decode(saved)[mode]);
    const changed = Object.entries(tokens).map(([name, value]) => {
      const previous = style.getPropertyValue(name);
      const priority = style.getPropertyPriority(name);
      style.setProperty(name, value);
      return () => {
        if (style.getPropertyValue(name) === value) style.setProperty(name, previous, priority);
      };
    });
    if (!changed.length) return;
    window.dispatchEvent(new Event(appThemeChangedEvent));
    return () => {
      for (const restore of changed) restore();
      window.dispatchEvent(new Event(appThemeChangedEvent));
    };
  }, [mode, saved]);
  return null;
}

export function DesktopColorEditor({ onClose, enabled }: { onClose(): void; enabled(): boolean }) {
  const [session] = useState(() => ({
    generation: readAPISessionGeneration(),
    original: read(),
    mode: useAppThemeStore.getState().resolvedTheme,
  }));
  const [error, setError] = useState("");
  function apply(value: ChromePalette) {
    const clean = parseChromePalette(value);
    if (
      !clean ||
      !enabled() ||
      isAPISessionTransitioning() ||
      session.generation !== readAPISessionGeneration() ||
      read() !== session.original
    ) {
      setError("Settings changed. Reopen the theme editor before saving.");
      return;
    }
    try {
      if (clean.dark || clean.light) window.localStorage.setItem(key, JSON.stringify(clean));
      else window.localStorage.removeItem(key);
    } catch {
      setError("Couldn’t save colors on this desktop.");
      return;
    }
    window.dispatchEvent(new Event(updated));
    onClose();
  }
  return (
    <ThemeEditorDialog
      initial={decode(session.original)}
      appearance={session.mode}
      error={error}
      onClose={onClose}
      onApply={apply}
      onKeyDown={({ nativeEvent: event }) => {
        if (
          event.defaultPrevented ||
          event.repeat ||
          event.isComposing ||
          event.keyCode === 229 ||
          event.getModifierState("AltGraph") ||
          isEditableShortcutTarget(event.target) ||
          document.documentElement.dataset.shortcutCapture === "true" ||
          !shortcutBindingMatches("themeEditor.toggle", event)
        )
          return;
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }}
    />
  );
}
