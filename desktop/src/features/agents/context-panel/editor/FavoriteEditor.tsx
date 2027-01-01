// Scope the preference to this profile, recheck the approved local Git checkout and ask before opening.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { SquareArrowOutUpRight } from "lucide-react";
import { FavoriteEditorDialog, MenuItem, MenuSubmenu, notify } from "@misty-ui/desktop";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@api/client/session";
import { currentProfile, currentWindowId, spaceWindow, type ViewWatch } from "@app/windows";
import { useShortcutHandler, useShortcutLabel } from "@features/settings/shortcuts";
import { agentAccountId } from "@features/agents/personal/agentAccount";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "@api/native/invoke";

// Keep the fixed host preset identifiers. No custom programs, user paths,
// terminal commands, URL launchers or remote editor connections.
export const EDITOR_PRESETS = [
  { value: "vscode", label: "Visual Studio Code" },
  { value: "cursor", label: "Cursor" },
  { value: "windsurf", label: "Windsurf" },
  { value: "zed", label: "Zed" },
  { value: "vscodium", label: "VSCodium" },
  { value: "idea", label: "IntelliJ IDEA" },
  { value: "webstorm", label: "WebStorm" },
  { value: "sublime", label: "Sublime Text" },
  { value: "xcode", label: "Xcode" },
] as const;

const presets = [...EDITOR_PRESETS];

let cachedInstalledEditors: Promise<typeof presets> | null = null;

export function listInstalledEditors(): Promise<typeof presets> {
  if (!hasTauriInternals()) return Promise.resolve([]);
  if (!cachedInstalledEditors) {
    cachedInstalledEditors = Promise.all(presets.map((editor) => installed(editor.value))).then(
      (flags) => presets.filter((_, idx) => flags[idx]),
    );
  }
  return cachedInstalledEditors;
}

export function useInstalledEditors() {
  const [editors, setEditors] = useState<typeof presets>([]);
  useEffect(() => {
    let active = true;
    void listInstalledEditors().then((list) => {
      if (active) setEditors(list);
    });
    return () => {
      active = false;
    };
  }, []);
  return editors;
}

export function openPathInEditor(account: string, path: string, target: string) {
  return invoke<void>("project_open_in", { account, path, target });
}

