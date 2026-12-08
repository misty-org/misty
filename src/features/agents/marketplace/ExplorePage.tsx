import { ArrowDownAZ, HardDrive, LayoutGrid, Monitor, MonitorDown, RefreshCw, Shapes, UserRound } from "lucide-react";
import { useState } from "react";
import { useLocation } from "react-router-dom";
import {
  type CollectionSortDirection,
  CollectionFilterMenu,
  CollectionSortMenu,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  notify,
  PaneLoading,
  SearchField,
  StateMark,
  StoreIndex,
  StoreIndexGroup,
  StoreIndexRow,
} from "@misty/ui";
import { AppDetails, AppLogo, useAppCategories } from "./ExploreApps";
import { NoMatches } from "./NoMatches";
import { RefreshCatalogButton } from "./RefreshCatalogButton";
import { clearBackgroundUpdate, inBackground } from "./background_updates";
import { exploreApps, type ExploreCatalogApp, type ExploreInstalledApps } from "./explore_apps";
import { failureText, matching, sortedApps, type ExploreSort } from "./explore_index";
import { useAppUpdates, useDownloads } from "./explore_updates";
import { pageOf } from "./explore_view";
import { asksMore, updateAppNow } from "./update_actions";

export type { ExplorePage as MarketTab } from "./explore_view";

const sorts = [
  { value: "popular", label: "Recommended", icon: LayoutGrid },
  { value: "name", label: "Name", icon: ArrowDownAZ, directions: ["A to Z", "Z to A"] },
  { value: "maker", label: "Maker", icon: UserRound, directions: ["A to Z", "Z to A"] },
  { value: "size", label: "Size", icon: HardDrive, directions: ["Smallest first", "Largest first"] },
] as const;

type Show = "all" | "here" | "missing";

interface Group {
  id: string;
  title: string;
  apps: ExploreCatalogApp[];
  updateAll?: () => void;
}

async function updateApp(apps: ExploreInstalledApps, app: ExploreCatalogApp) {
  const key = `app:${app.id}`;
  clearBackgroundUpdate(key);
  const outcome = await inBackground(key, () => updateAppNow(apps, app));
  if (!outcome) return;
  if (outcome.ok) notify({ message: `${app.name} is up to date.` });
  else
    notify({
      message: failureText(outcome.reason, `${app.name} couldn't be updated.`),
      tone: "error",
    });
}

function rowMark(apps: ExploreInstalledApps, app: ExploreCatalogApp) {
  if (apps.downloadOf(app.id)) return <StateMark kind="working" label="Downloading" />;
  const here = apps.versionOf(app.id);
  if (here !== undefined && here !== app.version)
    return <StateMark kind="results" label="Update ready" />;
  return undefined;
}

