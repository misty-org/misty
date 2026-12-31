import { DesktopColorEditor } from "./DesktopColors";
import { LayoutEditorDialog } from "./LayoutEditorDialog";
import { ThemeStudioDialog } from "./ThemeStudioDialog";
import {
  readDensityPreset,
  readWallpaperEffects,
  WALLPAPER_GALLERY,
  WALLPAPER_PATTERNS,
  writeDensityPreset,
  writeWallpaperEffects,
  type DensityPreset,
  type WallpaperEffects,
} from "./appearanceExtras";
import {
  listInstalledFonts,
  readTypographyPrefs,
  writeTypographyPrefs,
  type TerminalCursorStyle,
  type TypographyPreferences,
} from "./typographyPrefs";
import {
  appZoomToStoredScale,
  appZoomMax,
  appZoomMin,
  appZoomStep,
  setAppZoom,
  useAppZoomValue,
} from "@/shared/hooks/useAppZoom";
import { useEffect, useRef, useState } from "react";
import { Button, FileInput, Input, Switch, Text } from "@misty-ui/desktop";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import {
  ChoiceControl,
  DropdownControl,
  SliderControl,
  stringSetting,
} from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settingsTypes";
import {
  clearContentBackdrop,
  hydrateContentBackdrop,
  setContentBackdropFile,
  setContentBackdropIdlePauseSeconds,
  setContentBackdropOpacity,
  triggerScreensaverPreview,
  useContentBackdrop,
} from "./contentBackdropStore";

