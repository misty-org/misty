import { openExternalLink } from "@shared/platform/openExternalLink";
import { browserAvailable } from "@shared/platform/os";
import { useCallback, useLayoutEffect, useRef, useState, type RefObject } from "react";
import {
  type BrowserAddressHandle,
  EmptyState,
  PaneLoading,
  WorkspaceBrowserFrame,
  BrowserDisplayActions,
  WorkspaceBrowserRecovery,
  WorkspaceBrowserPaused,
  WorkspaceBrowserTabs,
  notify,
} from "@misty-ui/desktop";
import { validTerminalOrigin } from "./inspectorPorts";
import { confirmAction } from "@shared/lib/confirmAction";
import {
  useBrowserRuntimeStore,
  useWhileWorkspaceViewFocused,
  useWorkspaceViewFocused,
  useWorkspaceViewShown,
} from "@app/windows";
import { useBrowserFind } from "@features/browser/useBrowserFind";
import { useBrowserDisplay } from "@features/browser/useBrowserDisplay";
import { useLocalPageGeometry, localPageKey } from "@features/agents";
import { BrowserNavigationButtons, usePresentedPageHost } from "@features/browser";
import { useBrowserWait } from "@features/browser/useBrowserWait";
import { usePreviewPage } from "./usePreviewPage";
import { usePreviewTarget } from "@features/agents/work/previewTarget";
import { usePreviewCommands } from "./usePreviewCommands";

import {
  type RecoveryContext,
  type PausedPreview,
  type Preview,
  type PreviewTabs,
  usePreviewHistory,
  verifyPreview,
} from "./previewHistory";
import { sessionKey } from "./workspaceSessions";

function localPreviewPath(origin: string, raw: string) {
  const path = raw.trim();
  if (
    !validTerminalOrigin(origin) ||
    !path ||
    path.length > 4096 ||
    path.startsWith("//") ||
    path.includes("\\") ||
    /^([a-z][a-z0-9+.-]*):/i.test(path) ||
    /\p{Cc}/u.test(path)
  )
    return;
  try {
    const next = new URL(path, origin);
    if (next.origin === origin && !next.username && !next.password) return next.href;
  } catch {
    return;
  }
}

