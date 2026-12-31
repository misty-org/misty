import type { Terminal } from "@xterm/xterm";
import {
  ClipboardPaste,
  Columns2,
  Equal,
  Maximize2,
  MessageSquarePlus,
  Minimize2,
  Pencil,
  Rows2,
  Copy,
  Eraser,
  ExternalLink,
  FileText,
  FolderOpen,
  Globe,
  Search,
  TextSelect,
  X,
} from "lucide-react";
import { useContext, useEffect, useRef, useState, type ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuSeparator,
  ContextMenuTrigger,
  MenuItem,
  notify,
} from "@misty-ui/desktop";
import { browserAvailable } from "@/shared/platform/os";
import { isMacPlatform, isPathUnder, probePath } from "./links";
import {
  openTerminalPath,
  openTerminalUrl,
  openTerminalUrlInBrowser,
  resolveTerminalPath,
  resolveTerminalUrl,
} from "./openTarget";
import type { Direction } from "./tileLayout";
import { filesAPI } from "@/features/agents/context-panel/files/filesApi";
import { TerminalDraftAccess } from "./terminalSelection";

const revealLabel = () =>
  isMacPlatform()
    ? "Reveal in Finder"
    : navigator.platform.includes("Win")
      ? "Show in Explorer"
      : "Show in file manager";

// Commands are bound to this pane before the popup moves keyboard focus.
export interface TerminalPaneActions {
  clearTitle?(): void;
  split(direction: Direction): void;
  cycle?(backward: boolean): void;
  busy?: boolean;
  zoomed?: boolean;
  zoom?(): void;
  equalize?(): void;
  rename?(): void;
}

