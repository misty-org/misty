import { registerShortcutHandler } from "@features/settings/shortcuts";
import type { SearchScope } from "@shared/lib/scopedSearch";
import { useSearchDialog } from "@app/shell/searchStore";
import { useEffect, useMemo, useLayoutEffect, useRef } from "react";
import type { WorkspaceView } from "@app/windows";
import type { SearchHit } from "./searchTypes";

export interface QuickOpenSource {
  scope: string;
  spaceId: string | null;
  current?: string;
  tabs: readonly WorkspaceView[];
}

// During an account or Space switch the layout and the visible Space can settle
// at different times. Do not fall back to Personal or another window's history.
// Work and Editor belong to no Space, so their scope is right in every one.
export function scoped(source: QuickOpenSource | undefined) {
  if (!source) return;
  try {
    const owner: unknown = JSON.parse(source.scope);
    if (
      Array.isArray(owner) &&
      owner.length === 4 &&
      owner.slice(0, 3).every((part) => typeof part === "string" && part) &&
      (owner[3] === "global" || owner[3] === source.spaceId)
    )
      return source;
  } catch {
    // A restored scope may predate per-window navigation.
  }
}
// Commands may settle after a user dismissed Quick Open, changed scope, or
// opened a second palette. Only the original, visible instance may navigate.
export function useQuickOpenInteraction(scope: SearchScope | null) {
  const interaction = useMemo(() => {
    let live = false;
    return {
      current() {
        const state = useSearchDialog.getState();
        return live && state.open && state.scope === scope;
      },
      mount() {
        live = true;
        return () => {
          live = false;
        };
      },
    };
  }, [scope]);
  useLayoutEffect(() => interaction.mount(), [interaction]);
  return interaction;
}

export function useRecentTabShortcuts(
  enabled: boolean,
  rows: readonly SearchHit[],
  run: (hit: SearchHit) => void,
) {
  const active = useRef({ rows, run });
  useLayoutEffect(() => {
    active.current = { rows, run };
  }, [rows, run]);
  useEffect(() => {
    if (!enabled) return;
    // The board and section bindings share the same digits on some platforms.
    // Consume these while the palette is open, including a missing row, so
    // pressing a shortcut cannot unexpectedly change the layout underneath.
    const removers = Array.from({ length: 9 }, (_, index) =>
      ["workspace.tab_", "space.section_"].map((prefix) =>
        registerShortcutHandler(
          prefix + (index + 1),
          () => {
            const hit = active.current.rows[index];
            if (hit) void active.current.run(hit);
          },
          () => useSearchDialog.getState().open,
          100,
        ),
      ),
    ).flat();
    return () => removers.forEach((remove) => remove());
  }, [enabled]);
}
