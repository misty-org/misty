import { useState, type KeyboardEvent } from "react";
import { Link2, RotateCcw, RotateCw, Unlink2, X } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  Input,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  Text,
} from "@misty-ui/desktop";
import {
  clampViewportEdge,
  VIEWPORT_MAX_EDGE,
  VIEWPORT_MIN_EDGE,
  viewportPresets,
  viewportScaleOptions,
} from "@/features/browser/settings/browserDisplay";
import type { WebTab } from "./browserTabs";
import {
  resetViewport,
  rotateViewport,
  selectViewportPreset,
  setViewportBarOpen,
  setViewportDimensions,
  setViewportScale,
  toggleViewportRatioLock,
  useTabViewport,
} from "./viewportStore";

type Axis = "width" | "height";

interface DimensionDraft {
  width: string;
  height: string;
  dirty: boolean;
}

/** Responsive device viewport controls shown above a browser tab when toggled on. */
export function BrowserViewportBar({ tab }: { tab?: WebTab }) {
  const viewport = useTabViewport(tab);
  const [draft, setDraft] = useState<DimensionDraft | null>(null);

  if (!tab || !viewport.barOpen) return null;

  const { mode, width, height, preset, scale, ratioLocked, hasOverride } = viewport;
  const ratio = height > 0 ? width / height : 1;
  const values: DimensionDraft = draft ?? {
    width: String(width),
    height: String(height),
    dirty: false,
  };

  const commit = (next: DimensionDraft) => {
    const parsedWidth = Number(next.width);
    const parsedHeight = Number(next.height);
    if (!Number.isFinite(parsedWidth) || !Number.isFinite(parsedHeight)) {
      setDraft(null);
      return;
    }
    setViewportDimensions(tab.id, clampViewportEdge(parsedWidth), clampViewportEdge(parsedHeight));
    setDraft(null);
  };

  const changeAxis = (axis: Axis, raw: string): DimensionDraft => {
    const next: DimensionDraft = { ...values, [axis]: raw, dirty: true };
    const numeric = Number(raw);
    if (ratioLocked && Number.isFinite(numeric) && numeric > 0) {
      if (axis === "width") next.height = String(clampViewportEdge(numeric / ratio));
      else next.width = String(clampViewportEdge(numeric * ratio));
    }
    return next;
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>, axis: Axis) => {
    if (event.key === "Escape") {
      event.preventDefault();
      setDraft(null);
      event.currentTarget.blur();
    } else if (event.key === "Enter") {
      event.preventDefault();
      commit(draft ?? values);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const step = (event.key === "ArrowUp" ? 1 : -1) * (event.shiftKey ? 10 : 1);
      const current = Number(values[axis]) || (axis === "width" ? width : height);
      const next = changeAxis(axis, String(clampViewportEdge(current + step)));
      setDraft(next);
      commit(next);
    }
  };

  const presetLabel = mode === "fit" ? "Fit pane" : (preset?.label ?? "Custom");
  const scaleLabel = scale === null ? "Auto" : `${scale}%`;

  return (
    <FramedBar
      size="tools"
      aria-label="Viewport size"
      className="border-t"
      start={
        <div className="flex min-w-0 items-center gap-1.5">
          <DropdownMenu>
            <MenuTrigger label="Viewport preset" value={presetLabel} fit />
            <DropdownMenuContent align="start" width="lg">
              <MenuRadioGroup
                value={mode === "fit" ? "fill" : (preset?.id ?? "custom")}
                onValueChange={(value) => {
                  setDraft(null);
                  selectViewportPreset(tab.id, value);
                }}
              >
                <MenuRadioItem value="fill" label="Fit pane" />
                <MenuSeparator />
                {viewportPresets.map((item) => (
                  <MenuRadioItem
                    key={item.id}
                    value={item.id}
                    label={item.label}
                    state={
                      <Text size="caption" tone="muted" className="tabular-nums">
                        {item.width} × {item.height}
                      </Text>
                    }
                  />
                ))}
              </MenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>

          <div className="flex shrink-0 items-center gap-1">
            <Input
              variant="compact"
              type="number"
              inputMode="numeric"
              min={VIEWPORT_MIN_EDGE}
              max={VIEWPORT_MAX_EDGE}
              step={1}
              aria-label="Viewport width"
              value={values.width}
              className="w-16 text-center tabular-nums"
              onFocus={() => setDraft((current) => current ?? values)}
              onChange={(event) => setDraft(changeAxis("width", event.target.value))}
              onKeyDown={(event) => handleKeyDown(event, "width")}
              onBlur={() => {
                if (draft?.dirty) commit(draft);
                else setDraft(null);
              }}
            />
            <Text size="caption" tone="muted" aria-hidden="true">
              ×
            </Text>
            <Input
              variant="compact"
              type="number"
              inputMode="numeric"
              min={VIEWPORT_MIN_EDGE}
              max={VIEWPORT_MAX_EDGE}
              step={1}
              aria-label="Viewport height"
              value={values.height}
              className="w-16 text-center tabular-nums"
              onFocus={() => setDraft((current) => current ?? values)}
              onChange={(event) => setDraft(changeAxis("height", event.target.value))}
              onKeyDown={(event) => handleKeyDown(event, "height")}
              onBlur={() => {
                if (draft?.dirty) commit(draft);
                else setDraft(null);
              }}
            />
          </div>

          <IconButton
            label={ratioLocked ? "Unlock aspect ratio" : "Lock aspect ratio"}
            aria-pressed={ratioLocked}
            onClick={() => toggleViewportRatioLock(tab.id)}
          >
            {ratioLocked ? <Link2 /> : <Unlink2 />}
          </IconButton>

          <IconButton
            label="Rotate viewport"
            onClick={() => {
              setDraft(null);
              rotateViewport(tab.id);
            }}
          >
            <RotateCw />
          </IconButton>

          <DropdownMenu>
            <MenuTrigger label="Preview scale" value={scaleLabel} fit disabled={mode === "fit"} />
            <DropdownMenuContent align="start">
              <MenuRadioGroup
                value={scale === null ? "auto" : String(scale)}
                onValueChange={(value) =>
                  setViewportScale(tab.id, value === "auto" ? null : Number(value))
                }
              >
                <MenuRadioItem value="auto" label="Auto fit" />
                <MenuSeparator />
                {viewportScaleOptions.map((step) => (
                  <MenuRadioItem key={step} value={String(step)} label={`${step}%`} />
                ))}
              </MenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      }
    >
      <IconButton
        label="Reset to fit pane"
        disabled={!hasOverride}
        onClick={() => {
          setDraft(null);
          resetViewport(tab.id);
        }}
      >
        <RotateCcw />
      </IconButton>
      <IconButton
        label="Close viewport controls"
        onClick={() => {
          setDraft(null);
          setViewportBarOpen(tab.id, false);
        }}
      >
        <X />
      </IconButton>
    </FramedBar>
  );
}
