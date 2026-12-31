import type { MouseEvent as ReactMouseEvent } from "react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Badge,
  type AvatarSize,
  type ForgeKind,
} from "@misty-ui/desktop";
import { forgeLabelTone, toneForHandle } from "@misty/work/git/forgeWords";
import { MistyMarkdown } from "@/features/agents";
import { personInitials } from "@/shared/lib/personInitials";
import { openExternalLink } from "@/shared/platform/openExternalLink";

export function ForgeUserAvatar({
  login,
  forge = "github",
  size = "xs",
}: {
  login?: string | null;
  forge?: ForgeKind;
  size?: AvatarSize;
}) {
  const clean = (login ?? "").trim();
  const githubSrc =
    forge === "github" && /^[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,38})$/.test(clean)
      ? `https://github.com/${clean}.png?size=64`
      : undefined;
  return (
    <Avatar size={size} tone={toneForHandle(clean || "?")}>
      {githubSrc ? <AvatarImage src={githubSrc} alt={clean} /> : null}
      <AvatarFallback>{personInitials(clean || "?")}</AvatarFallback>
    </Avatar>
  );
}

export function ForgeLabelBadge({
  name,
  color,
  className,
}: {
  name: string;
  color?: string | null;
  className?: string;
}) {
  if (color && color.trim()) {
    return (
      <Badge color={color} className={className}>
        {name}
      </Badge>
    );
  }
  return (
    <Badge tone={forgeLabelTone(name)} className={className}>
      {name}
    </Badge>
  );
}

export { IssueStateIcon, PrStateIcon } from "@misty-ui/desktop";

export function ForgeMarkdown({ text }: { text: string }) {
  const handleClick = (event: ReactMouseEvent<HTMLDivElement>) => {
    const anchor = (event.target as HTMLElement).closest("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href") ?? "";
    if (/^https?:/i.test(href) || /^mailto:/i.test(href)) {
      event.preventDefault();
      void openExternalLink(href);
    }
  };
  return (
    <div onClick={handleClick} className="min-w-0">
      <MistyMarkdown size="control">{text}</MistyMarkdown>
    </div>
  );
}