export function OpenInEditorSubmenu({
  account,
  path,
  disabled,
}: {
  account?: string;
  path: string;
  disabled?: boolean;
}) {
  const editors = useInstalledEditors();
  const effectiveAccount = account || agentAccountId();
  if (!hasTauriInternals() || !effectiveAccount || !path) return null;
  return (
    <MenuSubmenu icon={SquareArrowOutUpRight} label="Open in editor">
      {editors.length === 0 ? (
        <MenuItem label="No supported editors detected" disabled />
      ) : (
        editors.map((editor) => (
          <MenuItem
            key={editor.value}
            label={editor.label}
            disabled={disabled}
            onSelect={() => {
              void openPathInEditor(effectiveAccount, path, editor.value).catch((cause) =>
                notify({
                  tone: "error",
                  message:
                    cause instanceof Error ? cause.message : `Couldn't open in ${editor.label}.`,
                }),
              );
            }}
          />
        ))
      )}
    </MenuSubmenu>
  );
}
function installed(target: string) {
  return invoke<{ installed: boolean }>("project_program_icon", { target }).then(
    (value) => value?.installed === true,
    () => false,
  );
}
async function verifyCheckout(account: string, path: string) {
  if (
    !path ||
    !/^(?:\/|[A-Za-z]:[\\/])/.test(path) ||
    /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(path) ||
    path.split(/[\\/]/).some((part) => part === ".." || part === ".")
  )
    throw Error();
  // The read-only host check pins the path to the current window's account,
  // rejects aliases, and requires linked Git metadata, including worktrees.
  const scan = await invoke<{ worktree: boolean } | null>("project_workspace_maintenance", {
    account,
    workspaceRoot: path,
  });
  if (!scan || typeof scan.worktree !== "boolean") throw Error();
}
type Review = {
  path?: string;
  selected?: string;
  editors: typeof presets;
  error?: string;
  loading: boolean;
  opening: boolean;
};
export function useFavoriteEditor({
  account,
  space,
  scope,
  focus,
  resolve,
}: {
  account: string;
  space: string | null;
  scope: string;
  /** Whether the chat it belongs to has the focus. The picker closes when it loses it. */
  focus: ViewWatch;
  resolve(): Promise<string>;
}) {
  const [review, setReview] = useState<Review>();
  const active = useRef<symbol | undefined>(undefined);
  const owner = useRef<{ valid(): boolean; resolve(): Promise<string>; key: string } | undefined>(
    undefined,
  );
  const processing = useRef(false);
  const shortcut = useShortcutLabel("editor.openFavorite");
  function close() {
    active.current = undefined;
    owner.current = undefined;
    processing.current = false;
    setReview(undefined);
  }
  useLayoutEffect(() => {
    close();
    return () => {
      active.current = undefined;
      owner.current = undefined;
      processing.current = false;
    };
  }, [scope, account, space]);
  useLayoutEffect(
    () =>
      focus.watch(() => {
        if (active.current && !focus.now()) close();
      }),
    [focus],
  );
  function begin() {
    if (!scope || active.current || !focus.now() || !hasTauriInternals()) return false;
    const generation = readAPISessionGeneration();
    const profile = currentProfile().id;
    const windowId = currentWindowId();
    const key = "misty.desktop:editor:" + JSON.stringify([profile, account, space]);
    const token = Symbol();
    const valid = () =>
      !!(
        token === active.current &&
        profile &&
        windowId &&
        account &&
        account === readAPIAccountId() &&
        account === agentAccountId() &&
        !isAPISignedOut() &&
        !isAPISessionTransitioning() &&
        generation === readAPISessionGeneration() &&
        currentProfile().id === profile &&
        currentWindowId() === windowId &&
        spaceWindow().spaceId === space &&
        document.visibilityState !== "hidden" &&
        focus.now()
      );
    active.current = token;
    if (!valid()) {
      close();
      return false;
    }
    owner.current = { valid, resolve, key };
    setReview({ loading: true, opening: false, editors: [] });
    const prepare = async () => {
      const path = await resolve();
      if (!valid()) return closeIfCurrent();
      await verifyCheckout(account, path);
      if (!valid()) return closeIfCurrent();
      const known = await Promise.all(presets.map((editor) => installed(editor.value)));
      if (!valid()) return closeIfCurrent();
      const editors = presets.filter((_, index) => known[index]);
      let stored: string | null = null;
      try {
        stored = window.localStorage.getItem(key);
      } catch {}
      const selected = (editors.find((editor) => editor.value === stored) ?? editors[0])?.value;
      setReview({
        path,
        editors,
        selected,
        opening: false,
        loading: false,
        error: selected ? undefined : "No supported local editor was found.",
      });
    };
    function closeIfCurrent() {
      if (token === active.current) close();
    }
    void prepare().catch(() => {
      if (!valid()) return closeIfCurrent();
      setReview({
        loading: false,
        opening: false,
        editors: [],
        error: "Check the local checkout and reopen it in this window.",
      });
    });
    return true;
  }
  async function open() {
    const session = owner.current;
    const selected = review?.selected;
    const path = review?.path;
    if (
      !session ||
      !path ||
      !selected ||
      review.error ||
      processing.current ||
      !review.editors.some((item) => item.value === selected)
    )
      return;
    if (!session.valid()) return close();
    processing.current = true;
    setReview({ ...review, opening: true });
    try {
      const actual = await session.resolve();
      if (!session.valid() || actual !== path || !(await installed(selected)) || !session.valid())
        throw Error();
      await verifyCheckout(account, path);
      if (!session.valid()) throw Error();
      await invoke<void>("project_open_in", { account, path, target: selected });
      if (session.valid()) {
        try {
          window.localStorage.setItem(session.key, selected);
        } catch {}
      }
      if (session === owner.current) close();
    } catch {
      if (session !== owner.current) return;
      if (!session.valid()) return close();
      processing.current = false;
      setReview({
        ...review,
        opening: false,
        error:
          "Couldn’t open that checkout. Recheck the folder and editor, then reopen the picker.",
      });
    }
  }
  useShortcutHandler(
    "editor.openFavorite",
    ({ event }) => {
      if (event.repeat || event.isComposing || event.keyCode === 229) return false;
      return begin();
    },
    () =>
      !!scope &&
      !active.current &&
      focus.now() &&
      !document.activeElement?.closest(
        ".xterm,.cm-editor,[data-terminal-pane],[data-private-editor],[data-browser-shortcuts],[hidden],[inert],[aria-hidden=true]",
      ) &&
      !document.querySelector(
        "[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed]),[data-misty-dictating]",
      ),
  );
  return {
    shortcut,
    begin,
    dialog:
      scope && review ? (
        <FavoriteEditorDialog
          {...review}
          onClose={() => {
            if (!processing.current) close();
          }}
          onOpen={() => void open()}
          onSelect={(selected) => {
            if (!processing.current && review.editors.some((item) => item.value === selected))
              setReview({ ...review, selected });
          }}
        />
      ) : null,
  };
}
