import { DiffFileList, DiffView, ListRow, type DiffComment, type DiffLineRef } from "@misty/ui";
import { filesLine, type LiveFile, type PresenceLine } from "./project_branch_types";

export function WorkingNow(props: {
  presence: PresenceLine[];
  nameOf(id: string): string;
  onPick(branch: string): void;
}) {
  if (!props.presence.length) return null;
  return (
    <ul aria-label="Working now" className="grid gap-0.5 px-2 pt-2">
      {props.presence.map((line) => (
        <li key={`${line.user_id}/${line.branch}`}>
          <ListRow
            label={`${props.nameOf(line.user_id)} on ${line.branch}`}
            description={line.files.length ? filesLine(line.files) : undefined}
            state={{ kind: "working", label: "Working" }}
            onOpen={() => props.onPick(line.branch)}
          />
        </li>
      ))}
    </ul>
  );
}

export function LiveChanges(props: {
  projectId: string;
  live: LiveFile[];
  openFile: string | undefined;
  onOpenFile(path: string): void;
  commentsFor(path: string): DiffComment[];
  commentOn(path: string): (at: DiffLineRef, text: string) => void;
}) {
  const { projectId, live } = props;
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="grid gap-4 p-4">
        <DiffFileList
          label="Changed files, live"
          files={live.map((item) => ({
            path: item.path,
            conflict: item.conflicts.length > 0,
          }))}
          selected={props.openFile}
          onSelect={(path) => {
            props.onOpenFile(path);
            document
              .getElementById(`live-${projectId}-${path}`)
              ?.scrollIntoView({ block: "start" });
          }}
        />
        {live.map((item) => (
          <div key={item.path} id={`live-${projectId}-${item.path}`}>
            <DiffView
              input={{ path: item.path, before: item.before, after: item.after }}
              comments={props.commentsFor(item.path)}
              onComment={props.commentOn(item.path)}
              conflicts={item.conflicts.flatMap((conflict) =>
                conflict.lines.map((line) => ({
                  at: { side: "new" as const, line },
                  label: `${conflict.branch} changes this line too`,
                })),
              )}
            />
          </div>
        ))}
      </div>
    </div>
  );
}
