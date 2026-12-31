import type { ReactNode } from "react";
import { Button, Surface, Text } from "@misty-ui/desktop";
import { stopWords, type SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";

/** One quiet card over the composer or in its place: what is so, and what to do about it. */
function Bar({ children, end }: { children: ReactNode; end?: ReactNode }) {
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      className="flex min-w-0 items-center justify-between gap-3 px-3 py-2"
    >
      <div className="grid min-w-0 gap-0.5">{children}</div>
      {end ? <div className="flex shrink-0 items-center gap-2">{end}</div> : null}
    </Surface>
  );
}

/** Stands where a message is written while this person can only read. */
export function ReadOnlyBar({
  line,
  action,
}: {
  line: string;
  action?: { label: string; onClick(): void };
}) {
  return (
    <Bar end={action ? <Button onClick={action.onClick}>{action.label}</Button> : null}>
      <Text size="control" tone="muted" wrap>
        {line}
      </Text>
    </Bar>
  );
}

/** Says why the queue stands still. Nothing runs until someone looks and carries on. */
export function StoppedBar({
  workspace,
  who,
  onShowChanges,
  onCarryOn,
}: {
  workspace: SharedWorkspace;
  /** Whose turn it was, and on which computer. */
  who: string;
  /** Only on the computer where the files are. */
  onShowChanges?: () => void;
  /** Left out for someone who hasn't finished joining. */
  onCarryOn?: () => void;
}) {
  const { title, line, detail } = stopWords(workspace.stop_reason);
  return (
    <Bar
      end={
        <>
          {onShowChanges ? <Button onClick={onShowChanges}>Show changes</Button> : null}
          {onCarryOn ? (
            <Button variant="primary" onClick={onCarryOn}>
              Carry on
            </Button>
          ) : null}
        </>
      }
    >
      <Text size="control" weight="medium" wrap>
        {who ? `${title}. ${who}` : title}
      </Text>
      {detail ? (
        <Text size="meta" wrap>
          {detail}
        </Text>
      ) : null}
      <Text size="meta" tone="muted" wrap>
        {line}
      </Text>
    </Bar>
  );
}
