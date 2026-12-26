import { Layers, ListFilter, PanelRight, Search } from "lucide-react";
import { Button, ChoiceGroup, FramedBar, IconButton, MenuTrigger, SidewaysScroll } from "@misty/ui";
import { viewListsFinished } from "@misty/work/tasks/task_display";
import { filterCount } from "@misty/work/tasks/task_view";
import { TaskDisplayMenu } from "./TaskDisplayMenu";
import { TaskFilterMenu, type TaskFilterProps } from "./TaskFilterMenu";
import { failed } from "./task_errors";
import type { TasksPageState } from "./use_tasks_page_state";

export interface ViewBarProps {
  s: TasksPageState;
  filtering: TaskFilterProps;
  onSearch(words?: string): void;
}

/** What narrows and arranges the open list. */
export function TaskViewTools({ s, filtering, onSearch }: ViewBarProps) {
  const { list } = s;
  // The calendar has a search and a side panel of its own.
  const ownTools = s.scope.kind === "calendar";
  return (
    <>
      {list.unpublished ? (
        <>
          <Button variant="quiet" onClick={list.putBack}>
            Reset
          </Button>
          {list.saved?.can_manage ? (
            <Button
              variant="secondary"
              onClick={() => void list.publish().catch(failed("The view couldn't be updated."))}
            >
              Update for everyone
            </Button>
          ) : null}
        </>
      ) : null}
      {ownTools ? null : (
        <IconButton label="Search this list" shortcut="⌘F" onClick={() => onSearch()}>
          <Search />
        </IconButton>
      )}
      <TaskFilterMenu
        {...filtering}
        align="end"
        open={s.filterOpen}
        onOpenChange={s.setFilterOpen}
        onSearch={onSearch}
        trigger={
          <MenuTrigger
            kind="popover"
            iconOnly
            icon={ListFilter}
            label="Filter"
            shortcut="F"
            variant={filterCount(s.filter) ? "secondary" : undefined}
          />
        }
      />
      {ownTools ? null : (
        <>
          <TaskDisplayMenu s={s} finished={viewListsFinished(s.view.id)} />
          <IconButton
            variant={s.breakdown ? "secondary" : undefined}
            label={s.breakdown ? "Close breakdown" : "Breakdown"}
            shortcut="⌘I"
            aria-pressed={s.breakdown}
            onClick={() => s.setBreakdown(!s.breakdown)}
          >
            <PanelRight />
          </IconButton>
        </>
      )}
    </>
  );
}

/** The open place's tabs, and what narrows and arranges the open one. */
export function TaskViewBar({ tools = true, ...props }: ViewBarProps & { tools?: boolean }) {
  const { s } = props;
  const { list } = s;
  const pick = (id: string) => {
    s.setPageId(null);
    s.setPicked([]);
    s.setAddingTo(null);
    list.openTab(id);
  };
  return (
    <FramedBar
      size="tools"
      start={
        <SidewaysScroll fade className="gap-1">
          {list.tabs.length > 1 ? (
            <ChoiceGroup
              label="Views"
              value={list.tab.id}
              onChange={pick}
              options={list.tabs.map(({ id, name }) => ({ value: id, label: name }))}
            />
          ) : null}
          {s.listing && s.scope.kind !== "mine" && s.scope.kind !== "triage" ? (
            <IconButton label="New view" onClick={s.startView}>
              <Layers />
            </IconButton>
          ) : null}
        </SidewaysScroll>
      }
    >
      {tools ? <TaskViewTools {...props} /> : null}
    </FramedBar>
  );
}
