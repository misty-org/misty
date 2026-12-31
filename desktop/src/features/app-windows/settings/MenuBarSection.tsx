import { useEffect, useState } from "react";
import { OptionSelect, notify } from "@misty-ui/desktop";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settingsTypes";
import { trayIconLabel, useTrayHidden } from "@/shared/lib/trayHidden";
import {
  QUIT_MODE_OPTIONS,
  readQuitMode,
  writeQuitMode,
  type AppQuitMode,
} from "@/features/app-windows/recovery/quitMode";

export function MenuBarSection(props: SettingsContentProps) {
  const hidden = useTrayHidden((state) => state.value);
  const [quitMode, setQuitMode] = useState<AppQuitMode>(() => readQuitMode());
  const activeMeta = QUIT_MODE_OPTIONS.find((opt) => opt.value === quitMode);

  useEffect(() => {
    const sync = () => setQuitMode(readQuitMode());
    window.addEventListener("misty:quit-mode-changed", sync);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener("misty:quit-mode-changed", sync);
      window.removeEventListener("storage", sync);
    };
  }, []);

  const handleQuitMode = (next: string) => {
    const mode = next as AppQuitMode;
    setQuitMode(mode);
    writeQuitMode(mode);
    const chosen = QUIT_MODE_OPTIONS.find((opt) => opt.value === mode);
    if (chosen) notify({ message: `Quit behavior set to: ${chosen.label}` });
  };

  return (
    <>
      <SettingsRow
        label={trayIconLabel()}
        description="Without it, closing the last window quits Misty."
      >
        <SwitchControl
          checked={!hidden}
          disabled={props.working}
          onChange={(shown) => useTrayHidden.getState().set(!shown)}
        />
      </SettingsRow>
      <SettingsRow
        label="When quitting Misty"
        description={
          activeMeta?.description ?? "Choose what happens when closing or quitting Misty."
        }
      >
        <OptionSelect
          aria-label="When quitting Misty"
          value={quitMode}
          disabled={props.working}
          options={QUIT_MODE_OPTIONS.map(({ value, label }) => ({ value, label }))}
          className="w-56"
          onValueChange={handleQuitMode}
        />
      </SettingsRow>
    </>
  );
}