export function TerminalContextMenu({
  getTerminal,
  cwd,
  onCloseTab,
  onFind,
  paneActions,
  children,
}: {
  getTerminal: () => Terminal | null;
  cwd: string;
  onCloseTab: () => void;
  onFind?: () => void;
  paneActions?: TerminalPaneActions;
  children: ReactNode;
}) {
  const openedOn = useRef<Terminal | null>(null);
  const afterClose = useRef<(() => void) | null>(null);
  const draft = useContext(TerminalDraftAccess);
  const [draftScope, setDraftScope] = useState<string>();
  const [selection, setSelection] = useState("");
  const [target, setTarget] = useState<{ path: string; isDir: boolean } | null | undefined>(
    undefined,
  );
  const resolved = selection && cwd ? resolveTerminalPath(selection, cwd) : null;
  const selectedUrl = selection ? resolveTerminalUrl(selection) : null;
  const inside = resolved !== null && isPathUnder(resolved, cwd);

  useEffect(() => {
    let cancelled = false;
    setTarget(undefined);
    if (!resolved || !inside) return;
    void probePath(resolved, cwd).then((found) => {
      if (!cancelled) setTarget(found ? { path: resolved, isDir: found.isDir } : null);
    });
    return () => {
      cancelled = true;
    };
  }, [resolved, inside, cwd]);

  const term = () => getTerminal();
  const choose = (action: () => void) => () => {
    const owner = openedOn.current;
    afterClose.current = () => {
      if (!owner || owner !== term()) return;
      const el = owner.element;
      if (el && (!el.isConnected || el.closest('[inert], [hidden], [aria-hidden="true"]'))) return;
      action();
    };
  };

  return (
    <ContextMenu
      onOpenChange={(open) => {
        if (!open) return;
        openedOn.current = term();
        afterClose.current = null;
        setDraftScope(draft?.scope);
        setSelection(openedOn.current?.getSelection() ?? "");
      }}
    >
      <ContextMenuTrigger asChild>{children}</ContextMenuTrigger>
      <ContextMenuContent
        width="sm"
        onCloseAutoFocus={(event) => {
          openedOn.current = null;
          setSelection("");
          setDraftScope(undefined);
          const action = afterClose.current;
          if (!action) return;
          event.preventDefault();
          afterClose.current = null;
          // Radix hides the trigger's ancestors until the menu closes.
          // Recheck that the terminal is visible before taking focus.
          action();
        }}
      >
        {draft && draft.scope === draftScope && selection.trim() ? (
          <MenuItem
            icon={MessageSquarePlus}
            label="Add to chat"
            onSelect={choose(() => draft.preview(term, selection))}
          />
        ) : null}
        <MenuItem
          icon={Copy}
          label="Copy"
          disabled={!selection}
          onSelect={() =>
            void navigator.clipboard
              .writeText(selection)
              .catch(() => notify({ message: "Couldn't copy the selection.", tone: "error" }))
          }
        />
        <MenuItem
          icon={ClipboardPaste}
          label="Paste"
          onSelect={() => {
            const owner = openedOn.current;
            void navigator.clipboard
              .readText()
              .then((text) => {
                const live = term();
                if (
                  text &&
                  live &&
                  owner === live &&
                  !live.element?.closest('[inert], [hidden], [aria-hidden="true"]')
                ) {
                  live.paste(text);
                  live.focus();
                }
              })
              .catch(() =>
                notify({
                  message: "Couldn't paste. Misty may not have clipboard access.",
                  tone: "error",
                }),
              );
          }}
        />
        <MenuItem icon={TextSelect} label="Select all" onSelect={() => term()?.selectAll()} />
        {onFind ? (
          <MenuItem
            icon={Search}
            label="Find in terminal"
            shortcut={isMacPlatform() ? "Cmd+F" : "Ctrl+Shift+F"}
            onSelect={choose(onFind)}
          />
        ) : null}
        <MenuItem icon={Eraser} label="Clear" onSelect={() => term()?.clear()} />
        {paneActions ? (
          <>
            <ContextMenuSeparator />
            <MenuItem
              icon={Columns2}
              label="Split right"
              disabled={paneActions.busy}
              onSelect={choose(() => paneActions.split("horizontal"))}
            />
            <MenuItem
              icon={Rows2}
              label="Split down"
              disabled={paneActions.busy}
              onSelect={choose(() => paneActions.split("vertical"))}
            />
            {paneActions.equalize ? (
              <MenuItem
                icon={Equal}
                label="Equalize pane sizes"
                onSelect={choose(paneActions.equalize)}
              />
            ) : null}
            {paneActions.zoom ? (
              <MenuItem
                icon={paneActions.zoomed ? Minimize2 : Maximize2}
                label={paneActions.zoomed ? "Restore panes" : "Zoom pane"}
                onSelect={choose(paneActions.zoom)}
              />
            ) : null}
            {paneActions.rename ? (
              <MenuItem icon={Pencil} label="Rename pane" onSelect={choose(paneActions.rename)} />
            ) : null}
            {paneActions.clearTitle ? (
              <MenuItem
                icon={Eraser}
                label="Clear pane title"
                onSelect={choose(paneActions.clearTitle)}
              />
            ) : null}
          </>
        ) : null}
        {selectedUrl ? (
          <>
            <ContextMenuSeparator />
            {browserAvailable() ? (
              <MenuItem
                icon={Globe}
                label="Open in Browser"
                onSelect={() => openTerminalUrlInBrowser(selectedUrl)}
              />
            ) : null}
            <MenuItem
              icon={ExternalLink}
              label="Open in default browser"
              onSelect={() => openTerminalUrl(selectedUrl, { external: true })}
            />
          </>
        ) : null}
        {resolved && inside ? (
          <>
            <ContextMenuSeparator />
            {target?.isDir ? null : (
              <MenuItem
                icon={FileText}
                label="Open in editor"
                disabled={!target}
                onSelect={() => target && openTerminalPath(target)}
              />
            )}
            <MenuItem
              icon={FolderOpen}
              label={revealLabel()}
              disabled={!target}
              onSelect={() =>
                target &&
                void filesAPI
                  .reveal(target.path)
                  .catch(() => notify({ message: "Couldn't show it.", tone: "error" }))
              }
            />
          </>
        ) : null}
        <ContextMenuSeparator />
        <MenuItem icon={X} label="Close terminal" danger onSelect={onCloseTab} />
      </ContextMenuContent>
    </ContextMenu>
  );
}
