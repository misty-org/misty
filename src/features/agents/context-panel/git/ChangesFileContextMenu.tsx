// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import {
  FileText,
  FolderOpen,
  Globe,
  Link2,
  MessageSquarePlus,
  Minus,
  Plus,
  Undo2,
} from "lucide-react";
import type { ReactNode } from "react";
import {
  ContextMenu,
  MenuItem,
  ContextMenuContent,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@misty/ui";
import { useContextPanel } from "@/features/agents/context-panel/context_panel_store";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import { useFilesStore } from "@/features/agents/context-panel/files/files_store";
import { sendPathToComposer } from "@/features/agents/context-panel/files/send_to_composer";
import type { GitFileEntry } from "./git_api";

const HTML_RE = /\.(?:html?|xhtml)$/i;

export function absoluteOf(repository: string, relative: string) {
  return /[\\/]$/.test(repository) ? `${repository}${relative}` : `${repository}/${relative}`;
}

const isMac = () => typeof navigator !== "undefined" && navigator.platform.includes("Mac");
const isWindows = () => typeof navigator !== "undefined" && navigator.platform.includes("Win");

const revealLabel = () =>
  isMac() ? "Reveal in Finder" : isWindows() ? "Show in Explorer" : "Show in file manager";

export function openChangedFile(path: string) {
  void useFilesStore.getState().openFile(path);
  useContextPanel.getState().show("files");
}

export function ChangesFileMenu(props: {
  folder: string;
  repository: string;
  entry: GitFileEntry;
  actionKind: "stage" | "unstage";
  onAction: (path: string) => void;
  onDiscard?: (path: string) => void;
  run: (key: string, action: () => Promise<unknown>) => void;
  children: ReactNode;
}) {
  const path = absoluteOf(props.repository, props.entry.path);
  const deleted = props.entry.status === "deleted";
  return (
    <ContextMenu modal={false}>
      <ContextMenuTrigger asChild>{props.children}</ContextMenuTrigger>
      <ContextMenuContent aria-label={props.entry.path} width="md">
        <MenuItem
          icon={FileText}
          label="Open file"
          disabled={deleted}
          onSelect={() => openChangedFile(path)}
        />
        {HTML_RE.test(path) ? (
          <MenuItem
            icon={Globe}
            label="Open in browser"
            disabled={deleted}
            onSelect={() => props.run("open-in-browser", () => filesAPI.openInBrowser(path))}
          />
        ) : null}
        <ContextMenuSeparator />
        <MenuItem
          icon={props.actionKind === "stage" ? Plus : Minus}
          label={props.actionKind === "stage" ? "Stage" : "Unstage"}
          onSelect={() => props.onAction(props.entry.path)}
        />
        {props.onDiscard ? (
          <MenuItem
            icon={Undo2}
            label="Discard changes"
            danger
            onSelect={() => props.onDiscard?.(props.entry.path)}
          />
        ) : null}
        <ContextMenuSeparator />
        <MenuItem
          icon={Link2}
          label="Copy path"
          onSelect={() => props.run("copy-path", () => navigator.clipboard.writeText(path))}
        />
        <MenuItem
          icon={MessageSquarePlus}
          label="Send to chat"
          onSelect={() => sendPathToComposer(props.folder, path, false)}
        />
        <MenuItem
          icon={FolderOpen}
          label={revealLabel()}
          disabled={deleted}
          onSelect={() => props.run("reveal", () => filesAPI.reveal(path))}
        />
      </ContextMenuContent>
    </ContextMenu>
  );
}
