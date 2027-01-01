import { useRef, useState } from "react";
import { Dices, ImagePlus, SlidersHorizontal } from "lucide-react";
import {
  ActionBar,
  BOT_MASCOT_ACCESSORIES,
  BOT_MASCOT_COLORS,
  BOT_MASCOT_EYEWEAR,
  BOT_MASCOT_SHAPES,
  BOT_SPRITES,
  BotIcon,
  ChoiceGroup,
  FileInput,
  Pressable,
  Text,
  encodeBotMascot,
  parseBotMascot,
  rollRandomMascot,
  type BotMascotAccessory,
  type BotMascotEyewear,
  type BotMascotShape,
  type BotMascotSpec,
} from "@misty-ui/desktop";

const faceName = (id: string) =>
  id.replace(/-/g, " ").replace(/^./, (letter) => letter.toUpperCase());

const PICTURE_SHEETS: readonly { id: string; label: string; color: string; accent: string }[] = [
  { id: "sheet-studio", label: "Studio", color: "#1e293b", accent: "#38bdf8" },
  { id: "sheet-forest", label: "Forest", color: "#14532d", accent: "#4ade80" },
  { id: "sheet-sunset", label: "Sunset", color: "#7c2d12", accent: "#fb923c" },
  { id: "sheet-nebula", label: "Nebula", color: "#3b0764", accent: "#c084fc" },
];

