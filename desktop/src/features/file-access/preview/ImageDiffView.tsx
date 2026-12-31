import { useState } from "react";
import { ChoiceGroup, MenuItem, Slider, Text, ZoomControl } from "@misty-ui/desktop";

const IMAGE_EXTENSIONS = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "svg",
  "bmp",
  "ico",
  "avif",
]);

export function isImageFilePath(path: string): boolean {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return IMAGE_EXTENSIONS.has(ext);
}

const ZOOM_LEVELS = [0.5, 1, 1.5, 2, 3];

export function ImageDiffView({
  beforeUrl,
  afterUrl,
  name,
}: {
  beforeUrl?: string | null;
  afterUrl?: string | null;
  name: string;
}) {
  const [mode, setMode] = useState<"side-by-side" | "slider">(
    beforeUrl && afterUrl ? "side-by-side" : "side-by-side",
  );
  const [splitPct, setSplitPct] = useState(50);
  const [zoom, setZoom] = useState(1);

  const changeZoom = (delta: number) =>
    setZoom((z) => Math.min(3, Math.max(0.25, Math.round((z + delta) * 100) / 100)));

  return (
    <div className="flex flex-col gap-2 bg-pane p-3">
      <div className="flex items-center justify-between gap-2">
        {beforeUrl && afterUrl ? (
          <ChoiceGroup<"side-by-side" | "slider">
            label="Image diff view"
            size="sm"
            value={mode}
            onChange={(next) => setMode(next)}
            options={[
              { value: "side-by-side", label: "Side by side" },
              { value: "slider", label: "Slider" },
            ]}
          />
        ) : (
          <Text size="caption" tone="muted">
            {beforeUrl ? "Deleted image" : "Added image"}
          </Text>
        )}
        <ZoomControl
          value={`${Math.round(zoom * 100)}%`}
          canZoomOut={zoom > 0.25}
          canZoomIn={zoom < 3}
          onZoomOut={() => changeZoom(-0.25)}
          onZoomIn={() => changeZoom(0.25)}
        >
          {ZOOM_LEVELS.map((level) => (
            <MenuItem
              key={level}
              label={`${Math.round(level * 100)}%`}
              onSelect={() => setZoom(level)}
            />
          ))}
        </ZoomControl>
      </div>

      {mode === "slider" && beforeUrl && afterUrl ? (
        <div className="flex flex-col items-center gap-2 overflow-auto rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] p-3">
          <div
            className="relative overflow-hidden"
            style={{ transform: `scale(${zoom})`, transformOrigin: "top center" }}
          >
            <img
              src={afterUrl}
              alt={`After ${name}`}
              className="block max-h-96 max-w-full object-contain"
            />
            <div
              className="pointer-events-none absolute inset-0 overflow-hidden"
              style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
            >
              <img
                src={beforeUrl}
                alt={`Before ${name}`}
                className="block max-h-96 max-w-full object-contain"
              />
            </div>
            <div
              className="pointer-events-none absolute inset-y-0 w-0.5 bg-tone-blue"
              style={{ left: `${splitPct}%` }}
            />
          </div>
          <div className="flex w-full max-w-sm items-center gap-2">
            <Text size="caption" tone="muted">
              Before
            </Text>
            <Slider
              min={0}
              max={100}
              value={[splitPct]}
              aria-label="Image diff comparison slider"
              className="flex-1"
              onValueChange={([next = 50]) => setSplitPct(next)}
            />
            <Text size="caption" tone="muted">
              After
            </Text>
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1 overflow-auto rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] p-2">
            <Text size="caption" className="text-tone-red">
              Before
            </Text>
            {beforeUrl ? (
              <img
                src={beforeUrl}
                alt={`Before ${name}`}
                style={{ transform: `scale(${zoom})`, transformOrigin: "top left" }}
                className="max-h-80 max-w-full object-contain"
              />
            ) : (
              <Text size="caption" tone="muted">
                No previous image
              </Text>
            )}
          </div>
          <div className="flex flex-col gap-1 overflow-auto rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] p-2">
            <Text size="caption" className="text-tone-green">
              After
            </Text>
            {afterUrl ? (
              <img
                src={afterUrl}
                alt={`After ${name}`}
                style={{ transform: `scale(${zoom})`, transformOrigin: "top left" }}
                className="max-h-80 max-w-full object-contain"
              />
            ) : (
              <Text size="caption" tone="muted">
                Image deleted
              </Text>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
