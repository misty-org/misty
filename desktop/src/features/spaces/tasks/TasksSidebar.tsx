import {
  Box,
  CircleUserRound,
  Ellipsis,
  GitPullRequest,
  House,
  Inbox,
  Layers,
  ListTodo,
  PanelLeft,
  Search,
  SquarePen,
  Tag,
  Users,
  type LucideIcon,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FramedBar,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavRow,
  NavRowLabel,
  OverflowFadeText,
  RowTools,
  Text,
} from "@misty-ui/desktop";
import { SidebarMigrationCard } from "@features/account/migrations";
import { spaceNavigationName } from "@features/spaces";
import { chatSectionClass, sidebarMarkSlotClass } from "@features/spaces/sidebar";
import { inboxUnread } from "@misty/core/tasks/inboxWords";
import { SidebarFavorites } from "./TasksFavorites";
import { PlaceRow, PlaceSection } from "./TasksSidebarRow";
import { SidebarTeams } from "./TasksSidebarTeams";
import { optionalPlaces, sidebarPlaces, tasksSidebar } from "./tasksSidebarHelpers";
import { placeShortcut, type OwnPlace, type SpacePlace } from "./taskScope";
import type { TaskPageActions } from "./useTaskPageActions";
import type { TasksPageState } from "./useTasksPageState";

const ownPlaces: readonly { kind: OwnPlace; Icon: LucideIcon }[] = [
  { kind: "inbox", Icon: Inbox },
  { kind: "mine", Icon: CircleUserRound },
  { kind: "reviews", Icon: GitPullRequest },
];
export const placeNames: Record<OwnPlace | SpacePlace, string> = {
  inbox: "Inbox",
  mine: "My tasks",
  reviews: "Reviews",
  home: "Home",
  projects: "Projects",
  views: "Views",
  all: "All tasks",
  teams: "Teams",
  labels: "Labels",
};
const placeIcons: Record<SpacePlace, LucideIcon> = {
  home: House,
  projects: Box,
  views: Layers,
  all: ListTodo,
  teams: Users,
  labels: Tag,
};

