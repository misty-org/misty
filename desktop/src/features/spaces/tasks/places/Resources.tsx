import { useState } from "react";
import { Copy, Globe, Plus, Trash2 } from "lucide-react";
import { ListRow, MenuItem, RowGroup, SectionHeading, Text } from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { linkHost } from "@misty/work/tasks/task_links";
import type { TaskResource } from "@misty/work/tasks/project_types";
import { AddLinkDialog } from "@/features/spaces/tasks/TaskLinks";
import { failed } from "@/features/spaces/tasks/task_errors";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";

/** The links pinned to a Space, a team or a project. */
export function Resources({
  s,
  a,
  of,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  /** Neither is the Space itself. */
  of: { team_id?: string; project_id?: string };
}) {
  const [adding, setAdding] = useState(false);
  const { place, work } = s;
  const reload = () => work.reload(["resources"]);
  const links = work.resources.filter(
    (item) =>
      (item.team_id || undefined) === of.team_id &&
      (item.project_id || undefined) === of.project_id,
  );
  const add = (url: string, title: string) =>
    tasksAPI.addTaskResource(place, { ...of, url, title }).then(reload);
  const remove = (link: TaskResource) =>
    void tasksAPI.removeTaskResource(place, link.id).then(() => {
      reload();
      a.did(`Removed ${link.title || linkHost(link.url)}`, () => add(link.url, link.title));
    }, failed("The link couldn't be removed."));
  return (
    <section aria-label="Links" className="grid min-w-0 gap-1">
      <SectionHeading
        kind="label"
        title="Links"
        action={{ label: "Add link", icon: Plus, onSelect: () => setAdding(true) }}
      />
      {links.length ? (
        <RowGroup>
          {links.map((link) => (
            <ListRow
              key={link.id}
              leading={Globe}
              label={link.title || linkHost(link.url)}
              description={link.title ? linkHost(link.url) : undefined}
              onOpen={() =>
                void openExternalLink(link.url).catch(failed("The link couldn't be opened."))
              }
              menu={
                <>
                  <MenuItem
                    icon={Copy}
                    label="Copy link"
                    onSelect={() => a.copy(link.url, "Link")}
                  />
                  <MenuItem icon={Trash2} label="Remove" onSelect={() => remove(link)} />
                </>
              }
            />
          ))}
        </RowGroup>
      ) : (
        <Text size="meta" tone="muted" className="px-0.5">
          Pin the docs, designs and boards people keep asking for.
        </Text>
      )}
      {adding ? <AddLinkDialog onAdd={add} onClose={() => setAdding(false)} /> : null}
    </section>
  );
}
