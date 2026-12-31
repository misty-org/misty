import { usePersonalFiles } from "./UsePersonalFiles";
import { useWorkspaceFiles } from "./UseWorkspaceFiles";
import {
  Columns2,
  Copy,
  CornerDownLeft,
  Keyboard,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Pin,
  PinOff,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type RefObject } from "react";
import type { WorkspaceView } from "@/features/app-windows";
import { openSettings } from "@/features/settings";
import { spaceNavigationName, useWindowSpace } from "@/features/spaces";
import { CommandPalette, Separator, Text } from "@misty-ui/desktop";
import {
  openWorkspaceRoute,
  openWorkspaceRouteIn,
} from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import { matchScore } from "@/features/search";
import {
  parseInitialFilter,
  SearchControls,
  type FilterKind,
} from "@/features/search/SearchControls";
import { grouped } from "@misty/work/search/searchGroups";
import { icon } from "./SearchIcons";
import { usePinnedCommands, useSearchDialog, useSearchUses } from "./searchStore";
import type { OpenIn, SearchDrilldown, SearchHit, SearchKind } from "./searchTypes";
import { useSearchHits } from "./UseSearchHits";
import { useSearchPlaces } from "./searchPlaces";
import { SearchKeys, SearchResults, type HitAction } from "./SearchResults";
import { useQuickOpenInteraction, useRecentTabShortcuts, type QuickOpenSource } from "./quickOpen";

const splits: { place: OpenIn; label: string; key: string; Icon: LucideIcon }[] = [
  { place: "right", label: "Split right", key: "→", Icon: PanelRight },
  { place: "left", label: "Split left", key: "←", Icon: PanelLeft },
  { place: "down", label: "Split down", key: "↓", Icon: PanelBottom },
  { place: "up", label: "Split up", key: "↑", Icon: PanelTop },
];

const splitKeys: Record<string, OpenIn> = {
  ArrowRight: "right",
  ArrowLeft: "left",
  ArrowDown: "down",
  ArrowUp: "up",
};