/** The Space's places that don't stand in the sidebar, and which ones do. */
function MorePlaces({ s, shown }: { s: TasksPageState; shown: readonly SpacePlace[] }) {
  const rest = optionalPlaces.filter((place) => !shown.includes(place));
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <NavRow compact className="gap-(--ui-row-gap)">
          <span className={sidebarMarkSlotClass}>
            <Ellipsis aria-hidden="true" />
          </span>
          <NavRowLabel className="flex-1">More</NavRowLabel>
        </NavRow>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        {rest.map((place) => (
          <MenuItem
            key={place}
            icon={placeIcons[place]}
            label={placeNames[place]}
            onSelect={() => s.go({ kind: place })}
          />
        ))}
        {rest.length ? <MenuSeparator /> : null}
        <MenuSubmenu label="Show in the sidebar">
          {optionalPlaces.map((place) => (
            <MenuCheckItem
              key={place}
              icon={placeIcons[place]}
              label={placeNames[place]}
              checked={shown.includes(place)}
              onSelect={() => sidebarPlaces.show(s.place, place, !shown.includes(place))}
            />
          ))}
        </MenuSubmenu>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function SpacePlaces({ s }: { s: TasksPageState }) {
  const shown = sidebarPlaces.useShown(s.place);
  const { scope, list } = s;
  // A place that was opened from More stands with the others while the page is there.
  const here = optionalPlaces.find((place) => place === scope.kind);
  // A project or a view with a star is marked there instead.
  const starred =
    "id" in scope && s.work.favorites.some((favorite) => favorite.target_id === scope.id);
  const leads = (place: SpacePlace) => scope.kind === place || (!starred && leadsTo(place));
  const leadsTo = (place: SpacePlace) =>
    (place === "projects" && scope.kind === "project") ||
    (place === "views" && scope.kind === "view" && !list.view?.team_id);
  return (
    <PlaceSection part="space" name="Space">
      {optionalPlaces
        .filter((place) => shown.includes(place) || place === here)
        .map((place) => (
          <PlaceRow
            key={place}
            icon={placeIcons[place]}
            label={placeNames[place]}
            shortcut={placeShortcut(place)}
            current={leads(place)}
            onClick={() => s.go({ kind: place })}
          />
        ))}
      <MorePlaces s={s} shown={shown} />
    </PlaceSection>
  );
}

/** Compact section heading for Tasks matching Agents' Projects header. */
export function TasksSidebarSectionBar({ s }: { s: TasksPageState }) {
  return (
    <div className="mx-2 flex h-(--ui-heading-height) shrink-0 items-center justify-between gap-1 px-(--ui-row-inset)">
      <Text as="h2" bare size="caption" tone="muted" weight="medium" className="opacity-70">
        Tasks
      </Text>
      <div className="flex items-center opacity-70">
        <RowTools reveal="always">
          <IconButton label="Search" shortcut="/" onClick={() => s.setFinding(true)}>
            <Search />
          </IconButton>
          {s.mayAdd ? (
            <IconButton label="New task" shortcut="C" onClick={() => s.startTask()}>
              <SquarePen />
            </IconButton>
          ) : null}
        </RowTools>
      </div>
    </div>
  );
}

/** The top of the page's sidebar: the Space, a search and a new task. */
export function TasksSidebarBar({
  s,
  hideCollapse = false,
}: {
  s: TasksPageState;
  hideCollapse?: boolean;
}) {
  return (
    <FramedBar
      aria-label="Current Space"
      size="main"
      className="px-2"
      data-misty-window-drag-block="true"
      start={
        <Text weight="semibold" size="control" className="min-w-0 pl-(--ui-icon-inset)">
          <OverflowFadeText>{spaceNavigationName(s.space)}</OverflowFadeText>
        </Text>
      }
    >
      <div className="flex items-center">
        <IconButton label="Search" shortcut="/" onClick={() => s.setFinding(true)}>
          <Search />
        </IconButton>
        {s.mayAdd ? (
          <IconButton label="New task" shortcut="C" onClick={() => s.startTask()}>
            <SquarePen />
          </IconButton>
        ) : null}
        {!hideCollapse ? (
          <IconButton label="Hide sidebar" shortcut="[" onClick={tasksSidebar.toggle}>
            <PanelLeft />
          </IconButton>
        ) : null}
      </div>
    </FramedBar>
  );
}

/** Every place on the page: the person's own, their favorites, the Space's, then their teams'. */
export function TasksSidebar({
  s,
  a,
  reviews,
  flush = false,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  /** Whether there are repositories whose pull requests can be listed. */
  reviews: boolean;
  /** Removes top padding when placed directly under `TasksSidebarSectionBar`. */
  flush?: boolean;
}) {
  const unread = inboxUnread(s.work.inbox);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <nav
        aria-label="Tasks"
        className={
          flush
            ? "flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto px-2 pb-2 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
            : "flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto px-2 pt-2 pb-2 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        }
      >
        <div className={chatSectionClass}>
          {ownPlaces
            .filter(({ kind }) => kind !== "reviews" || reviews)
            .map(({ kind, Icon }) => (
              <PlaceRow
                key={kind}
                icon={Icon}
                label={placeNames[kind]}
                shortcut={placeShortcut(kind)}
                current={s.scope.kind === kind}
                count={kind === "inbox" ? unread : 0}
                countLabel="unread"
                bright={kind === "inbox" && unread > 0}
                onClick={() => s.go({ kind })}
              />
            ))}
        </div>
        <SidebarFavorites s={s} a={a} />
        <SpacePlaces s={s} />
        <SidebarTeams s={s} />
      </nav>
      <SidebarMigrationCard surface="tasks" />
    </div>
  );
}
