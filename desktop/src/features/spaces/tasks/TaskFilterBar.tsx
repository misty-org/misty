import { Plus } from "lucide-react";
import { Button, FramedBar, MenuTrigger, SearchField, SidewaysScroll } from "@misty-ui/desktop";
import { TaskFilterMenu, type TaskFilterProps } from "./TaskFilterMenu";
import { subjectIcon } from "./TaskIcons";
import { filterWords, operatorOf, operatorsFor, subjectName } from "@misty/core/tasks/taskFilters";
import { noFilter } from "@misty/core/tasks/taskView";

/** What the list is searched for and narrowed to, each part a sentence that opens to change it. */
export function TaskFilterBar({
  search,
  searching,
  onSearching,
  onSave,
  ...props
}: TaskFilterProps & {
  search: React.Ref<HTMLInputElement>;
  searching: boolean;
  onSearching(searching: boolean): void;
  /** Keeps the filter as a view of its own. A saved view keeps its filter already. */
  onSave?(): void;
}) {
  const { filter, from, onFilter } = props;
  const fields = from.fields ?? [];
  const clear = () => {
    onFilter(noFilter);
    onSearching(false);
  };
  return (
    <FramedBar
      size="tools"
      start={
        <>
          {searching || filter.query ? (
            <SearchField
              ref={search}
              framed
              containerClassName="w-full max-w-72"
              value={filter.query}
              onChange={(event) => onFilter({ ...filter, query: event.target.value })}
              onClear={() => {
                onFilter({ ...filter, query: "" });
                onSearching(false);
              }}
              onKeyDown={(event) => {
                if (event.key !== "Escape") return;
                event.preventDefault();
                event.stopPropagation();
                if (!filter.query) onSearching(false);
                event.currentTarget.blur();
              }}
              onBlur={() => {
                if (!filter.query) onSearching(false);
              }}
              placeholder="Search these tasks"
              aria-label="Search these tasks"
              maxLength={256}
            />
          ) : null}
          {filter.subjects.length ? (
            <SidewaysScroll fade role="group" aria-label="Filters" className="flex-1 gap-0.5">
              {filter.subjects.map((item) => {
                const name = subjectName(item.subject, fields);
                const matches = operatorsFor(item, fields).find(
                  (choice) => choice.value === operatorOf(item, fields),
                );
                return (
                  <TaskFilterMenu
                    key={item.subject}
                    {...props}
                    subject={item.subject}
                    trigger={
                      <MenuTrigger
                        kind="popover"
                        fit
                        icon={subjectIcon(item.subject, fields)}
                        label={`${name} filter`}
                        value={`${name} ${matches?.label} ${filterWords(item, from) || "something gone"}`}
                      />
                    }
                  />
                );
              })}
              <TaskFilterMenu
                {...props}
                trigger={<MenuTrigger kind="popover" iconOnly icon={Plus} label="Add a filter" />}
              />
            </SidewaysScroll>
          ) : null}
        </>
      }
    >
      {filter.query || filter.subjects.length ? (
        <>
          <Button variant="quiet" onClick={clear}>
            Clear
          </Button>
          {onSave ? (
            <Button variant="secondary" onClick={onSave}>
              Save as view
            </Button>
          ) : null}
        </>
      ) : null}
    </FramedBar>
  );
}
