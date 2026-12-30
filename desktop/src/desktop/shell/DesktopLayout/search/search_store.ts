import { create } from "zustand";
import { readDeviceState, updateDeviceState } from "@/features/agents";
import { announceDeviceSetting, onDeviceSettingChange } from "@/shared/lib/device_setting";
import type { SearchScope } from "@/shared/lib/scoped_search";
import { noteUse, type Uses } from "@/features/search";

export const useSearchDialog = create<{
  open: boolean;
  initial: string;
  scope: SearchScope | null;
  setOpen(open: boolean, initial?: string): void;
  openScoped(scope: SearchScope): void;
  clearScope(): void;
}>((set) => ({
  open: false,
  initial: "",
  scope: null,
  setOpen: (open, initial = "") => set({ open, initial, scope: null }),
  openScoped: (scope) => set({ open: true, initial: "", scope }),
  clearScope: () => set({ scope: null }),
}));

const scope = "search-uses";

let saving = 0;
let saveEvents = 0;

async function readUses() {
  const started = saveEvents;
  try {
    const uses = (await readDeviceState<Uses>(scope)) ?? {};
    if (saving || saveEvents !== started) return;
    useSearchUses.setState({ uses, loaded: true });
  } catch {
    useSearchUses.setState({ loaded: true });
  }
}

export const useSearchUses = create<{
  uses: Uses;
  loaded: boolean;
  load(): Promise<void>;
  note(id: string, typed?: string): void;
}>((set, get) => ({
  uses: {},
  loaded: false,
  async load() {
    if (!get().loaded) await readUses();
  },
  note(id, typed = "") {
    const bump = (uses: Uses) => noteUse(uses, id, typed);
    set({ uses: bump(get().uses) });
    saving++;
    saveEvents++;
    void updateDeviceState<Uses>(scope, () => ({}), bump)
      .then(() => announceDeviceSetting(scope))
      .catch(() => undefined)
      .finally(() => {
        saving--;
        saveEvents++;
        if (!saving) void readUses();
      });
  },
}));

onDeviceSettingChange(scope, () => void readUses());

const PINNED_COMMANDS_KEY = "misty.commandPalette.pinned.v1";

function loadPinnedCommands(): string[] {
  try {
    const raw = localStorage.getItem(PINNED_COMMANDS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export const usePinnedCommands = create<{
  ids: string[];
  toggle(id: string): void;
  isPinned(id: string): boolean;
}>((set, get) => ({
  ids: loadPinnedCommands(),
  toggle: (id) =>
    set((state) => {
      const exists = state.ids.includes(id);
      const next = exists
        ? state.ids.filter((item) => item !== id)
        : [id, ...state.ids].slice(0, 24);
      try {
        localStorage.setItem(PINNED_COMMANDS_KEY, JSON.stringify(next));
      } catch {
        // ignore storage error
      }
      return { ids: next };
    }),
  isPinned: (id) => get().ids.includes(id),
}));
