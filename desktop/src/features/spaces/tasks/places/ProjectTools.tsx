import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  ChartGantt,
  Kanban,
  List,
  SlidersHorizontal,
} from "lucide-react";
import {
  Button,
  ChoiceGroup,
  CollectionFilterMenu,
  IconButton,
  OptionSelect,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverTrigger,
  RowGroupLabel,
  RowGroupStack,
  SettingsRow,
  Switch,
  TogglePills,
} from "@misty-ui/desktop";
import {
  defaultProjectLook,
  projectGroupingNames,
  projectLayoutNames,
  projectShownNames,
  projectSortNames,
  type ProjectGrouping,
  type ProjectLayout,
  type ProjectShown,
  type ProjectSortField,
  type ProjectSubject,
} from "@misty/work/tasks/projectLists";
import { failed } from "@/features/spaces/tasks/taskErrors";
import type { ProjectLookState } from "@/features/spaces/tasks/useProjectLook";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { projectSubjectOptions } from "@/features/spaces/tasks/WorkOptions";
import { projectFrom } from "./ProjectFacts";

const optionsOf = <Value extends string>(names: Record<Value, string>) =>
  (Object.keys(names) as Value[]).map((value) => ({ value, label: names[value] }));
const layoutIcons: Record<ProjectLayout, typeof List> = {
  list: List,
  board: Kanban,
  timeline: ChartGantt,
};
const subjects: readonly { subject: ProjectSubject; label: string }[] = [
  { subject: "status", label: "Status" },
  { subject: "priority", label: "Priority" },
  { subject: "health", label: "Health" },
  { subject: "lead", label: "Lead" },
  { subject: "member", label: "Members" },
  { subject: "team", label: "Team" },
];

/** What narrows and arranges a list of projects. */
export function ProjectTools({ s, state }: { s: TasksPageState; state: ProjectLookState }) {
  const { look, change, narrow } = state;
  const { sort } = look;
  const board = look.layout === "board";
  const narrowed = Object.values(look.only).some((values) => values.length);
  const from = projectFrom(s);
  const changed = JSON.stringify({ ...look, only: {} }) !== JSON.stringify(defaultProjectLook);
  return (
    <>
      {state.unpublished ? (
        <>
          <Button variant="quiet" onClick={state.reset}>
            Reset
          </Button>
          <Button
            variant="secondary"
            onClick={() => void state.publish().catch(failed("The view couldn't be updated."))}
          >
            Update for everyone
          </Button>
        </>
      ) : null}
      <CollectionFilterMenu
        label="Filter"
        shortcut="F"
        open={s.filterOpen}
        onOpenChange={s.setFilterOpen}
        active={narrowed}
        onReset={() => change({ only: {} })}
        groups={subjects
          .filter(({ subject }) => subject !== "team" || !s.team)
          .map(({ subject, label }) => {
            const picked = look.only[subject] ?? [];
            return {
              label,
              value: "",
              onChange: () => undefined,
              options: projectSubjectOptions(subject, from).map((option) => ({
                value: option.value,
                label: option.label,
                icon: option.icon,
              })),
              picked,
              onToggle: (value: string, on: boolean) =>
                narrow(subject, on ? [...picked, value] : picked.filter((item) => item !== value)),
            };
          })}
      />
      <Popover open={s.displayOpen} onOpenChange={s.setDisplayOpen}>
        <PopoverTrigger asChild>
          <IconButton label="Display" shortcut="⇧V" variant={changed ? "secondary" : undefined}>
            <SlidersHorizontal />
          </IconButton>
        </PopoverTrigger>
        <PopoverContent
          aria-label="Display"
          size="lg"
          align="end"
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            (event.currentTarget as HTMLElement).focus();
          }}
        >
          <PopoverBody>
            <RowGroupStack>
              <ChoiceGroup
                label="Layout"
                fill
                value={look.layout}
                onChange={(layout) => change({ layout })}
                options={optionsOf(projectLayoutNames).map((item) => ({
                  ...item,
                  icon: layoutIcons[item.value],
                }))}
              />
              <div className="grid min-w-0 gap-1">
                {look.layout === "timeline" ? null : (
                  <>
                    <SettingsRow compact label="Grouping">
                      <OptionSelect
                        aria-label="Grouping"
                        value={board && look.groupBy === "none" ? "status" : look.groupBy}
                        onValueChange={(groupBy) => change({ groupBy: groupBy as ProjectGrouping })}
                        options={optionsOf(projectGroupingNames).filter(
                          ({ value }) =>
                            !(board && value === "none") && !(s.team && value === "team"),
                        )}
                      />
                    </SettingsRow>
                    <SettingsRow compact label="Ordering">
                      <span className="flex shrink-0 items-center gap-1">
                        {sort.field === "manual" ? null : (
                          <IconButton
                            label={sort.descending ? "Highest first" : "Lowest first"}
                            onClick={() =>
                              change({ sort: { ...sort, descending: !sort.descending } })
                            }
                          >
                            {sort.descending ? <ArrowDownWideNarrow /> : <ArrowUpNarrowWide />}
                          </IconButton>
                        )}
                        <OptionSelect
                          aria-label="Ordering"
                          value={sort.field}
                          options={optionsOf(projectSortNames)}
                          onValueChange={(field) =>
                            change({
                              sort: {
                                field: field as ProjectSortField,
                                descending: field === "created" || field === "updated",
                              },
                            })
                          }
                        />
                      </span>
                    </SettingsRow>
                  </>
                )}
                <SettingsRow compact label="Show finished projects">
                  <Switch
                    checked={look.closed}
                    onCheckedChange={(closed) => change({ closed })}
                    aria-label="Show finished projects"
                  />
                </SettingsRow>
              </div>
              {look.layout === "timeline" ? null : (
                <section className="grid min-w-0 gap-1.5">
                  <RowGroupLabel title="Display properties" />
                  <TogglePills
                    bare
                    label="Display properties"
                    options={optionsOf(projectShownNames)}
                    selected={(Object.keys(projectShownNames) as ProjectShown[]).filter(
                      (fact) => !look.hidden.includes(fact),
                    )}
                    onToggle={(fact, on) =>
                      change({
                        hidden: on
                          ? look.hidden.filter((item) => item !== fact)
                          : [...look.hidden, fact as ProjectShown],
                      })
                    }
                  />
                </section>
              )}
            </RowGroupStack>
          </PopoverBody>
          {changed ? (
            <PopoverActions>
              <Button
                variant="quiet"
                size="sm"
                onClick={() => change({ ...defaultProjectLook, only: look.only })}
              >
                Reset
              </Button>
            </PopoverActions>
          ) : null}
        </PopoverContent>
      </Popover>
    </>
  );
}
