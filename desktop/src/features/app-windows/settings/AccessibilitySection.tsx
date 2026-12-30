import { useState } from "react";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { booleanSetting, SliderControl, SwitchControl } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";
import {
  appZoomMax,
  appZoomMin,
  appZoomStep,
  appZoomToStoredScale,
  setAppZoom,
  useAppZoomValue,
} from "@/shared/hooks/use_app_zoom";
import {
  readAccessibilityExtras,
  writeAccessibilityExtras,
  type AccessibilityExtras,
} from "./appearance_extras";

export function AccessibilitySection(props: SettingsContentProps) {
  const [extras, setExtras] = useState<AccessibilityExtras>(() => readAccessibilityExtras());
  const appZoom = useAppZoomValue();
  const [zoomDraft, setZoomDraft] = useState<number | null>(null);

  const updateExtras = (patch: Partial<AccessibilityExtras>) => {
    const next = { ...extras, ...patch };
    setExtras(next);
    writeAccessibilityExtras(next);
  };

  return (
    <>
      <SettingsRow
        label="Reduce motion"
        description="Panels and menus appear without sliding or fading. Spinners keep turning."
      >
        <SwitchControl
          checked={booleanSetting(props.document, "appearance", "reduce_motion", false)}
          disabled={props.working}
          onChange={(value) => props.onSettingChange("appearance", "reduce_motion", value)}
        />
      </SettingsRow>
      <SettingsRow label="Contrast" description="Adjust interface contrast between 70% and 130%.">
        <SliderControl
          value={extras.contrastPercent}
          min={70}
          max={130}
          step={5}
          disabled={props.working}
          format={(v) => `${v}%`}
          onChange={(contrastPercent) => updateExtras({ contrastPercent })}
          onCommit={(contrastPercent) => updateExtras({ contrastPercent })}
        />
      </SettingsRow>
      <SettingsRow
        label="Animation duration"
        description="Scale transition and animation durations (0% disables, 100% is default, 200% slows down)."
      >
        <SliderControl
          value={extras.animationScalePercent}
          min={0}
          max={200}
          step={10}
          disabled={props.working}
          format={(v) => `${v}%`}
          onChange={(animationScalePercent) => updateExtras({ animationScalePercent })}
          onCommit={(animationScalePercent) => updateExtras({ animationScalePercent })}
        />
      </SettingsRow>
      <SettingsRow label="Zoom" description="Scale the entire interface from 67% to 300%.">
        <SliderControl
          value={zoomDraft ?? appZoom}
          min={appZoomMin}
          max={appZoomMax}
          step={appZoomStep}
          disabled={props.working}
          format={(v) => `${Math.round(v * 100)}%`}
          onChange={setZoomDraft}
          onCommit={(value) => {
            setAppZoom(value);
            setZoomDraft(null);
            props.onSettingChange("appearance", "app_zoom", appZoomToStoredScale(value));
          }}
        />
      </SettingsRow>
    </>
  );
}
