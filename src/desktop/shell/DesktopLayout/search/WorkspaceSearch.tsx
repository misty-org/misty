import { useWorkspaceFiles } from "./UseWorkspaceFiles";
import {
  Columns2,
  Copy,
  CornerDownLeft,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Plus,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import {
  AgentAvatar,
  agentThreadPath,
  askAgentInThread,
  defaultAgentOf,
  usePersonalAgentsStore,
} from "@/features/agents";
import type { WorkspaceView } from "@/features/app-windows";
import { useShortcutHandler } from "@/features/shortcuts";
import { CommandPalette, Dialog, DialogContent, DialogTitle, Separator, Text } from "@misty/ui";
import { useWindowSpace } from "@/features/spaces";
import {
  openWorkspaceRoute,
  openWorkspaceRouteIn,
} from "@/desktop/shell/DesktopLayout/space_navigation";
import { matchScore } from "@/features/search";
import { SearchControls } from "./SearchControls";
import { readQuery } from "./search_query";
import { icon } from "./SearchIcons";
import { useSearchDialog, useSearchUses } from "./search_store";
import type { OpenIn, SearchHit, SearchKind } from "./search_types";
import { useSearchHits } from "./UseSearchHits";
import { useSearchPlaces } from "./search_places";
import { SearchKeys, SearchResults, type HitAction } from "./SearchResults";
import {
  useQuickOpenRows,
  useQuickOpenInteraction,
  useRecentTabShortcuts,
  type QuickOpenSource,
} from "./quick_open";
import { useScopedSearch } from "@/shared/lib/scoped_search";

const IDLE_QUERY = readQuery("", []);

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
  const scopeNonce = useScopedSearch((state) => state.nonce);
  useEffect(() => {
    const request = useScopedSearch.getState().request;
    if (scopeNonce && request) useSearchDialog.getState().openScoped(request);
  }, [scopeNonce]);
  return (
    <Dialog open={open} onOpenChange={(next) => setOpen(next)}>
      <DialogContent
        placement="top"
        className="max-w-220 gap-0 overflow-hidden p-0"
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

const splits: { place: Exclude<OpenIn, "tab">; label: string; key: string; Icon: LucideIcon }[] = [
  { place: "right", label: "Split right", key: "→", Icon: PanelRight },
  { place: "left", label: "Split left", key: "←", Icon: PanelLeft },
  { place: "down", label: "Split down", key: "↓", Icon: PanelBottom },
  { place: "up", label: "Split up", key: "↑", Icon: PanelTop },
];

const splitKeys: Record<string, Exclude<OpenIn, "tab">> = {
  ArrowRight: "right",
  ArrowLeft: "left",
  ArrowDown: "down",
  ArrowUp: "up",
};

function grouped(hits: SearchHit[], kind: SearchKind, typed: boolean) {
  const groups = new Map<string, SearchHit[]>();
  const cap = kind === "all" ? (typed ? 4 : 5) : 40;
  for (const [index, hit] of hits.entries()) {
    if (!typed && kind === "all" && hit.group === "Actions") continue;
    const heading =
      typed && index === 0 && kind === "all"
        ? "Top hit"
        : !typed && hit.group !== "Actions" && kind !== "commands" && hit.kind !== "workspaces"
          ? "Recents"
          : hit.group;
    const list = groups.get(heading) ?? [];
    if (!typed && kind === "all" && hit.group === "Open tabs") {
      if (list.length < 9) list.push({ ...hit, shortcutId: "workspace.tab_" + (list.length + 1) });
    } else if (list.length < (heading === "Actions" ? 6 : cap)) list.push(hit);
    groups.set(heading, list);
  }
  return [...groups];
}

function SearchBody({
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
  const [raw, setRaw] = useState(initial);
  const [running, setRunning] = useState("");
  const [error, setError] = useState("");
  const agents = usePersonalAgentsStore((state) => state.agents);
  useEffect(() => void useSearchUses.getState().load(), []);

  const query = useMemo(
    () =>
      readQuery(
        raw,
        agents.filter((agent) => agent.enabled || agent.system_managed),
        !!jump,
      ),
    [raw, agents, jump],
  );
  const scope = useSearchDialog((state) => state.scope);
  const interaction = useQuickOpenInteraction(scope);
  const close = () => {
    if (interaction.current()) dismiss();
  };
  const [scopeVersion, setScopeVersion] = useState(0);
  useEffect(() => scope?.subscribe?.(() => setScopeVersion((version) => version + 1)), [scope]);
  const text = scope ? raw.trim() : query.text;
  const kind: SearchKind = scope ? "files" : (query.kind ?? "all");
  const typed = text.length > 0;
  const newTab = useSearchDialog((state) => state.newTab);
  const openRoute = useCallback(
    (route: string) => {
      if (!interaction.current()) return;
      if (newTab) openWorkspaceRouteIn(route, "tab", onOpen);
      else openWorkspaceRoute(route, onOpen);
    },
    [newTab, onOpen, interaction],
  );
  const openTab = useCallback(
    (route: string) => {
      if (interaction.current()) openWorkspaceRouteIn(route, "tab", onOpen);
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
  const places = useSearchPlaces(onOpen, newTab);
  const space = useWindowSpace();
  const launching = !scope && !typed && !query.kind;
  const quickOnly = kind === "workspaces";
  const activate = useCallback(
    (view: WorkspaceView) => (newTab ? openTab(view.route) : onOpen(view)),
    [newTab, openTab, onOpen],
  );
  const quickHits = useQuickOpenRows(
    !scope && !query.ask && (quickOnly || kind === "all") ? jump : undefined,
    text,
    activate,
    openRoute,
    openIn,
  );
  const everything = useSearchHits({
    enabled: !scope && !quickOnly,
    quickHits: quickOnly ? undefined : quickHits,
    query: scope || quickOnly ? IDLE_QUERY : query,
    kind: scope ? "all" : kind,
    here,
    openRoute,
    openTab,
    openIn,
    places,
  });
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
  const localFiles = useWorkspaceFiles(!scope && kind === "files" ? jump : undefined, text);
  const hits = useMemo(
    () =>
      scopedHits ??
      (quickOnly
        ? quickHits
        : localFiles.hits.length
          ? [...localFiles.hits, ...everything.hits]
          : everything.hits),
    [scopedHits, quickOnly, quickHits, localFiles.hits, everything.hits],
  );
  const waiting = scopedHits || quickOnly ? false : everything.waiting || localFiles.waiting;
  const groups = useMemo(
    () =>
      scope
        ? scopedHits?.length
          ? ([[scope.label, scopedHits]] as [string, SearchHit[]][])
          : []
        : grouped(hits, kind, typed),
    [scope, scopedHits, hits, kind, typed],
  );

  const run = async (hit: SearchHit) => {
    if (running || !interaction.current()) return;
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
    !acting && launching ? shown.filter((hit) => hit.group === "Open tabs") : [],
    run,
  );
  const current = shown.find((hit) => hit.id.toLowerCase() === active.toLowerCase()) ?? shown[0];
  const defaultAgent = useMemo(
    () => defaultAgentOf(agents) ?? agents.find((agent) => agent.enabled),
    [agents],
  );
  const openHitIn = (hit: SearchHit, place: OpenIn) => {
    if (running || !interaction.current()) return;
    if (!hit.openIn) return void run(hit);
    if (!hit.localOnly && hit.kind !== "workspaces") useSearchUses.getState().note(hit.id, text);
    hit.openIn(place);
    close();
  };
  const actionsOf = (hit: SearchHit): HitAction[] => {
    const list: HitAction[] = [
      { id: "open", label: "Open", mark: icon(CornerDownLeft), keys: ["↵"], run: () => run(hit) },
    ];
    if (hit.openIn) {
      list.push({
        id: "tab",
        label: "Open in new tab",
        mark: icon(Plus),
        keys: ["⌘", "↵"],
        run: () => openHitIn(hit, "tab"),
      });
      list.push({
        id: "split",
        label: "Split…",
        mark: icon(Columns2),
        keys: ["⌥", "↵"],
        run: () => setSplitting("list"),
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
    if (!hit.localOnly && defaultAgent && !hit.id.startsWith("action:"))
      list.push({
        id: "ask",
        label: `Ask ${defaultAgent.name} about it`,
        mark: <AgentAvatar agent={defaultAgent} compact />,
        run: async () => {
          const where = hit.link ?? hit.detail;
          const about = where ? `${hit.title} (${where})` : hit.title;
          const prompt = text ? `${text}\n\nAbout: ${about}` : `Tell me about ${about}`;
          const place = await askAgentInThread(defaultAgent.id, prompt, space?.id);
          openRoute(agentThreadPath(place.spaceId, place.channelId, place.threadId));
          close();
        },
      });
    return list;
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
  back.current = acting
    ? () => {
        if (splitting === "list") {
          setSplitting(false);
          setActionText("");
        } else stopActing();
        return true;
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
  const previewed = acting ?? (typed || scope ? current : undefined);
  return (
    <CommandPalette
      className="max-h-[min(--spacing(132),calc(100dvh_-_var(--spacing)_*_32))] min-h-[--spacing(72)]"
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
        if (!current) return;
        if (event.key === "Tab" && !event.shiftKey) {
          event.preventDefault();
          startActing(current);
          return;
        }
        if (event.key !== "Enter") return;
        if (event.metaKey || event.ctrlKey) {
          event.preventDefault();
          openHitIn(current, "tab");
        } else if (event.altKey && current.openIn) {
          event.preventDefault();
          startActing(current, true);
        }
      }}
    >
      <SearchControls
        kind={kind}
        scope={scope}
        acting={acting}
        splitting={!!splitting}
        raw={raw}
        actionText={actionText}
        stopActing={stopActing}
        workbench={!!jump}
        onChange={(value) => {
          if (acting) setActionText(value);
          else setRaw(value);
          setError("");
        }}
      />
      <SearchResults
        previewed={previewed}
        text={text}
        acting={!!acting}
        actions={actions}
        doAction={doAction}
        empty={!hits.length && !waiting && (typed || (!scope && !launching))}
        typed={typed}
        launching={launching}
        places={places}
        groups={groups}
        running={running}
        run={run}
        waiting={waiting}
        close={close}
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
            className="px-5 py-2 leading-(--text-body--line-height)"
          >
            {error}
          </Text>
        </>
      ) : null}
      <Separator />
      <SearchKeys acting={!!acting} splitting={!!splitting} current={current} />
    </CommandPalette>
  );
}
