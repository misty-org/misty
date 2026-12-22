import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { vimStart, type VimState } from "./vim_keys";

const savedVim = createDeviceSetting<boolean>({
  scope: "composer-vim",
  defaults: false,
  normalize: (stored) => stored === true,
});

export const useComposerVim = create<{
  on: boolean;
  state: VimState;
  toggle(on?: boolean): void;
  reset(): void;
}>((set, get) => ({
  on: savedVim.getState().value,
  state: vimStart(),
  toggle: (on = !get().on) => {
    restored = true;
    set({ on, state: vimStart() });
    savedVim.getState().set(on);
  },
  reset: () => set({ state: { ...get().state, mode: "insert", pending: "" } }),
}));

let restored = false;
savedVim.subscribe(({ value, loaded }) => {
  if (!loaded || restored) return;
  restored = true;
  useComposerVim.setState({ on: value });
});
