// T3 Code commandPaletteCommands.ts and CommandPaletteThemeItems.tsx at 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { DesktopColorEditor } from "@/features/app-windows";
import { Monitor, Moon, Sun } from "lucide-react";
import { useRef, useState } from "react";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  Dialog,
  DialogContent,
  DialogTitle,
  notify,
} from "@misty/ui";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import {
  selectAppearancePreferences,
  useDevicePreferences,
  useSettingsStore,
  type AppThemeMode,
} from "@/features/settings";
import { useShortcutHandler } from "@/features/shortcuts";

const options = [
  { mode: "system", label: "System", icon: Monitor },
  { mode: "light", label: "Light", icon: Sun },
  { mode: "dark", label: "Dark", icon: Moon },
] as const;

function theme() {
  return selectAppearancePreferences(useSettingsStore.getState().settings?.document).themeMode;
}

export function AppearanceShortcuts() {
  const [open, setOpen] = useState(false);
  const [edit, setEdit] = useState(false);
  const pending = useRef(false);
  const generation = useRef(readAPISessionGeneration());
  const ready = () => {
    const preferences = useDevicePreferences.getState();
    return (
      !pending.current &&
      generation.current === readAPISessionGeneration() &&
      !isAPISessionTransitioning() &&
      preferences.ready &&
      !preferences.dirty &&
      !!useSettingsStore.getState().settings &&
      !useSettingsStore.getState().working
    );
  };
  const available = () =>
    !open &&
    !edit &&
    ready() &&
    !document.activeElement?.closest(
      "[data-tab-kept],[data-terminal-pane],[data-terminal-stage],.xterm,.cm-editor,[data-private-editor],[data-browser-shortcuts]",
    ) &&
    !document.querySelector(
      "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed])",
    );

  const choose = async (mode: AppThemeMode) => {
    setOpen(false);
    if (!ready() || theme() === mode) return;
    pending.current = true;
    try {
      await useDevicePreferences.getState().edit("app.appearance.theme", mode);
      if (generation.current === readAPISessionGeneration())
        notify({
          message: options.find((option) => option.mode === mode)?.label + " appearance selected.",
        });
    } catch {
      if (generation.current === readAPISessionGeneration())
        notify({ message: "Couldn’t save this appearance.", tone: "error" });
    } finally {
      pending.current = false;
    }
  };
  useShortcutHandler(
    "appearance.cycle",
    ({ event }) => {
      if (event.repeat || event.isComposing || event.keyCode === 229) return false;
      const current = theme();
      const index = options.findIndex((option) => option.mode === current);
      void choose(options[(index + 1) % options.length]!.mode);
    },
    available,
  );
  useShortcutHandler(
    "theme.select",
    ({ event }) => {
      if (event.repeat || event.isComposing || event.keyCode === 229) return false;
      setOpen(true);
    },
    available,
  );
  useShortcutHandler(
    "themeEditor.toggle",
    ({ event }) => {
      if (event.repeat || event.isComposing || event.keyCode === 229) return false;
      setEdit(true);
    },
    available,
  );
  if (edit) return <DesktopColorEditor onClose={() => setEdit(false)} enabled={ready} />;
  if (!open) return null;
  const current = theme();
  return (
    <Dialog open onOpenChange={setOpen}>
      <DialogContent
        placement="top"
        size="sm"
        aria-describedby={undefined}
        className="gap-0 overflow-hidden p-0"
      >
        <DialogTitle className="sr-only">Choose appearance</DialogTitle>
        <Command label="Choose appearance" loop defaultValue={current}>
          <CommandInput aria-label="Find appearance" placeholder="Find appearance" />
          <CommandList>
            <CommandEmpty>No matching appearance</CommandEmpty>
            {options.map(({ mode, label, icon }) => (
              <CommandItem
                key={mode}
                value={mode}
                icon={icon}
                label={label}
                checked={current === mode}
                onSelect={() => void choose(mode)}
              />
            ))}
          </CommandList>
        </Command>
      </DialogContent>
    </Dialog>
  );
}
