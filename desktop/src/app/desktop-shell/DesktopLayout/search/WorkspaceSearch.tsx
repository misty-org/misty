import { useEffect, useRef } from "react";
import type { WorkspaceView } from "@app/windows";
import { useShortcutHandler } from "@features/settings/shortcuts";
import { Dialog, DialogContent, DialogTitle } from "@misty-ui/desktop";
import { lazyPart } from "@shared/lib/LazyPart";
import { useScopedSearch } from "@shared/lib/scopedSearch";
import { useSearchDialog } from "@app/shell/searchStore";
import type { SearchKind } from "./searchTypes";
import type { QuickOpenSource } from "./quickOpen";

const loadBody = () => import("./SearchBody").then((module) => module.SearchBody);
const SearchBody = lazyPart(loadBody);

function pageKind(path = ""): SearchKind | undefined {
  if (path.startsWith("/settings")) return "settings";
  if (path.startsWith("/spaces/")) return "space";
  return undefined;
}

export function WorkspaceSearch({
  onOpen,
  path,
  jump,
}: {
  jump?: QuickOpenSource;
  onOpen(view: WorkspaceView): void;
  path?: string;
}) {
  const open = useSearchDialog((state) => state.open);
  const setOpen = useSearchDialog((state) => state.setOpen);
  useShortcutHandler(
    "workspace.show_commands",
    () => {
      const state = useSearchDialog.getState();
      if (!state.open) state.setOpen(true, "/");
    },
    !open,
  );
  useShortcutHandler("app.command_palette", () => {
    const state = useSearchDialog.getState();
    state.setOpen(!state.open);
  });
  useShortcutHandler(
    "workspace.quick_open",
    () => {
      const state = useSearchDialog.getState();
      if (!state.open) state.setOpen(true, "~");
    },
    !!jump,
  );
  const back = useRef<(() => boolean) | null>(null);
  // It loads once the window has drawn, so the first search opens at once.
  useEffect(() => void loadBody().catch(() => undefined), []);
  const scopeNonce = useScopedSearch((state) => state.nonce);
  useEffect(() => {
    const request = useScopedSearch.getState().request;
    if (scopeNonce && request) useSearchDialog.getState().openScoped(request);
  }, [scopeNonce]);
  return (
    <Dialog open={open} onOpenChange={(next) => setOpen(next)}>
      <DialogContent
        placement="top"
        hideClose
        className="max-w-200 gap-0 overflow-hidden p-0"
        aria-describedby={undefined}
        onEscapeKeyDown={(event) => {
          if (back.current?.()) event.preventDefault();
        }}
      >
        <DialogTitle className="sr-only">Search</DialogTitle>
        {open ? (
          <SearchBody
            key={jump?.scope}
            jump={jump}
            onOpen={onOpen}
            here={pageKind(path)}
            back={back}
            close={() => setOpen(false)}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
