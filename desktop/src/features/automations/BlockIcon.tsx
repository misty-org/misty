import { Blocks } from "lucide-react";
import { cn, LogoTile } from "@misty-ui/desktop";
import { coreBlock, type ServiceInfo } from "@misty/agent-kit/workflows";
import { coreLook } from "./blockLook";
import { useList } from "./workflowLists";

const toneText = {
  blue: "text-tone-blue",
  red: "text-tone-red",
  green: "text-tone-green",
  orange: "text-tone-orange",
  violet: "text-tone-violet",
  pink: "text-tone-pink",
  amber: "text-tone-amber",
  teal: "text-tone-teal",
  sand: "text-tone-sand",
} as const;

/** Whether a mark on this color has to be light. A fade counts as its first color. */
function isDark(tint: string | undefined): boolean {
  if (!tint) return false;
  const digits = /#([0-9a-f]{6})/i.exec(tint)?.[1];
  if (!digits) return false;
  const [red, green, blue] = [0, 2, 4].map((at) => parseInt(digits.slice(at, at + 2), 16));
  return red! * 0.299 + green! * 0.587 + blue! * 0.114 < 160;
}

const pictures = new Map<string, string>();

/** A picture stands outside the page, so a mark drawn in the text's color gets its color here. */
function pictureOf({ type, icon, tint }: ServiceInfo): string {
  let picture = pictures.get(type);
  if (!picture) {
    // A bitmap inside a drawing isn't always painted, so it is shown by itself.
    picture = /data:image\/(?:png|jpeg|webp);base64,[A-Za-z0-9+/=]+/.exec(icon)?.[0];
    if (!picture) {
      // Without a size of its own it takes the shape of what is drawn.
      let drawing = icon
        .replace(/^\s*<svg[^>]*>/, (tag) => tag.replace(/\s(?:width|height)="[^"]*"/g, ""))
        .replaceAll("currentColor", isDark(tint) ? "white" : "black");
      if (!drawing.includes("xmlns="))
        drawing = drawing.replace("<svg", '<svg xmlns="http://www.w3.org/2000/svg"');
      picture = `data:image/svg+xml,${encodeURIComponent(drawing)}`;
    }
    pictures.set(type, picture);
  }
  return picture;
}

/** A service's own mark, on its own color. The picture comes from Misty's catalogue. */
export function ServiceIcon({ service, large }: { service: ServiceInfo; large?: boolean }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex shrink-0 items-center justify-center overflow-hidden",
        large ? "size-8 rounded-md p-1.5" : "size-6 rounded p-1",
      )}
      style={{ background: service.tint }}
    >
      <img src={pictureOf(service)} alt="" draggable={false} className="size-full object-contain" />
    </span>
  );
}

/** What kind of block it is. */
export function BlockIcon({ type }: { type: string }) {
  // A block that waits for a service has that service's mark.
  const from = coreBlock(type)?.fields.find((field) => field.type === "account")?.service ?? type;
  const service = useList("services").items?.find((each) => each.type === from);
  const look = coreLook(type);
  if (!look && service) return <ServiceIcon service={service} />;
  const Icon = look?.icon ?? Blocks;
  return (
    <LogoTile size="sm">
      <Icon className={look && toneText[look.tone]} />
    </LogoTile>
  );
}