export function useWorkspacePreview(
  scope: string,
  workspace: string,
  view: string | undefined,
  folder: string | undefined,
  onOpenInspector?: () => void,
  recovery?: RecoveryContext,
) {
  const section = useRef<HTMLDivElement>(null);
  const [request, setRequest] = useState<PreviewTabs>();
  // Leaving the chat closes its previews, and it offers them again when it is back.
  const shown = useWorkspaceViewShown(Boolean(request));
  const root = shown ? folder : undefined;
  const owner = JSON.stringify([scope, workspace, view, root, recovery?.account]);
  const { saved, publish } = usePreviewHistory(
    owner,
    recovery?.account,
    scope,
    workspace,
    view,
    root,
    request,
  );
  const focused = useWorkspaceViewFocused(Boolean(request || saved));
  useLayoutEffect(() => {
    if (request && request.owner !== owner) setRequest(undefined);
  }, [owner, request]);
  const takePreviews = useCallback(() => {
    if (!scope || !workspace || !view || !root) return () => {};
    const target = {
      scope,
      workspace,
      view,
      root,
      open(terminalId: string, origin: string) {
        if (
          usePreviewTarget.getState().target !== target ||
          !validTerminalOrigin(origin) ||
          !terminalId.startsWith("mode-terminal-") ||
          terminalId.startsWith("mode-terminal-scratch-")
        )
          return;
        if (!browserAvailable()) {
          void openExternalLink(origin);
          return;
        }
        const next = {
          owner,
          modeScope: scope,
          terminalId,
          folder: root,
          origin,
          id: "preview-" + crypto.randomUUID(),
        };
        setRequest((previous) => {
          const pages = previous?.owner === owner ? previous.pages : [];
          const open = pages.find(
            (page) => !page.paused && page.terminalId === terminalId && page.origin === origin,
          );
          if (open) return { owner, active: open.id, pages };
          const paused = pages.find((page) => page.paused && page.origin === origin);
          return {
            owner,
            active: next.id,
            pages: paused ? pages.map((page) => (page === paused ? next : page)) : [...pages, next],
          };
        });
      },
    };
    usePreviewTarget.setState({ target });
    return () => {
      if (usePreviewTarget.getState().target === target)
        usePreviewTarget.setState({ target: undefined });
    };
  }, [scope, workspace, view, root, owner]);
  useWhileWorkspaceViewFocused(takePreviews);
  if (!request || request.owner !== owner)
    return {
      active: undefined,
      surface: null,
      recovery:
        focused && saved && browserAvailable() ? (
          <WorkspaceBrowserRecovery
            count={saved.count}
            origin={saved.origin}
            onRestore={() => setRequest((current) => current ?? saved.restore())}
            onForget={saved.forget}
          />
        ) : null,
    };
  const close = (id: string) => {
    setRequest((current) => {
      if (!current || current.owner !== owner) return current;
      const index = current.pages.findIndex((page) => page.id === id);
      if (index < 0) return current;
      const pages = current.pages.filter((page) => page.id !== id);
      if (!pages.length) return undefined;
      return {
        ...current,
        pages,
        active:
          current.active === id ? (pages[index] ?? pages[pages.length - 1]).id : current.active,
      };
    });
  };
  const back = async () => {
    if (
      request.pages.length > 1 &&
      !(await confirmAction(
        "Returning to the workspace closes all local previews, including forms in progress. The terminal sessions keep running.",
        "Close all local previews?",
      ))
    )
      return;
    // A newly opened page was not part of this confirmation.
    setRequest((current) => (current === request ? undefined : current));
  };
  const restart = (id: string) => {
    const next = "preview-" + crypto.randomUUID();
    setRequest((current) => {
      if (current?.owner !== owner || current.active !== id) return current;
      return {
        ...current,
        active: next,
        pages: current.pages.map((page) => (page.id === id ? { ...page, id: next } : page)),
      };
    });
  };
  const cycle = (direction: -1 | 1) => {
    if (request.pages.length < 2) return false;
    setRequest((current) => {
      if (current?.owner !== owner || current.active !== request.active) return current;
      const index = current.pages.findIndex((page) => page.id === current.active);
      const count = current.pages.length;
      if (index < 0 || count < 2) return current;
      return { ...current, active: current.pages[(index + direction + count) % count].id };
    });
    return true;
  };
  return {
    recovery: null,
    active: request.active,
    surface: (
      <div
        ref={section}
        tabIndex={-1}
        data-browser-shortcuts=""
        className="flex min-h-0 min-w-0 flex-1 flex-col"
      >
        <WorkspaceBrowserTabs
          tabs={request.pages}
          selected={request.active}
          onOpenInspector={onOpenInspector}
          onClose={close}
          onSelect={(id) =>
            setRequest((current) =>
              current?.owner === owner && current.pages.some((page) => page.id === id)
                ? { ...current, active: id }
                : current,
            )
          }
          onReorder={(id, index) =>
            setRequest((current) => {
              if (current?.owner !== owner) return current;
              const page = current.pages.find((item) => item.id === id);
              if (!page) return current;
              const pages = current.pages.filter((item) => item !== page);
              pages.splice(index, 0, page);
              return { ...current, pages };
            })
          }
        />
        {request.pages.map((page) => (
          <div
            key={page.id}
            hidden={request.active !== page.id}
            className={
              request.active === page.id ? "flex min-h-0 min-w-0 flex-1 flex-col" : "hidden"
            }
          >
            {page.paused ? (
              recovery &&
              view &&
              page.id === request.active && (
                <ReconnectPreview
                  page={page}
                  focused={focused}
                  workspace={workspace}
                  view={view}
                  recovery={recovery}
                  back={() => void back()}
                  onOpenInspector={onOpenInspector}
                  connected={(terminalId) => {
                    const live: Preview = {
                      id: page.id,
                      owner: page.owner,
                      folder: page.folder,
                      modeScope: page.modeScope,
                      origin: page.origin,
                      terminalId,
                      restoreSession: sessionKey(scope, workspace),
                    };
                    setRequest((current) =>
                      current?.owner === owner && current.active === page.id
                        ? {
                            ...current,
                            pages: current.pages.map((item) => (item === page ? live : item)),
                          }
                        : current,
                    );
                  }}
                />
              )
            ) : (
              <WorkspacePreview
                section={section}
                focused={focused}
                cycle={cycle}
                request={page}
                publish={publish}
                active={request.active === page.id}
                back={() => void back()}
                onOpenInspector={onOpenInspector}
                retry={() => restart(page.id)}
              />
            )}
          </div>
        ))}
      </div>
    ),
  };
}

