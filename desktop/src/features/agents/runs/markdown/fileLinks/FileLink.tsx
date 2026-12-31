import type { ReactNode } from "react";
import { FileText, FolderOpen, Link2 } from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  InlineLink,
  MenuItem,
  Tooltip,
} from "@misty-ui/desktop";
import { resolveFilePath } from "./fileLinks";
import {
  copyChatFilePath,
  openChatFilePath,
  revealChatFilePath,
  useReplyFolder,
} from "./openChatFile";

export function FileLink({
  href,
  path,
  children,
}: {
  href: string;
  path: string;
  children: ReactNode;
}) {
  const folder = useReplyFolder();
  const resolved = resolveFilePath(path, folder);
  return (
    <ContextMenu>
      <Tooltip content={resolved ?? path}>
        <ContextMenuTrigger asChild>
          <InlineLink asChild>
            <a
              href={href}
              onClick={(event) => {
                event.preventDefault();
                event.stopPropagation();
                openChatFilePath(path, folder);
              }}
            >
              {children}
            </a>
          </InlineLink>
        </ContextMenuTrigger>
      </Tooltip>
      <ContextMenuContent data-misty-layer-portal>
        <MenuItem
          icon={FileText}
          label="Open file"
          disabled={!resolved}
          onSelect={() => openChatFilePath(path, folder)}
        />
        <MenuItem
          icon={FolderOpen}
          label="Show in Files"
          disabled={!resolved}
          onSelect={() => revealChatFilePath(path, folder)}
        />
        <MenuItem icon={Link2} label="Copy path" onSelect={() => copyChatFilePath(path, folder)} />
      </ContextMenuContent>
    </ContextMenu>
  );
}
