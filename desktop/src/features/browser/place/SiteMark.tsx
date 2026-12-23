import { Globe } from "lucide-react";
import { SiteIcon } from "@/features/browser/webviews/SiteIcon";

export function SiteMark({ url, icon }: { url: string; icon?: string }) {
  return url ? (
    <SiteIcon url={url} icon={icon} className="size-4 shrink-0 rounded-xs" />
  ) : (
    <Globe aria-hidden />
  );
}
