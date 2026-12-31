import { useMemo, useState } from "react";
import { EmptyState, ErrorState, ListRow, RowGroupSection, SearchField } from "@misty-ui/desktop";
import {
  kindGroups,
  kindTitles,
  useBlockKinds,
} from "@/desktop/shell/DesktopLayout/workflows/BlockKinds";
import { blockDrag } from "@/desktop/shell/DesktopLayout/workflows/WorkflowCanvas";
import { useEditor, useEditorState } from "@/desktop/shell/DesktopLayout/workflows/workflowEditor";
import { addAfter } from "@/desktop/shell/DesktopLayout/workflows/workflowGraph";

/** Every block there is. A click puts one after the block that is selected, a drag anywhere. */
export function ToolbarTab() {
  const editor = useEditor();
  const locked = useEditorState((state) => Boolean(state.workflow?.locked));
  const { kinds: all, problem, reload } = useBlockKinds();
  const [search, setSearch] = useState("");
  const groups = useMemo(() => {
    const word = search.trim().toLowerCase();
    const fits = (each: { name: string; description: string }) =>
      !word ||
      each.name.toLowerCase().includes(word) ||
      (word.length > 2 && each.description.toLowerCase().includes(word));
    const kinds = all.filter(fits);
    return kindGroups
      .map((group) => ({ group, kinds: kinds.filter((kind) => kind.group === group) }))
      .filter(({ kinds: found }) => found.length);
  }, [search, all]);

  const add = (type: string, name: string) =>
    editor.change((workflow) => {
      const made = addAfter(workflow, { type, name }, editor.store.getState().selected.at(-1));
      requestAnimationFrame(() => editor.select([made.id]));
      return made.workflow;
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="px-3 pt-3 pb-1">
        <SearchField
          wide
          aria-label="Search blocks"
          placeholder="Search blocks"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      </div>
      <div className="misty-scrollbar-rounded min-h-0 flex-1 overflow-y-auto px-1.5 pb-3">
        {groups.map(({ group, kinds }) => (
          <RowGroupSection key={group} title={kindTitles[group]}>
            {kinds.map((kind) => (
              <div
                key={kind.type}
                draggable={!locked}
                onDragStart={(event) => {
                  event.dataTransfer.setData(
                    blockDrag,
                    JSON.stringify({ type: kind.type, name: kind.name }),
                  );
                  event.dataTransfer.effectAllowed = "copy";
                }}
              >
                <ListRow
                  leading={kind.icon}
                  label={kind.name}
                  description={kind.description}
                  onOpen={locked ? undefined : () => add(kind.type, kind.name)}
                />
              </div>
            ))}
          </RowGroupSection>
        ))}
        {problem ? (
          <ErrorState
            inline
            title="Integrations couldn’t load"
            line={problem}
            explain
            action={{ label: "Try again", onClick: reload }}
          />
        ) : !groups.length ? (
          <EmptyState inline title="No blocks match" />
        ) : null}
      </div>
    </div>
  );
}
