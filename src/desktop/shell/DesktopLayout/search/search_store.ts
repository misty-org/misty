import { create } from "zustand";
import { readDeviceState, updateDeviceState } from "@/features/agents";
import { announceDeviceSetting, onDeviceSettingChange } from "@/shared/lib/device_setting";
import type { SearchScope } from "@/shared/lib/scoped_search";
import { fold, type Use } from "@/features/search";

export const useSearchDialog = create<{
  open: boolean;
  initial: string;
  scope: SearchScope | null;
  newTab: boolean;
  setOpen(open: boolean, initial?: string, newTab?: boolean): void;
  openScoped(scope: SearchScope): void;
  clearScope(): void;
}>((set) => ({
  open: false,
  initial: "",
  scope: null,
  newTab: false,
  setOpen: (open, initial = "", newTab = false) => set({ open, initial, scope: null, newTab }),
  openScoped: (scope) => set({ open: true, initial: "", scope, newTab: false }),
  clearScope: () => set({ scope: null }),
}));

type Uses = Record<string, Use>;
const scope = "search-uses";
const kept = 300;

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
    const words = fold(typed.trim());
    const bump = (uses: Uses): Uses => {
      const earlier = uses[id]?.typed ?? [];
      const recent = words
        ? [words, ...earlier.filter((one) => one !== words)].slice(0, 6)
        : earlier;
      const next = {
        ...uses,
        [id]: {
          count: (uses[id]?.count ?? 0) + 1,
          last: Date.now(),
          ...(recent.length ? { typed: recent } : {}),
        },
      };
      const ids = Object.keys(next);
      if (ids.length <= kept) return next;
      ids.sort((a, b) => next[b].last - next[a].last);
      return Object.fromEntries(ids.slice(0, kept).map((key) => [key, next[key]]));
    };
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
