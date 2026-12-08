import {
  appZoomToStoredScale,
  appZoomMax,
  appZoomMin,
  appZoomStep,
  setAppZoom,
  useAppZoomValue,
} from "@/shared/hooks/use_app_zoom";
import { useState } from "react";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { ChoiceControl, SliderControl, stringSetting } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function AppearanceSection(props: SettingsContentProps) {
  return (
    <>
      <SettingsRow label="Theme" description="System follows your computer.">
        <ChoiceControl
          value={stringSetting(props.document, "appearance", "theme_mode", "dark")}
          disabled={props.working}
          options={[
            { value: "system", label: "System" },
            { value: "dark", label: "Dark" },
            { value: "light", label: "Light" },
          ]}
          onValueChange={(value) => props.onSettingChange("appearance", "theme_mode", value)}
        />
      </SettingsRow>
    </>
  );
}

export function WindowSection(props: SettingsContentProps) {
  const appZoom = useAppZoomValue();
  const [appZoomDraft, setAppZoomDraft] = useState<number | null>(null);
  const displayedAppZoom = appZoomDraft ?? appZoom;
  return (
    <>
      <SettingsRow label="App zoom" description="Also Cmd or Ctrl with +, − and 0.">
        <SliderControl
          value={displayedAppZoom}
          min={appZoomMin}
          max={appZoomMax}
          step={appZoomStep}
          disabled={props.working}
          format={(value) => `${Math.round(value * 100)}%`}
          onChange={setAppZoomDraft}
          onCommit={(value) => {
            setAppZoom(value);
            setAppZoomDraft(null);
            props.onSettingChange("appearance", "app_zoom", appZoomToStoredScale(value));
          }}
        />
      </SettingsRow>
    </>
  );
}
