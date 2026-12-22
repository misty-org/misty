import { Puzzle } from "lucide-react";
import type { Extension } from "./extensions";

export function ExtensionIcon({ extension }: { extension: Extension }) {
  return extension.icon ? (
    <img src={extension.icon} alt="" draggable={false} className="size-4 shrink-0 object-contain" />
  ) : (
    <Puzzle aria-hidden className="size-4 shrink-0" />
  );
}
