import {
  appZoomToStoredScale,
  appZoomMax,
  appZoomMin,
  appZoomStep,
  setAppZoom,
  useAppZoomValue,
} from "@/shared/hooks/use_app_zoom";
import { useEffect, useRef, useState } from "react";
import { Button, Text } from "@misty/ui";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { ChoiceControl, SliderControl, stringSetting } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";
import {
  clearContentBackdrop,
  hydrateContentBackdrop,
  setContentBackdropFile,
  setContentBackdropOpacity,
  useContentBackdrop,
} from "./content_backdrop_store";

export function AppearanceSection(props: SettingsContentProps) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const backdropName = useContentBackdrop((state) => state.name);
  const backdropKind = useContentBackdrop((state) => state.kind);
  const backdropOpacity = useContentBackdrop((state) => state.opacity);
  const [opacityDraft, setOpacityDraft] = useState<number | null>(null);

  useEffect(() => {
    void hydrateContentBackdrop();
  }, []);

  const displayedOpacity = opacityDraft ?? backdropOpacity;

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
      <SettingsRow
        label="Content background"
        description="Image or looping video behind the content area (excluding tabs and Space rail)."
      >
        <div className="flex items-center gap-2">
          <input
            ref={fileInputRef}
            type="file"
            accept="image/*,video/mp4,video/webm,video/quicktime"
            className="hidden"
            onChange={(event) => {
              const file = event.target.files?.[0];
              if (file) void setContentBackdropFile(file);
              event.target.value = "";
            }}
          />
          {backdropName ? (
            <Text as="span" bare size="meta" tone="muted" className="max-w-36 truncate">
              {backdropName}
            </Text>
          ) : null}
          <Button
            variant="secondary"
            size="sm"
            disabled={props.working}
            onClick={() => fileInputRef.current?.click()}
          >
            {backdropKind ? "Change" : "Choose file"}
          </Button>
          {backdropKind ? (
            <Button
              variant="quiet"
              size="sm"
              disabled={props.working}
              onClick={() => void clearContentBackdrop()}
            >
              Remove
            </Button>
          ) : null}
        </div>
      </SettingsRow>
      {backdropKind ? (
        <SettingsRow
          label="Background opacity"
          description="How strongly the background shows behind the content area."
        >
          <SliderControl
            value={displayedOpacity}
            min={0}
            max={1}
            step={0.05}
            disabled={props.working}
            format={(value) => `${Math.round(value * 100)}%`}
            onChange={(value) => {
              setOpacityDraft(value);
              setContentBackdropOpacity(value);
            }}
            onCommit={(value) => {
              setOpacityDraft(null);
              setContentBackdropOpacity(value);
            }}
          />
        </SettingsRow>
      ) : null}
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