export function AppearanceSection(props: SettingsContentProps) {
  const [colors, setColors] = useState(false);
  const [themeStudioOpen, setThemeStudioOpen] = useState(false);
  const [layoutEditorOpen, setLayoutEditorOpen] = useState(false);
  const [density, setDensity] = useState<DensityPreset>(() => readDensityPreset());
  const [wallpaperFx, setWallpaperFx] = useState<WallpaperEffects>(() => readWallpaperEffects());
  const [typography, setTypography] = useState<TypographyPreferences>(() => readTypographyPrefs());
  const [installedFonts, setInstalledFonts] = useState<string[]>([]);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const backdropName = useContentBackdrop((state) => state.name);
  const backdropKind = useContentBackdrop((state) => state.kind);
  const backdropOpacity = useContentBackdrop((state) => state.opacity);
  const backdropIdlePauseSeconds = useContentBackdrop((state) => state.idlePauseSeconds);
  const [opacityDraft, setOpacityDraft] = useState<number | null>(null);

  useEffect(() => {
    void hydrateContentBackdrop();
    void listInstalledFonts().then(setInstalledFonts);
  }, []);

  const updateFx = (patch: Partial<WallpaperEffects>) => {
    const next = { ...wallpaperFx, ...patch };
    setWallpaperFx(next);
    writeWallpaperEffects(next);
  };

  const updateTypography = (patch: Partial<TypographyPreferences>) => {
    const next = { ...typography, ...patch };
    setTypography(next);
    writeTypographyPrefs(next);
  };

  const fontOptions = [
    { value: "system", label: "System default" },
    ...installedFonts.map((f) => ({ value: f, label: f })),
  ];

  const displayedOpacity = opacityDraft ?? backdropOpacity;

  return (
    <>
      <SettingsRow label="Theme" description="System follows your device.">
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
        label="Workspace colors"
        description="Choose canvas and accent colors, named themes, or import from VS Code."
      >
        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            disabled={props.working}
            onClick={() => setThemeStudioOpen(true)}
          >
            Themes &amp; editor
          </Button>
          <Button variant="quiet" disabled={props.working} onClick={() => setColors(true)}>
            Quick colors
          </Button>
        </div>
        {colors ? (
          <DesktopColorEditor enabled={() => !props.working} onClose={() => setColors(false)} />
        ) : null}
        <ThemeStudioDialog open={themeStudioOpen} onClose={() => setThemeStudioOpen(false)} />
      </SettingsRow>
      <SettingsRow
        label="Layout &amp; density"
        description="Choose compact, default, or comfortable spacing and move the tab bar to top, left, or right."
      >
        <div className="flex items-center gap-2">
          <ChoiceControl
            value={density}
            disabled={props.working}
            options={[
              { value: "compact", label: "Compact" },
              { value: "default", label: "Default" },
              { value: "comfortable", label: "Comfortable" },
            ]}
            onValueChange={(value) => {
              const preset = value as DensityPreset;
              setDensity(preset);
              writeDensityPreset(preset);
            }}
          />
          <Button
            variant="secondary"
            disabled={props.working}
            onClick={() => setLayoutEditorOpen(true)}
          >
            Layout editor
          </Button>
        </div>
        <LayoutEditorDialog open={layoutEditorOpen} onClose={() => setLayoutEditorOpen(false)} />
      </SettingsRow>
      <SettingsRow
        label="Wallpaper gallery &amp; pattern"
        description="Pick a built-in wallpaper, pattern overlay, grain, tint, or limit wallpaper to the start page."
      >
        <div className="flex items-center gap-2">
          <DropdownControl
            value={wallpaperFx.galleryId}
            disabled={props.working}
            options={WALLPAPER_GALLERY.map((g) => ({ value: g.id, label: g.label }))}
            onValueChange={(galleryId) => updateFx({ galleryId })}
          />
          <DropdownControl
            value={wallpaperFx.patternId}
            disabled={props.working}
            options={WALLPAPER_PATTERNS.map((p) => ({ value: p.id, label: p.label }))}
            onValueChange={(patternId) =>
              updateFx({ patternId: patternId as WallpaperEffects["patternId"] })
            }
          />
        </div>
      </SettingsRow>
      <SettingsRow
        label="Wallpaper grain &amp; tint"
        description="Subtle film grain, tint overlay, or start-page-only scope."
      >
        <SliderControl
          value={wallpaperFx.grainPercent}
          min={0}
          max={40}
          step={2}
          disabled={props.working}
          format={(v) => `${v}%`}
          onChange={(grainPercent) => updateFx({ grainPercent })}
          onCommit={(grainPercent) => updateFx({ grainPercent })}
        />
      </SettingsRow>
      <SettingsRow label="Tint" indent>
        <Input
          type="color"
          variant="compact"
          aria-label="Wallpaper tint color"
          value={wallpaperFx.tintColor}
          onChange={(e) =>
            updateFx({
              tintColor: e.target.value,
              tintOpacity: wallpaperFx.tintOpacity === 0 ? 16 : wallpaperFx.tintOpacity,
            })
          }
          className="w-10 cursor-pointer"
        />
        <SliderControl
          value={wallpaperFx.tintOpacity}
          min={0}
          max={60}
          step={2}
          disabled={props.working}
          format={(v) => `${v}%`}
          onChange={(tintOpacity) => updateFx({ tintOpacity })}
          onCommit={(tintOpacity) => updateFx({ tintOpacity })}
        />
      </SettingsRow>
      <SettingsRow label="Start page only" indent>
        <Switch
          aria-label="Wallpaper on start page only"
          checked={wallpaperFx.startPageOnly}
          disabled={props.working}
          onCheckedChange={(startPageOnly) => updateFx({ startPageOnly })}
        />
      </SettingsRow>
      <SettingsRow
        label="Fonts"
        description="Choose interface, code, and terminal fonts with optional ligatures."
      >
        <DropdownControl
          label="Interface font"
          value={typography.interfaceFont}
          disabled={props.working}
          options={fontOptions}
          onValueChange={(interfaceFont) => updateTypography({ interfaceFont })}
        />
      </SettingsRow>
      <SettingsRow label="Code" indent>
        <DropdownControl
          label="Code font"
          value={typography.codeFont}
          disabled={props.working}
          options={fontOptions}
          onValueChange={(codeFont) => updateTypography({ codeFont })}
        />
      </SettingsRow>
      <SettingsRow label="Terminal" indent>
        <DropdownControl
          label="Terminal font"
          value={typography.terminalFont}
          disabled={props.working}
          options={fontOptions}
          onValueChange={(terminalFont) => updateTypography({ terminalFont })}
        />
      </SettingsRow>
      <SettingsRow label="Ligatures" indent>
        <Switch
          aria-label="Enable font ligatures"
          checked={typography.ligatures}
          disabled={props.working}
          onCheckedChange={(ligatures) => updateTypography({ ligatures })}
        />
      </SettingsRow>
      <SettingsRow
        label="Terminal cursor"
        description="Cursor shape and blinking inside Misty's integrated terminals."
      >
        <ChoiceControl
          value={typography.cursorStyle}
          disabled={props.working}
          options={[
            { value: "bar", label: "Bar" },
            { value: "block", label: "Block" },
            { value: "underline", label: "Underline" },
          ]}
          onValueChange={(cursorStyle) =>
            updateTypography({ cursorStyle: cursorStyle as TerminalCursorStyle })
          }
        />
      </SettingsRow>
      <SettingsRow label="Blink" indent>
        <Switch
          aria-label="Terminal cursor blink"
          checked={typography.cursorBlink}
          disabled={props.working}
          onCheckedChange={(cursorBlink) => updateTypography({ cursorBlink })}
        />
      </SettingsRow>
      <SettingsRow
        label="Content background"
        description="Image or looping video behind the content area (excluding tabs and navigation rail)."
      >
        <div className="flex items-center gap-2">
          <FileInput
            ref={fileInputRef}
            accept="image/*,video/mp4,video/webm,video/quicktime"
            onChange={(event) => {
              const file = event.target.files?.[0];
              if (file) void setContentBackdropFile(file);
              event.target.value = "";
            }}
          />
          {backdropName ? (
            <Text as="span" size="meta" tone="muted" className="max-w-36">
              {backdropName}
            </Text>
          ) : null}
          <Button
            variant="secondary"
            size="md"
            disabled={props.working}
            onClick={() => fileInputRef.current?.click()}
          >
            {backdropKind ? "Change" : "Choose file"}
          </Button>
          {backdropKind ? (
            <Button
              variant="quiet"
              size="md"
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
      <SettingsRow
        label="Screensaver"
        description="Show the screensaver after you’re idle or away, and pause any background video to save GPU and battery."
      >
        <div className="flex items-center gap-2">
          <DropdownControl
            value={String(backdropIdlePauseSeconds)}
            disabled={props.working}
            options={[
              { value: "900", label: "15 minutes" },
              { value: "1800", label: "30 minutes" },
              { value: "3600", label: "1 hour" },
              { value: "7200", label: "2 hours" },
              { value: "0", label: "Never" },
            ]}
            onValueChange={(value) => setContentBackdropIdlePauseSeconds(Number(value))}
          />
          <Button
            variant="secondary"
            size="md"
            disabled={props.working}
            onClick={() => triggerScreensaverPreview()}
          >
            Preview
          </Button>
        </div>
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