export function ExplorePage({ spaceId }: { spaceId: string }) {
  const location = useLocation();
  const params = new URLSearchParams(location.search);
  const linkedApp = params.get("app");
  const linkedTab = params.get("tab");
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const updates = useAppUpdates(spaceId).rows;
  const downloads = useDownloads(spaceId).apps;
  const groupsByCategory = useAppCategories(sortedApps(apps.listed, "popular"));

  const [query, setQuery] = useState(() => params.get("q") ?? "");
  const [sort, setSort] = useState<ExploreSort>("popular");
  const [direction, setDirection] = useState<CollectionSortDirection>("asc");
  const [show, setShow] = useState<Show>(() => (pageOf(linkedTab) === "mine" ? "here" : "all"));
  const [picks, setPicks] = useState<string[]>([]);
  const mine = show === "here";
  const setMine = (on: boolean) => setShow(on ? "here" : "all");
  const [picked, setPicked] = useState<string | null>(linkedApp);
  const [link, setLink] = useState({ app: linkedApp, tab: linkedTab });
  if (link.app !== linkedApp || link.tab !== linkedTab) {
    setLink({ app: linkedApp, tab: linkedTab });
    if (linkedApp) setPicked(linkedApp);
    if (linkedTab !== link.tab) setShow(pageOf(linkedTab) === "mine" ? "here" : "all");
  }

  const inCategories = new Set(
    groupsByCategory.filter((group) => picks.includes(group.id)).flatMap((group) => group.apps),
  );
  const find = (list: readonly ExploreCatalogApp[]) =>
    matching(
      list.filter(
        (app) =>
          (!picks.length || inCategories.has(app)) &&
          (show !== "missing" || apps.versionOf(app.id) === undefined),
      ),
      query,
      (app) => [app.name, app.description, app.maker],
    );
  const order = (list: readonly ExploreCatalogApp[]) => sortedApps(list, sort, direction);
  const downloading = new Set(downloads.map((app) => app.id));
  const updating = updates.map(({ app }) => app).filter((app) => !downloading.has(app.id));
  const updatingIds = new Set(updating.map((app) => app.id));

  let groups: Group[];
  if (mine) {
    const ready = find(updating);
    const quick = ready.filter((app) => !asksMore(apps, app));
    groups = [
      { id: "downloading", title: "Downloading", apps: find(downloads) },
      {
        id: "updates",
        title: "Updates",
        apps: ready,
        updateAll:
          quick.length > 1 ? () => quick.forEach((app) => void updateApp(apps, app)) : undefined,
      },
      {
        id: "here",
        title: "On this computer",
        apps: order(
          find(
            apps.listed.filter(
              (app) =>
                apps.versionOf(app.id) !== undefined &&
                !downloading.has(app.id) &&
                !updatingIds.has(app.id),
            ),
          ),
        ),
      },
    ];
  } else {
    groups = groupsByCategory.map((group) => ({
      id: group.id,
      title: group.name,
      apps: order(find(group.apps)),
    }));
  }
  groups = groups.filter((group) => group.apps.length);
  const shown = groups.flatMap((group) => group.apps);
  const current = shown.find((app) => app.id === picked) ?? shown[0];

  const toolbar = (
    <FramedBar
      start={
        <>
          <SearchField
            aria-label={mine ? "Search what's on this computer" : "Search apps"}
            placeholder={mine ? "Search what's on this computer" : "Search apps"}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
          />
          <CollectionSortMenu
            value={sort}
            options={sorts}
            onChange={(next) => {
              setSort(next);
              setDirection("asc");
            }}
            direction={direction}
            onDirectionChange={setDirection}
          />
          <CollectionFilterMenu
            label="Filter apps"
            active={show !== "all" || picks.length > 0}
            onReset={() => {
              setShow("all");
              setPicks([]);
            }}
            groups={[
              {
                label: "Show",
                icon: Monitor,
                value: show,
                defaultValue: "all",
                options: [
                  { value: "all", label: "All apps", icon: LayoutGrid },
                  { value: "here", label: "On this computer", icon: Monitor },
                  { value: "missing", label: "Not on this computer", icon: MonitorDown },
                ],
                onChange: (value) => setShow(value as Show),
              },
              {
                label: "Category",
                icon: Shapes,
                value: "",
                options: groupsByCategory.map((group) => ({ value: group.id, label: group.name })),
                onChange: () => undefined,
                picked: picks,
                onToggle: (value, on) =>
                  setPicks((now) => (on ? [...now, value] : now.filter((one) => one !== value))),
              },
            ]}
          />
        </>
      }
    >
      <RefreshCatalogButton onRefreshed={apps.reload} />
    </FramedBar>
  );

  if (apps.error)
    return (
      <FramedPage autoSaveId="explore" toolbar={toolbar}>
        <ErrorState
          title="Apps couldn't load"
          line={apps.error}
          action={{ label: "Try again", icon: RefreshCw, variant: "secondary", onClick: apps.reload }}
        />
      </FramedPage>
    );
  if (!apps.loaded)
    return (
      <FramedPage autoSaveId="explore" toolbar={toolbar}>
        <PaneLoading label="Loading apps" />
      </FramedPage>
    );

  let work;
  if (current) work = <AppDetails key={current.id} apps={apps} app={current} />;
  else if (query.trim()) work = <NoMatches query={query} />;
  else if (mine)
    work = (
      <EmptyState
        title="Get your first app"
        action={{ label: "Browse apps", onClick: () => setMine(false) }}
      />
    );
  else work = <EmptyState title="No apps yet" />;

  return (
    <FramedPage
      autoSaveId="explore"
      toolbar={toolbar}
      start={
        shown.length
          ? {
              id: "apps",
              label: "Resize the apps",
              width: 360,
              minWidth: 270,
              maxWidth: 540,
              keep: true,
              content: (
                <StoreIndex label={mine ? "On this computer" : "Apps"}>
                  {groups.map((group) => (
                    <StoreIndexGroup
                      key={group.id}
                      title={group.title}
                      count={group.apps.length}
                      action={
                        group.updateAll
                          ? { label: "Update all", onSelect: group.updateAll }
                          : undefined
                      }
                    >
                      {group.apps.map((app) => (
                        <StoreIndexRow
                          key={app.id}
                          logo={<AppLogo app={app} />}
                          title={app.name}
                          line={app.description ?? `By ${app.maker}`}
                          end={rowMark(apps, app)}
                          selected={app.id === current?.id}
                          onSelect={() => setPicked(app.id)}
                        />
                      ))}
                    </StoreIndexGroup>
                  ))}
                </StoreIndex>
              ),
            }
          : null
      }
    >
      {work}
    </FramedPage>
  );
}