function escapeXml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function utf8ToBase64(value: string): string {
  const bytes = new TextEncoder().encode(value);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

function sheetSvgDataUrl(bg: string, accent: string, label: string): string {
  const initial = escapeXml((Array.from(label.trim())[0] || "M").toUpperCase());
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="${bg}"/><stop offset="100%" stop-color="${accent}"/></linearGradient></defs><rect width="128" height="128" rx="28" fill="url(#g)"/><circle cx="96" cy="30" r="24" fill="rgba(255,255,255,0.14)"/><text x="64" y="78" text-anchor="middle" fill="#ffffff" font-family="system-ui,sans-serif" font-size="48" font-weight="700">${initial}</text></svg>`;
  return `data:image/svg+xml;base64,${utf8ToBase64(svg)}`;
}

async function resizeUploadedImage(file: File): Promise<string> {
  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement("canvas");
  canvas.width = 128;
  canvas.height = 128;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas unavailable");
  const scale = Math.max(128 / bitmap.width, 128 / bitmap.height);
  const w = bitmap.width * scale;
  const h = bitmap.height * scale;
  ctx.drawImage(bitmap, (128 - w) / 2, (128 - h) / 2, w, h);
  bitmap.close();
  return canvas.toDataURL("image/webp", 0.85);
}

export function BotMascotEditor({
  botId,
  botName,
  avatar,
  onSelect,
}: {
  botId: string;
  botName: string;
  avatar?: string | null;
  onSelect(nextAvatar: string, note: string): void;
}) {
  const parsed = parseBotMascot(avatar);
  const [studioOpen, setStudioOpen] = useState(Boolean(parsed));
  const [spec, setSpec] = useState<BotMascotSpec>(
    parsed ?? {
      shape: "squircle",
      color: "#43b3a0",
      eyewear: "none",
      accessory: "none",
    },
  );
  const fileRef = useRef<HTMLInputElement>(null);

  const applySpec = (next: BotMascotSpec, note: string) => {
    setSpec(next);
    onSelect(encodeBotMascot(next), note);
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-1">
        {BOT_SPRITES.map((sprite) => (
          <Pressable
            key={sprite.id}
            role="radio"
            aria-checked={avatar === sprite.id}
            aria-label={faceName(sprite.id)}
            selected={avatar === sprite.id}
            className="rounded-lg p-1"
            onClick={() => onSelect(sprite.id, "Changed the face")}
          >
            <BotIcon state="idle" seed={botId} variant={sprite.id} className="size-7" />
          </Pressable>
        ))}
      </div>

      <ActionBar
        label="Face options"
        size="sm"
        items={[
          {
            id: "studio",
            icon: SlidersHorizontal,
            label: studioOpen ? "Hide mascot studio" : "Customize mascot",
            variant: studioOpen ? "secondary" : "quiet",
            priority: 3,
            onSelect: () => setStudioOpen((v) => !v),
          },
          {
            id: "dice",
            icon: Dices,
            label: "Roll dice",
            priority: 1,
            onSelect: () => {
              setStudioOpen(true);
              applySpec(rollRandomMascot(), "Rolled a random mascot");
            },
          },
          {
            id: "upload",
            icon: ImagePlus,
            label: "Upload picture…",
            priority: 2,
            onSelect: () => fileRef.current?.click(),
          },
        ]}
      />
      <FileInput
        ref={fileRef}
        accept="image/*"
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (!file) return;
          void resizeUploadedImage(file)
            .then((dataUrl) => onSelect(dataUrl, "Uploaded a custom picture"))
            .catch(() => undefined);
        }}
      />

      {studioOpen ? (
        <div className="flex flex-col gap-2.5 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover/40 p-3">
          <div className="flex items-center gap-3">
            <BotIcon
              state="idle"
              seed={botId}
              variant={encodeBotMascot(spec)}
              size={44}
              className="size-11 shrink-0"
            />
            <div className="flex flex-col gap-1">
              <Text size="caption" weight="medium">
                Mascot preview
              </Text>
              <Text size="caption" tone="muted">
                {faceName(spec.shape)}, {faceName(spec.eyewear)}, {faceName(spec.accessory)}
              </Text>
            </div>
          </div>

          <div className="flex flex-col gap-1">
            <Text size="caption" tone="muted">
              Shape
            </Text>
            <ChoiceGroup<BotMascotShape>
              label="Mascot shape"
              size="sm"
              value={spec.shape}
              onChange={(shape) => applySpec({ ...spec, shape }, "Updated mascot shape")}
              options={BOT_MASCOT_SHAPES.map((s) => ({ value: s, label: faceName(s) }))}
            />
          </div>

          <div className="flex flex-col gap-1">
            <Text size="caption" tone="muted">
              Colour
            </Text>
            <div className="flex flex-wrap gap-1.5">
              {BOT_MASCOT_COLORS.map((color) => (
                <Pressable
                  key={color}
                  aria-label={`Mascot color ${color}`}
                  selected={spec.color.toLowerCase() === color.toLowerCase()}
                  className="flex size-6 items-center justify-center rounded-full border border-white/20 p-0.5"
                  onClick={() => applySpec({ ...spec, color }, "Updated mascot color")}
                >
                  <span className="size-4 rounded-full" style={{ backgroundColor: color }} />
                </Pressable>
              ))}
            </div>
          </div>

          <div className="flex flex-col gap-1">
            <Text size="caption" tone="muted">
              Eyewear
            </Text>
            <ChoiceGroup<BotMascotEyewear>
              label="Mascot eyewear"
              size="sm"
              value={spec.eyewear}
              onChange={(eyewear) => applySpec({ ...spec, eyewear }, "Updated mascot eyewear")}
              options={BOT_MASCOT_EYEWEAR.map((e) => ({ value: e, label: faceName(e) }))}
            />
          </div>

          <div className="flex flex-col gap-1">
            <Text size="caption" tone="muted">
              Accessory
            </Text>
            <ChoiceGroup<BotMascotAccessory>
              label="Mascot accessory"
              size="sm"
              value={spec.accessory}
              onChange={(accessory) =>
                applySpec({ ...spec, accessory }, "Updated mascot accessory")
              }
              options={BOT_MASCOT_ACCESSORIES.map((a) => ({ value: a, label: faceName(a) }))}
            />
          </div>

          <div className="flex flex-col gap-1">
            <Text size="caption" tone="muted">
              Environment picture sheets
            </Text>
            <div className="flex flex-wrap gap-1.5">
              {PICTURE_SHEETS.map((sheet) => {
                const url = sheetSvgDataUrl(sheet.color, sheet.accent, botName || sheet.label);
                return (
                  <Pressable
                    key={sheet.id}
                    aria-label={`${sheet.label} picture sheet`}
                    selected={avatar === url}
                    className="flex items-center gap-1.5 rounded-md border border-[var(--workbench-divider)] px-2 py-1"
                    onClick={() => onSelect(url, `Applied ${sheet.label} picture sheet`)}
                  >
                    <img src={url} alt="" className="size-4 rounded" />
                    <Text size="caption">{sheet.label}</Text>
                  </Pressable>
                );
              })}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
