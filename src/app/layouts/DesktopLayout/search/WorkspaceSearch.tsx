import {
  Columns2,
  Copy,
  CornerDownLeft,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Plus,
  X,
  type LucideIcon,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import {
  AgentAvatar,
  askInNewChat,
  defaultAgentOf,
  shortAgo,
  usePersonalAgentsStore,
} from "@/features/agents";
import type { WorkspaceView } from "@/features/app-windows";
import { ShortcutText, useShortcutHandler } from "@/features/shortcuts";
import {
  AddAppTile,
  AppLogoImage,
  AppTile,
  Badge,
  CommandPalette,
  CommandPaletteFoot,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPaletteMatch,
  CommandPalettePreviewHeader,
  CommandPalettePreviewMedia,
  CommandPalettePreviewQuote,
  CommandPaletteSplit,
  Dialog,
  DialogContent,
  DialogTitle,
  cn,
  IconButton,
  MistyAppLogo,
  PlaceChip,
  SidewaysScroll,
  Kbd,
  OverflowFadeText,
  PropertyList,
  Separator,
  Skeleton,
  Text,
  homeAppsClass,
} from "@misty/ui";
import {
  appRoute,
  MessageContextPreview,
  TaskPreview,
  useLauncherApps,
  useRegistryApps,
  useWindowSpace,
} from "@/features/spaces";
import {
  endPreview,
  keepPreview,
  newPreviewTabId,
  WebPreviewStage,
  webTabOfPreview,
} from "@/features/browser";
import {
  EmbeddedUniversalPreview,
  fileUrl,
  knownLinkPreview,
  loadLinkPreview,
  previewKind,
  useLinkPreviewSetting,
  type LinkPreview,
} from "@/features/files";
import { useRegistry } from "@/native/registry";
import { markSlotClass } from "@/app/layouts/DesktopLayout/styles";
import {
  agentChatRoute,
  isPersonalAgentChatRoute,
  openNewChat,
  openWorkspaceRoute,
  openWorkspaceRouteIn,
} from "@/app/layouts/DesktopLayout/space_navigation";
import { choosePlace } from "@/app/layouts/DesktopLayout/place_store";
import { markParts, matchScore, type Part } from "./search_rank";
import { prefixes, readQuery } from "./search_query";
import { icon } from "./SearchIcons";
import { useSearchDialog, useSearchUses } from "./search_store";
import { searchKinds, type OpenIn, type SearchHit, type SearchKind } from "./search_types";
import { useSearchHits } from "./UseSearchHits";
import { exploreRoute, useSearchPlaces } from "./search_places";
import { useNow } from "@/shared/hooks/use_now";
import { useScopedSearch } from "@/shared/lib/scoped_search";

const IDLE_QUERY = readQuery("", []);

function pageKind(path = ""): SearchKind | undefined {
  if (path.startsWith("/agents")) return "chats";
  if (path.startsWith("/settings")) return "settings";
  if (path.startsWith("/spaces/")) return "space";
  return undefined;
}

export function WorkspaceSearch({
  onOpen,
  path,
}: {
  onOpen(view: WorkspaceView): void;
  path?: string;
}) {
  const open = useSearchDialog((state) => state.open);
  const setOpen = useSearchDialog((state) => state.setOpen);
  useShortcutHandler("app.command_palette", () => {
    const state = useSearchDialog.getState();
    state.setOpen(!state.open);
  });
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

function Hint(props: { className?: string; children: ReactNode }) {
  return (
    <Text bare tone="muted" className={props.className}>
      {props.children}
    </Text>
  );
}

function Keys({ label, keys }: { label: string; keys: string[] }) {
  return (
    <Hint>
      {label}
      {keys.map((key, index) => (
        <Kbd key={key} size="micro" className={index ? "ml-0.5" : "ml-1"}>
          {key}
        </Kbd>
      ))}
    </Hint>
  );
}

const prefixNames: Record<string, string> = {
  "/": "Commands",
  "#": "This Space",
  "!": "Messages",
  "~": "Files",
  ">": "Web",
};

interface HitAction {
  id: string;
  label: string;
  mark: ReactNode;
  keys?: string[];
  run(): void | Promise<void>;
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

const shownFileKinds = new Set(["image", "video", "pdf", "audio"]);

function usePagePreview(url: string | undefined) {
  const allowed = useLinkPreviewSetting((state) => state.enabled);
  const [found, setFound] = useState<{ url: string; preview: LinkPreview | null }>();
  const wanted = allowed ? url : undefined;
  useEffect(() => {
    if (!wanted || knownLinkPreview(wanted) !== undefined) return;
    let live = true;
    const timer = window.setTimeout(() => {
      void loadLinkPreview(wanted).then((preview) => live && setFound({ url: wanted, preview }));
    }, 150);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [wanted]);
  if (!wanted) return null;
  const known = knownLinkPreview(wanted);
  if (known !== undefined) return known;
  return found?.url === wanted ? found.preview : null;
}

const livePages = typeof navigator !== "undefined" && /mac/i.test(navigator.platform);

function Preview({
  hit,
  text,
  liveTab,
  spaceId,
  onLeave,
}: {
  hit: SearchHit;
  text: string;
  liveTab: string;
  spaceId: string;
  onLeave: () => void;
}) {
  const preview = hit.preview;
  const quote = preview?.quote ?? hit.excerpt;
  const facts = (preview?.facts ?? []).filter((fact) => fact.value);
  const live = Boolean(livePages && preview?.live && preview.page);
  const page = usePagePreview(live ? undefined : preview?.page);
  const file = preview?.file;
  const fileKind = file ? previewKind(file.name, "") : undefined;
  if (live && preview?.page)
    return (
      <WebPreviewStage
        tabId={liveTab}
        url={preview.page}
        spaceId={spaceId}
        muted={Boolean(preview.muted)}
        onLeave={onLeave}
      />
    );
  if (preview?.message)
    return (
      <MessageContextPreview spaceId={preview.message.spaceId} messageId={preview.message.id} />
    );
  if (preview?.task) return <TaskPreview spaceId={preview.task.spaceId} taskId={preview.task.id} />;
  if (file && fileKind && shownFileKinds.has(fileKind))
    return (
      <CommandPalettePreviewMedia>
        <EmbeddedUniversalPreview
          key={`${file.path}:${file.modifiedMs}`}
          name={file.name}
          mimeType=""
          url={fileUrl(file.path, file.modifiedMs)}
        />
      </CommandPalettePreviewMedia>
    );
  if (page?.image)
    return (
      <CommandPalettePreviewMedia>
        <img src={page.image} alt="" loading="lazy" />
      </CommandPalettePreviewMedia>
    );
  return (
    <>
      <CommandPalettePreviewHeader
        mark={hit.icon}
        title={text ? <Marked parts={markParts(hit.title, text)} /> : hit.title}
      />
      {quote?.length ? (
        <CommandPalettePreviewQuote>
          <Marked parts={quote} />
        </CommandPalettePreviewQuote>
      ) : null}
      {facts.length ? (
        <PropertyList
          layout="info"
          items={facts.map((fact) => ({ label: fact.label, value: fact.value }))}
        />
      ) : null}
    </>
  );
}

function Marked({ parts }: { parts: Part[] }) {
  return (
    <>
      {parts.map((part, index) =>
        part.marked ? (
          <CommandPaletteMatch key={index}>{part.text}</CommandPaletteMatch>
        ) : (
          <span key={index}>{part.text}</span>
        ),
      )}
    </>
  );
}

function grouped(hits: SearchHit[], kind: SearchKind, typed: boolean) {
  const groups = new Map<string, SearchHit[]>();
  const cap = kind === "all" ? (typed ? 4 : 5) : 40;
  for (const [index, hit] of hits.entries()) {
    if (!typed && kind === "all" && hit.group === "Actions") continue;
    const heading =
      typed && index === 0 && kind === "all"
        ? "Top hit"
        : !typed && hit.group !== "Actions" && kind !== "commands"
          ? "Recents"
          : hit.group;
    const list = groups.get(heading) ?? [];
    if (list.length < (heading === "Actions" ? 6 : cap)) list.push(hit);
    groups.set(heading, list);
  }
  return [...groups];
}

function SearchBody({
  onOpen,
  here,
  back,
  close,
}: {
  onOpen(view: WorkspaceView): void;
  here?: SearchKind;
  back: RefObject<(() => boolean) | null>;
  close(): void;
}) {
  const now = useNow();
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
      ),
    [raw, agents],
  );
  const scope = useSearchDialog((state) => state.scope);
  const [scopeVersion, setScopeVersion] = useState(0);
  useEffect(() => scope?.subscribe?.(() => setScopeVersion((version) => version + 1)), [scope]);
  const text = scope ? raw.trim() : query.text;
  const kind: SearchKind = scope ? "files" : (query.kind ?? "all");
  const typed = text.length > 0;
  const openRoute = useCallback(
    (route: string) => {
      if (isPersonalAgentChatRoute(route)) choosePlace("personal");
      openWorkspaceRoute(route, onOpen);
    },
    [onOpen],
  );
  const openTab = useCallback(
    (route: string) => openWorkspaceRouteIn(route, "tab", onOpen),
    [onOpen],
  );
  const openIn = useCallback(
    (route: string, place: OpenIn) => {
      if (isPersonalAgentChatRoute(route)) choosePlace("personal");
      openWorkspaceRouteIn(route, place, onOpen);
    },
    [onOpen],
  );
  const onNewChat = useCallback(() => openNewChat(onOpen), [onOpen]);
  const [active, setActive] = useState("");
  const [liveTab] = useState(newPreviewTabId);
  const kept = useRef(false);
  useEffect(
    () => () => {
      if (!kept.current) endPreview(liveTab);
    },
    [liveTab],
  );
  const [acting, setActing] = useState<SearchHit | null>(null);
  const [splitting, setSplitting] = useState<false | "direct" | "list">(false);
  const [actionText, setActionText] = useState("");
  const places = useSearchPlaces(onOpen);
  const apps = useLauncherApps();
  const space = useWindowSpace();
  const launching = !scope && !typed && !query.kind;
  const registryCategories = useRegistry((state) => state.categories);
  const registryApps = useRegistryApps();
  const [shelf, setShelf] = useState<string>();
  const shelves = useMemo(() => {
    if (!space) return [];
    const used = new Set(registryApps.map((app) => app.category ?? "general"));
    return [
      { id: "misty", name: "Misty" },
      ...registryCategories.filter((one) => used.has(one.id)),
    ];
  }, [space, registryApps, registryCategories]);
  const picked = shelves.some((one) => one.id === shelf) ? shelf : undefined;
  const shownPlaces = !picked || picked === "misty" ? places : [];
  const shownApps =
    space && picked !== "misty" ? apps.filter((app) => !picked || app.category === picked) : [];
  const everything = useSearchHits({
    query: scope ? IDLE_QUERY : query,
    kind: scope ? "all" : kind,
    here,
    openRoute,
    openTab,
    openIn,
    onNewChat,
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
  const hits = scopedHits ?? everything.hits;
  const waiting = scopedHits ? false : everything.waiting;
  const groups = useMemo(
    () =>
      scope
        ? scopedHits?.length
          ? ([[scope.label, scopedHits]] as [string, SearchHit[]][])
          : []
        : launching
          ? []
          : grouped(hits, kind, typed),
    [scope, scopedHits, hits, kind, typed, launching],
  );

  const keptLive = (hit: SearchHit) => {
    const url = hit.preview?.live && !hit.id.startsWith("tab:") ? hit.preview.page : undefined;
    if (!livePages || !url || webTabOfPreview(liveTab) !== url) return "";
    kept.current = true;
    return keepPreview(liveTab);
  };
  const followLive = () => {
    kept.current = true;
    openRoute(keepPreview(liveTab));
    close();
  };
  const run = async (hit: SearchHit) => {
    if (running) return;
    useSearchUses.getState().note(hit.id, text);
    setError("");
    const route = keptLive(hit);
    if (route) {
      openRoute(route);
      close();
      return;
    }
    let result: void | Promise<void>;
    try {
      result = hit.open();
    } catch (reason) {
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
      setError(reason instanceof Error ? reason.message : "That didn’t go through. Try again.");
    } finally {
      setRunning("");
    }
  };
  const shown = groups.flatMap(([, list]) => list);
  const current = shown.find((hit) => hit.id.toLowerCase() === active.toLowerCase()) ?? shown[0];
  const defaultAgent = useMemo(
    () => defaultAgentOf(agents) ?? agents.find((agent) => agent.enabled),
    [agents],
  );
  const openHitIn = (hit: SearchHit, place: OpenIn) => {
    if (!hit.openIn) return void run(hit);
    useSearchUses.getState().note(hit.id, text);
    const route = keptLive(hit);
    if (route) openIn(route, place);
    else hit.openIn(place);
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
    if (defaultAgent && !hit.id.startsWith("action:"))
      list.push({
        id: "ask",
        label: `Ask ${defaultAgent.name} about it`,
        mark: <AgentAvatar agent={defaultAgent} compact />,
        run: async () => {
          const where = hit.link ?? hit.detail;
          const about = where ? `${hit.title} (${where})` : hit.title;
          const prompt = text ? `${text}\n\nAbout: ${about}` : `Tell me about ${about}`;
          const id = await askInNewChat(defaultAgent.id, prompt);
          openRoute(agentChatRoute(defaultAgent.id, id));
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
      setError(reason instanceof Error ? reason.message : "That didn’t go through. Try again.");
    }
  };
  const previewed = acting ?? (typed || scope ? current : undefined);
  return (
    <CommandPalette
      className="h-[min(--spacing(140),calc(100dvh_-_var(--spacing)_*_32))]"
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
      <div className="flex min-w-0 items-center">
        {acting ? (
          <span className="flex max-w-1/2 min-w-0 flex-none items-center gap-0.5 pt-1 pl-5">
            <Badge variant="outline" className="min-w-0">
              <OverflowFadeText>{acting.title}</OverflowFadeText>
            </Badge>
            <IconButton label="Back to results" onClick={stopActing}>
              <X />
            </IconButton>
          </span>
        ) : scope ? (
          <span className="flex flex-none items-center gap-0.5 pt-1 pl-5">
            <Badge variant="outline">{scope.label}</Badge>
            <IconButton
              label="Search everything"
              onClick={() => useSearchDialog.getState().clearScope()}
            >
              <X />
            </IconButton>
          </span>
        ) : null}
        <CommandPaletteInput
          className={cn("misty-search-input pt-5 pr-14 pb-4", scope || acting ? "pl-2" : "pl-5")}
          placeholder={
            acting
              ? splitting
                ? "Pick where it opens"
                : "Search actions"
              : scope
                ? scope.placeholder
                : kind === "all"
                  ? "Search anything, or type an address"
                  : (searchKinds.find((item) => item.id === kind)?.placeholder ?? "Search")
          }
          value={acting ? actionText : raw}
          onValueChange={(value) => {
            if (acting) setActionText(value);
            else setRaw(value);
            setError("");
          }}
          onKeyDown={(event) => {
            if (scope && !raw && event.key === "Backspace") {
              event.preventDefault();
              useSearchDialog.getState().clearScope();
            }
          }}
          autoFocus
        />
      </div>
      <Separator />
      <CommandPaletteSplit
        preview={
          previewed ? (
            <Preview
              hit={previewed}
              text={acting ? "" : text}
              liveTab={liveTab}
              spaceId={space?.id ?? ""}
              onLeave={followLive}
            />
          ) : undefined
        }
      >
        <CommandPaletteList className="min-h-0 px-2 pt-1.5 pb-2">
          {acting ? (
            <CommandPaletteGroup>
              {actions.map((action) => (
                <CommandPaletteItem
                  key={action.id}
                  value={`action-${action.id}`}
                  onSelect={() => void doAction(action)}
                >
                  <Text bare tone="muted" className={markSlotClass}>
                    {action.mark}
                  </Text>
                  <OverflowFadeText className="min-w-0 flex-1">{action.label}</OverflowFadeText>
                  {action.keys ? (
                    <Text bare tone="muted" className="flex flex-none gap-0.5">
                      {action.keys.map((key) => (
                        <Kbd key={key} size="micro">
                          {key}
                        </Kbd>
                      ))}
                    </Text>
                  ) : null}
                </CommandPaletteItem>
              ))}
            </CommandPaletteGroup>
          ) : null}
          {acting ? null : !hits.length && !waiting && (typed || (!scope && !launching)) ? (
            <Text
              wrap
              as="div"
              size="meta"
              tone="muted"
              className="px-3 py-7 text-center leading-(--text-body--line-height)"
            >
              {typed ? `Nothing matches “${text}”` : "Nothing here yet"}
            </Text>
          ) : null}
          {acting
            ? null
            : groups.map(([heading, list]) => (
                <CommandPaletteGroup key={heading}>
                  {list.map((hit) => (
                    <CommandPaletteItem
                      key={hit.id}
                      value={hit.id}
                      className={cn("misty-search-item", running === hit.id && "opacity-60")}
                      twoLines={Boolean(hit.excerpt?.length)}
                      data-running={running === hit.id ? "true" : undefined}
                      onSelect={() => void run(hit)}
                    >
                      <Text
                        bare
                        tone="muted"
                        className={cn(markSlotClass, "[&>span]:text-control [&>span]:leading-none")}
                      >
                        {hit.icon}
                      </Text>
                      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                        <OverflowFadeText className="misty-search-title">
                          {typed ? <Marked parts={markParts(hit.title, text)} /> : hit.title}
                        </OverflowFadeText>
                        {hit.excerpt?.length ? (
                          <Text
                            size="caption"
                            tone="muted"
                            className="misty-search-excerpt leading-(--text-body--line-height)"
                          >
                            <Marked parts={hit.excerpt} />
                          </Text>
                        ) : null}
                      </span>
                      {hit.shortcutId ? (
                        <Text bare tone="muted" className="contents">
                          <ShortcutText
                            commandId={hit.shortcutId}
                            className="flex-none text-caption"
                          />
                        </Text>
                      ) : hit.detail || hit.updatedAt ? (
                        <span className="flex max-w-2/5 min-w-0 items-center gap-2">
                          {hit.detail ? (
                            <Text size="caption" tone="muted" className="min-w-0">
                              {hit.detail}
                            </Text>
                          ) : null}
                          {hit.updatedAt ? (
                            <Text size="caption" tone="muted" className="flex-none">
                              {shortAgo(hit.updatedAt, now)}
                            </Text>
                          ) : null}
                        </span>
                      ) : null}
                    </CommandPaletteItem>
                  ))}
                </CommandPaletteGroup>
              ))}
          {launching && !acting ? (
            <CommandPaletteGroup forceMount aria-label="Apps">
              {shelves.length > 1 ? (
                <SidewaysScroll
                  fade
                  arrows
                  role="group"
                  aria-label="Categories"
                  className="gap-2 px-2 py-2"
                >
                  {shelves.map((one) => (
                    <PlaceChip
                      key={one.id}
                      label={one.name}
                      pressed={one.id === picked}
                      className="shrink-0"
                      onClick={() => setShelf(one.id === picked ? undefined : one.id)}
                    />
                  ))}
                </SidewaysScroll>
              ) : null}
              <div className={cn(homeAppsClass, "px-1 pb-1")} role="group" aria-label="Apps">
                {shownPlaces.map((place) => (
                  <AppTile
                    key={place.id}
                    mark={<MistyAppLogo icon={place.icon} />}
                    label={place.label}
                    onClick={() => {
                      useSearchUses.getState().note(`place:${place.id}`);
                      close();
                      place.open();
                    }}
                  />
                ))}
                {shownApps.map((app) => (
                  <AppTile
                    key={app.id}
                    mark={
                      <AppLogoImage
                        src={app.logo || undefined}
                        name={app.name}
                        size="launcher"
                        render={app.render}
                      />
                    }
                    label={app.name}
                    onClick={() => {
                      useSearchUses.getState().note(`installed:${app.id}`);
                      close();
                      if (space) openRoute(appRoute(space.id, app.id));
                    }}
                  />
                ))}
                {space && picked !== "misty" ? (
                  <AddAppTile
                    label="Get apps"
                    onClick={() => {
                      close();
                      openTab(`${exploreRoute(space.id)}?tab=apps`);
                    }}
                  />
                ) : null}
              </div>
            </CommandPaletteGroup>
          ) : null}
          {waiting && !acting ? (
            <div className="flex flex-col gap-3.5 px-3 py-4" aria-hidden>
              {Array.from({ length: hits.length ? 2 : 4 }, (_, index) => (
                <Skeleton key={index} className={cn("h-3", index % 2 ? "w-[42%]" : "w-[60%]")} />
              ))}
            </div>
          ) : null}
        </CommandPaletteList>
      </CommandPaletteSplit>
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
      {acting ? (
        <CommandPaletteFoot end={<Keys label="Back" keys={["esc"]} />}>
          {splitting ? (
            <Keys label="Split" keys={["←", "→", "↑", "↓"]} />
          ) : (
            <Keys label="Run" keys={["↵"]} />
          )}
        </CommandPaletteFoot>
      ) : typed && current ? (
        <CommandPaletteFoot end={<Keys label="Actions" keys={["⇥"]} />}>
          <Keys label="Open" keys={["↵"]} />
          {current.openIn ? (
            <>
              <Keys label="New tab" keys={["⌘", "↵"]} />
              <Keys label="Split" keys={["⌥", "↵"]} />
            </>
          ) : null}
        </CommandPaletteFoot>
      ) : scope || query.kind ? (
        <CommandPaletteFoot />
      ) : (
        <CommandPaletteFoot>
          <Keys label="Agents" keys={["@"]} />
          {Object.keys(prefixes).map((key) => (
            <Keys key={key} label={prefixNames[key]} keys={[key]} />
          ))}
        </CommandPaletteFoot>
      )}
    </CommandPalette>
  );
}