export function SearchBody({
  jump,
  onOpen,
  here,
  back,
  close: dismiss,
}: {
  onOpen(view: WorkspaceView): void;
  jump?: QuickOpenSource;
  here?: SearchKind;
  back: RefObject<(() => boolean) | null>;
  close(): void;
}) {
  const initial = useSearchDialog((state) => state.initial);
  const parsedInitial = useMemo(() => parseInitialFilter(initial), [initial]);
  const [filter, setFilter] = useState<FilterKind | null>(parsedInitial.filter);
  const [raw, setRaw] = useState(parsedInitial.text);
  const [scopeMenuOpen, setScopeMenuOpen] = useState(false);
  const [running, setRunning] = useState("");
  const [error, setError] = useState("");
  useEffect(() => void useSearchUses.getState().load(), []);

  const space = useWindowSpace();
  const contextLabel = space ? spaceNavigationName(space) : undefined;
  const scope = useSearchDialog((state) => state.scope);
  const interaction = useQuickOpenInteraction(scope);
  const close = () => {
    if (interaction.current()) dismiss();
  };
  const [scopeVersion, setScopeVersion] = useState(0);
  useEffect(() => scope?.subscribe?.(() => setScopeVersion((version) => version + 1)), [scope]);

  const text = raw.trim();
  const kind: SearchKind = scope ? "files" : (filter ?? "all");
  const typed = text.length > 0;
  const query = useMemo(() => ({ text, kind: filter ?? undefined }), [text, filter]);

  const openRoute = useCallback(
    (route: string) => {
      if (!interaction.current()) return;
      openWorkspaceRoute(route, onOpen);
    },
    [onOpen, interaction],
  );
  const openIn = useCallback(
    (route: string, place: OpenIn) => {
      if (interaction.current()) openWorkspaceRouteIn(route, place, onOpen);
    },
    [onOpen, interaction],
  );

  const [active, setActive] = useState("");
  const [acting, setActing] = useState<SearchHit | null>(null);
  const [splitting, setSplitting] = useState<false | "direct" | "list">(false);
  const [actionText, setActionText] = useState("");
  const [drilldown, setDrilldown] = useState<SearchDrilldown | null>(null);
  const [drilldownText, setDrilldownText] = useState("");

  const places = useSearchPlaces(onOpen);
  const launching = !scope && !drilldown && !typed && !filter;
  const personalFiles = usePersonalFiles(
    !scope && !drilldown && (kind === "all" || kind === "files") ? text : "",
    openRoute,
  );
  const everything = useSearchHits({
    enabled: !scope && !drilldown,
    personalFiles: personalFiles.hits,
    query: scope || drilldown ? { text: "" } : query,
    kind: scope || drilldown ? "all" : kind,
    here,
    jump,
    openRoute,
    openIn,
    places,
  });

  const drilldownHits = useMemo<SearchHit[] | null>(() => {
    if (!drilldown) return null;
    return drilldown.items(drilldownText.trim());
  }, [drilldown, drilldownText]);

  const scopedHits = useMemo<SearchHit[] | null>(() => {
    if (!scope) return null;
    void scopeVersion;
    return scope.search(text).map((hit, index) => ({
      id: `scope:${hit.id}`,
      kind: "files",
      group: scope.label,
      title: hit.title,
      detail: hit.detail,
      icon: hit.icon,
      match: 1000 - index,
      open: hit.open,
    }));
  }, [scope, scopeVersion, text]);

  const localFiles = useWorkspaceFiles(
    !scope && !drilldown && (kind === "files" || (kind === "all" && typed)) ? jump : undefined,
    text,
  );

  const hits = useMemo(() => {
    if (drilldownHits) return drilldownHits;
    if (scopedHits) return scopedHits;
    return localFiles.hits.length ? [...localFiles.hits, ...everything.hits] : everything.hits;
  }, [drilldownHits, scopedHits, localFiles.hits, everything.hits]);

  const waiting =
    drilldownHits || scopedHits
      ? false
      : everything.waiting || localFiles.waiting || personalFiles.waiting;

  const groups = useMemo<[string, SearchHit[]][]>(() => {
    if (drilldown) {
      return drilldownHits?.length ? [[drilldown.label, drilldownHits]] : [];
    }
    if (scope) {
      return scopedHits?.length ? [[scope.label, scopedHits]] : [];
    }
    if (launching) {
      return everything.zeroGroups;
    }
    return grouped(hits, kind, typed);
  }, [
    drilldown,
    drilldownHits,
    scope,
    scopedHits,
    launching,
    everything.zeroGroups,
    hits,
    kind,
    typed,
  ]);

  const startDrilldown = (next: SearchDrilldown) => {
    setDrilldown(next);
    setDrilldownText("");
    setActive("");
    setError("");
  };
  const stopDrilldown = () => {
    setDrilldown(null);
    setDrilldownText("");
    setActive("");
  };

  const run = async (hit: SearchHit) => {
    if (running || !interaction.current()) return;
    if (hit.drilldown) {
      startDrilldown(hit.drilldown);
      return;
    }
    if (!hit.localOnly && hit.kind !== "workspaces") useSearchUses.getState().note(hit.id, text);
    setError("");
    let result: void | Promise<void>;
    try {
      result = hit.open();
    } catch (reason) {
      if (interaction.current())
        setError(reason instanceof Error ? reason.message : String(reason));
      return;
    }
    if (!(result instanceof Promise)) {
      close();
      return;
    }
    setRunning(hit.id);
    try {
      await result;
      close();
    } catch (reason) {
      if (interaction.current())
        setError(reason instanceof Error ? reason.message : "That didn’t go through. Try again.");
    } finally {
      if (interaction.current()) setRunning("");
    }
  };

  const shown = groups.flatMap(([, list]) => list);
  useRecentTabShortcuts(
    !!jump,
    !acting && !drilldown && launching ? shown.filter((hit) => hit.group === "Open tabs") : [],
    run,
  );
  const current = shown.find((hit) => hit.id.toLowerCase() === active.toLowerCase()) ?? shown[0];

  const openHitIn = (hit: SearchHit, place: OpenIn) => {
    if (running || !interaction.current()) return;
    if (!hit.openIn) return void run(hit);
    if (!hit.localOnly && hit.kind !== "workspaces") useSearchUses.getState().note(hit.id, text);
    hit.openIn(place);
    close();
  };

  const startActing = (hit: SearchHit, split = false) => {
    setActing(hit);
    setSplitting(split ? "direct" : false);
    setActionText("");
    setActive("");
  };
  const stopActing = () => {
    setActive(acting?.id ?? "");
    setActing(null);
    setSplitting(false);
    setActionText("");
  };

  const actionsOf = (hit: SearchHit): HitAction[] => {
    const list: HitAction[] = [
      {
        id: "open",
        label: hit.drilldown ? "Choose" : "Open",
        mark: icon(CornerDownLeft),
        keys: ["↵"],
        run: () => run(hit),
      },
    ];
    if (hit.openIn) {
      list.push({
        id: "split",
        label: "Split…",
        mark: icon(Columns2),
        keys: ["⌥", "↵"],
        run: () => setSplitting("list"),
      });
    }
    if (hit.actions) {
      for (const extra of hit.actions()) {
        list.push({
          ...extra,
          run: async () => {
            await extra.run();
            close();
          },
        });
      }
    }
    if (hit.kind === "commands" && hit.id.startsWith("command:")) {
      const pinned = usePinnedCommands.getState().isPinned(hit.id);
      list.push({
        id: "pin-command",
        label: pinned ? "Unpin command" : "Pin command",
        mark: icon(pinned ? PinOff : Pin),
        run: () => {
          usePinnedCommands.getState().toggle(hit.id);
          stopActing();
        },
      });
    }
    if (hit.shortcutId) {
      list.push({
        id: "edit-shortcut",
        label: "Edit shortcut in Settings",
        mark: icon(Keyboard),
        run: () => {
          openSettings("shortcuts");
          close();
        },
      });
    }
    if (hit.link)
      list.push({
        id: "copy",
        label: "Copy link",
        mark: icon(Copy),
        run: async () => {
          await navigator.clipboard.writeText(hit.link!);
          close();
        },
      });
    return list;
  };

  back.current =
    acting || drilldown || filter
      ? () => {
          if (acting) {
            if (splitting === "list") {
              setSplitting(false);
              setActionText("");
            } else {
              stopActing();
            }
            return true;
          }
          if (drilldown) {
            stopDrilldown();
            return true;
          }
          if (filter && !text) {
            setFilter(null);
            return true;
          }
          return false;
        }
      : null;

  const splitActions = (hit: SearchHit): HitAction[] =>
    splits.map((split) => ({
      id: `split-${split.place}`,
      label: split.label,
      mark: icon(split.Icon),
      keys: [split.key],
      run: () => openHitIn(hit, split.place),
    }));

  const actions = acting
    ? (splitting ? splitActions(acting) : actionsOf(acting)).filter(
        (action) => !actionText || matchScore(action.label, actionText),
      )
    : [];

  const doAction = async (action: HitAction) => {
    setError("");
    try {
      await action.run();
    } catch (reason) {
      if (interaction.current())
        setError(reason instanceof Error ? reason.message : "That didn’t go through. Try again.");
    }
  };

  const activeText = drilldown ? drilldownText.trim() : text;
  const previewed = acting ?? (typed || filter || scope ? current : undefined);

  return (
    <CommandPalette
      className="max-h-[min(--spacing(128),calc(100dvh_-_var(--spacing)_*_32))]"
      shouldFilter={false}
      loop
      value={active}
      onValueChange={setActive}
      onKeyDown={(event) => {
        if (acting) {
          const side = splitting && !actionText ? splitKeys[event.key] : undefined;
          if (side) {
            event.preventDefault();
            openHitIn(acting, side);
            return;
          }
          if (event.key === "Backspace" && !actionText) {
            event.preventDefault();
            stopActing();
          }
          return;
        }
        if (event.key === "Tab" && event.shiftKey && !drilldown && !scope) {
          event.preventDefault();
          setScopeMenuOpen((open) => !open);
          return;
        }
        if (!current) return;
        if (event.key === "Tab" && !event.shiftKey && !drilldown) {
          event.preventDefault();
          startActing(current);
          return;
        }
        if (event.key !== "Enter") return;
        if (event.metaKey || event.ctrlKey) {
          event.preventDefault();
          void run(current);
        } else if (event.altKey && current.openIn) {
          event.preventDefault();
          startActing(current, true);
        }
      }}
    >
      <SearchControls
        clearScope={() => useSearchDialog.getState().clearScope()}
        filter={filter}
        scope={scope}
        drilldown={drilldown}
        acting={acting}
        splitting={!!splitting}
        raw={raw}
        actionText={actionText}
        drilldownText={drilldownText}
        scopeMenuOpen={scopeMenuOpen}
        contextLabel={contextLabel}
        onScopeMenuOpenChange={setScopeMenuOpen}
        onSelectFilter={(next) => {
          setFilter(next);
          setActive("");
          setError("");
        }}
        stopActing={stopActing}
        stopDrilldown={stopDrilldown}
        onChange={(value) => {
          if (acting) setActionText(value);
          else if (drilldown) setDrilldownText(value);
          else setRaw(value);
          setError("");
        }}
      />
      <SearchResults
        previewed={previewed}
        text={activeText}
        acting={!!acting}
        actions={actions}
        doAction={doAction}
        empty={!shown.length && !waiting}
        typed={Boolean(activeText)}
        groups={groups}
        running={running}
        run={run}
        waiting={waiting}
      />
      {error ? (
        <>
          <Separator />
          <Text
            wrap
            as="div"
            size="caption"
            tone="bright"
            role="alert"
            className="px-4 py-2 leading-(--text-body--line-height)"
          >
            {error}
          </Text>
        </>
      ) : null}
      <Separator />
      <SearchKeys
        acting={!!acting}
        drilldown={!!drilldown}
        splitting={!!splitting}
        current={current}
      />
    </CommandPalette>
  );
}