function ReconnectPreview({
  page,
  focused,
  workspace,
  view,
  recovery,
  connected,
  back,
  onOpenInspector,
}: {
  page: PausedPreview;
  focused: boolean;
  workspace: string;
  view: string;
  recovery: RecoveryContext;
  connected(terminalId: string): void;
  back(): void;
  onOpenInspector?(): void;
}) {
  const live = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  useLayoutEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  async function reconnect() {
    const target = usePreviewTarget.getState().target;
    if (
      !focused ||
      busy ||
      !target ||
      target.view !== view ||
      target.scope !== page.modeScope ||
      target.root !== page.folder ||
      target.workspace !== workspace
    )
      return;
    const current = () => live.current && target === usePreviewTarget.getState().target;
    setBusy(true);
    setError(undefined);
    try {
      const terminal = await verifyPreview(page, workspace, view, recovery, current);
      if (!current()) return;
      if (!terminal) {
        setError(
          "The original terminal no longer serves this port. Inspect ports to choose a running server.",
        );
        return;
      }
      connected(terminal);
    } catch (error) {
      if (current()) setError(error instanceof Error ? error.message : String(error));
    } finally {
      if (live.current) setBusy(false);
    }
  }
  return (
    <WorkspaceBrowserPaused
      origin={page.origin}
      busy={busy || !focused}
      error={error}
      onBack={back}
      onReconnect={() => void reconnect()}
      onOpenInspector={onOpenInspector}
    />
  );
}

function WorkspacePreview({
  section,
  focused,
  cycle,
  publish,
  request,
  active,
  back,
  retry,
  onOpenInspector,
}: {
  section: RefObject<HTMLDivElement | null>;
  focused: boolean;
  cycle(direction: -1 | 1): boolean;
  request: Preview;
  publish(page: Preview): void;
  active: boolean;
  back(): void;
  retry(): void;
  onOpenInspector?(): void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const address = useRef<BrowserAddressHandle>(null);
  const { page, error, loading, load, travel, hardReload } = usePreviewPage(
    request,
    publish,
    active,
  );
  const waiting = useBrowserWait(request.owner, page, request.origin, active && !error && load);
  const key = localPageKey(page);
  const presented = useBrowserRuntimeStore((state) =>
    Boolean(active && !error && page && state.presented[key]),
  );
  usePresentedPageHost(key, presented);
  const display = useBrowserDisplay(request.id, request.id, request.origin);
  useLocalPageGeometry(host, active && !error ? page : "", { presentation: display.presentation });
  const find = useBrowserFind(request.id, page, active && focused && !error);
  usePreviewCommands({
    find: find.open,
    hardReload,
    section,
    address,
    selected: active && focused,
    page: error ? "" : page,
    presented,
    travel,
    cycle,
  });
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(request.origin);
      notify({ message: "Copied server address." });
    } catch {
      notify({ message: "Couldn’t copy the address.", tone: "error" });
    }
  };
  return (
    <WorkspaceBrowserFrame
      find={find}
      displayActions={<BrowserDisplayActions {...display.controls} />}
      waiting={
        waiting ? { host: waiting, onReload: () => travel("browser_webview_reload") } : undefined
      }
      active={active}
      address={address}
      host={host}
      origin={request.origin}
      presented={presented}
      disabled={!page || error}
      onBack={back}
      onOpenInspector={onOpenInspector}
      onCopy={() => void copy()}
      onPath={(path) => {
        const url = localPreviewPath(request.origin, path);
        if (!url) {
          notify({ message: "Enter a path on the current port, such as /docs.", tone: "error" });
          return false;
        }
        travel("browser_webview_navigate", url);
        section.current?.focus({ preventScroll: true });
        return true;
      }}
      navigation={
        <BrowserNavigationButtons
          pageId={page}
          onHardReload={hardReload}
          canGoBack={Boolean(page && !error)}
          canGoForward={Boolean(page && !error)}
          showStop={Boolean(page && !error && loading)}
          onStop={() => travel("browser_webview_stop")}
          reloadDisabled={!page || error}
          onTravel={(direction) =>
            travel(direction < 0 ? "browser_webview_back" : "browser_webview_forward")
          }
          onReload={() => travel("browser_webview_reload")}
        />
      }
    >
      {error ? (
        <EmptyState
          title="This local preview is unavailable."
          action={{ label: "Try again", onClick: retry }}
        />
      ) : !presented ? (
        <PaneLoading label="Opening preview" what="the local preview" />
      ) : null}
    </WorkspaceBrowserFrame>
  );
}
