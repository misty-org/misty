import { useId } from "react";
import { ArrowDown, ArrowUp, ArrowUpToLine, MoreHorizontal, Square, X } from "lucide-react";
import {
  Button,
  ComposerStatusRow,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuTrigger,
  notify,
  usePointerReorder,
} from "@misty-ui/desktop";
import {
  memberOf,
  orderAfterMove,
  type SharedTurn,
  type SharedWorkspace,
} from "@misty/work/spaces/sharedWorkspaces";
import { errorText } from "@/shared/lib/format";
import { SharedFace } from "./SharedFaces";
import { sharedWorkspacesAPI } from "./sharedApi";
import { useSpacePeople } from "./sharedPeople";
import { keepQueueOrder, loadSharedQueue } from "./sharedStore";

const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();

function MoveMenu({ at, count, onMove }: { at: number; count: number; onMove(to: number): void }) {
  if (count < 2) return null;
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={MoreHorizontal} label="Queued message actions" />
      <DropdownMenuContent side="top" align="end">
        {at > 1 ? (
          <MenuItem icon={ArrowUpToLine} label="Move to front" onSelect={() => onMove(0)} />
        ) : null}
        {at > 0 ? (
          <MenuItem icon={ArrowUp} label="Move up" onSelect={() => onMove(at - 1)} />
        ) : null}
        {at < count - 1 ? (
          <MenuItem icon={ArrowDown} label="Move down" onSelect={() => onMove(at + 1)} />
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * What runs now and what runs next, from every chat of the workspace. Anyone who finished joining can put it in
 * another order, by dragging or from a menu, and stop or take out any message.
 */
export function SharedQueue({
  workspace,
  queue,
  userId,
  deviceId,
  waitingForMe,
  chatId,
  onShowChat,
}: {
  workspace: SharedWorkspace;
  queue: readonly SharedTurn[];
  userId: string;
  /** This computer. */
  deviceId: string | null;
  /** The running agent asked something that only this person can answer. */
  waitingForMe: boolean;
  /** The chat that is open. */
  chatId: string | undefined;
  onShowChat(chatId: string): void;
}) {
  const { nameOf } = useSpacePeople(workspace.space_id);
  const mayChange = Boolean(memberOf(workspace, userId)?.ready) && !workspace.archived_at;
  const running = queue.filter((turn) => turn.state === "running");
  const waiting = queue.filter((turn) => turn.state === "queued");
  const ids = waiting.map((turn) => turn.id);

  const arrange = (order: string[]) => {
    if (order.join() === ids.join()) return;
    keepQueueOrder(workspace.id, order);
    void sharedWorkspacesAPI
      .order(workspace.space_id, workspace.id, order)
      .catch((error: unknown) => {
        notify({ tone: "error", message: errorText(error) });
        void loadSharedQueue(workspace.space_id, workspace.id);
      });
  };
  const moveTo = (id: string, to: number) => {
    const target = ids[to];
    if (target) arrange(orderAfterMove(queue, id, target, to > ids.indexOf(id)));
  };
  const cancel = (turn: SharedTurn) =>
    void sharedWorkspacesAPI
      .cancel(workspace.space_id, workspace.id, turn.id)
      .then(() => loadSharedQueue(workspace.space_id, workspace.id))
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }));

  const reorder = usePointerReorder({
    scope: useId(),
    axis: "y",
    getDrag: (id) => {
      const turn = mayChange ? waiting.find((item) => item.id === id) : undefined;
      return turn ? { id, label: oneLine(turn.text) } : null;
    },
    onDrop: (drag, target, after) => arrange(orderAfterMove(queue, drag.id, target, after)),
    onKeyboardMove: (id, direction) => mayChange && moveTo(id, ids.indexOf(id) + direction),
  });
  if (!queue.length) return null;

  const face = (turn: SharedTurn) => (
    <SharedFace spaceId={workspace.space_id} userId={turn.user_id} size="glyph" />
  );
  const placeOf = (turn: SharedTurn) => {
    const computer = memberOf(workspace, turn.user_id)?.device_name;
    if (turn.user_id === userId) {
      const there = turn.device_id !== deviceId && computer ? ` on your ${computer}` : "";
      return waitingForMe ? `Waiting for you${there}` : `Running for you${there}`;
    }
    return computer
      ? `Running on ${nameOf(turn.user_id)}’s ${computer}`
      : `Running for ${nameOf(turn.user_id)}`;
  };
  return (
    <div className="flex max-h-40 min-w-0 flex-col gap-0.5 overflow-y-auto overscroll-contain">
      {running.map((turn) => (
        <ComposerStatusRow
          key={turn.id}
          face={face(turn)}
          label={placeOf(turn)}
          actions={
            <>
              {turn.chat_id === chatId ? null : (
                <Button size="sm" variant="quiet" onClick={() => onShowChat(turn.chat_id)}>
                  Show chat
                </Button>
              )}
              {mayChange ? (
                <IconButton label="Stop run" onClick={() => cancel(turn)}>
                  <Square />
                </IconButton>
              ) : null}
            </>
          }
        >
          {oneLine(turn.text)}
        </ComposerStatusRow>
      ))}
      <div {...reorder} role="list" aria-label="Queued messages" className="flex flex-col gap-0.5">
        {waiting.map((turn, index) => (
          <div
            key={turn.id}
            role="listitem"
            aria-posinset={index + 1}
            aria-setsize={waiting.length}
            data-reorder-item={turn.id}
            data-reorder-handle={mayChange ? "" : undefined}
            className="shrink-0"
          >
            <ComposerStatusRow
              face={face(turn)}
              label={turn.user_id === userId ? "You" : nameOf(turn.user_id)}
              actions={
                mayChange ? (
                  <>
                    <MoveMenu
                      at={index}
                      count={waiting.length}
                      onMove={(to) => moveTo(turn.id, to)}
                    />
                    <IconButton label="Take out of the queue" onClick={() => cancel(turn)}>
                      <X />
                    </IconButton>
                  </>
                ) : undefined
              }
            >
              {oneLine(turn.text)}
            </ComposerStatusRow>
          </div>
        ))}
      </div>
    </div>
  );
}
