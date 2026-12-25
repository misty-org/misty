import { Fragment, type ReactNode } from "react";
import { EmptyState, SplitHandle, SplitPane, SplitPanes, Surface } from "@misty/ui";
import { MessagesSquare } from "lucide-react";
import { StablePaneLayout } from "@/features/app-windows";
import { DockedChat, DockedChats } from "@/features/agents/work_screens";

export interface ChatQuadrant {
  id: string;
  focused: boolean;
  onFocus(): void;
  content: ReactNode;
}

/** A quadrant that holds no chat yet. */
export function EmptyChatQuadrant({ onChoose }: { onChoose(): void }) {
  return (
    <div className="grid h-full min-h-0 place-items-center bg-pane">
      <EmptyState
        icon={MessagesSquare}
        title="No chat open here"
        action={{ label: "Choose a chat", onClick: onChoose }}
      />
    </div>
  );
}

/**
 * Where each chat goes as the chat area is split, by its place in the list: two stand side by
 * side, a third goes under the second, and four make a square, the same way the window's own
 * panes fall into a grid.
 */
function columnsOf<T>(items: readonly T[]): T[][] {
  const [first, second, third, fourth] = items;
  if (fourth !== undefined)
    return [
      [first!, third!],
      [second!, fourth],
    ];
  if (third !== undefined) return [[first!], [second!, third]];
  if (second !== undefined) return [[first!], [second]];
  return first === undefined ? [] : [[first]];
}

/**
 * A workspace's chat area split into up to four quadrants, each showing one chat, under the one
 * bar and beside the one Toolkit a single chat has. The quadrant last pressed has the focus: the
 * bar and the Toolkit are its chat's, and the others stand back until they are pressed. The seams
 * between quadrants drag, and a chat keeps its place on screen while the others come and go.
 */
export function ChatQuadrants({ quadrants }: { quadrants: readonly ChatQuadrant[] }) {
  const columns = columnsOf(quadrants);
  return (
    <DockedChats>
      <StablePaneLayout
        panes={quadrants.map((quadrant) => ({
          id: quadrant.id,
          content: (
            <DockedChat focused={quadrant.focused}>
              <Surface
                tone="page"
                dimmed={!quadrant.focused}
                data-chat-quadrant={quadrant.focused ? "focused" : "other"}
                // A press anywhere in a quadrant gives it the focus before the press lands.
                onPointerDownCapture={quadrant.focused ? undefined : quadrant.onFocus}
                onFocusCapture={quadrant.focused ? undefined : quadrant.onFocus}
                className="flex size-full min-h-0 min-w-0 flex-col overflow-hidden"
              >
                {quadrant.content}
              </Surface>
            </DockedChat>
          ),
        }))}
      >
        <SplitPanes
          direction="horizontal"
          className="h-full min-h-0 min-w-0 flex-1 overflow-hidden"
        >
          {columns.map((column, across) => (
            <Fragment key={across}>
              {across > 0 ? (
                <SplitHandle direction="horizontal" seam label="Resize the chats side by side" />
              ) : null}
              <SplitPane
                id={`column-${across}`}
                order={across}
                defaultSize={100 / columns.length}
                minSize={20}
                className="h-full min-h-0 min-w-0 overflow-hidden"
              >
                <SplitPanes direction="vertical" className="h-full min-h-0 min-w-0 overflow-hidden">
                  {column.map((quadrant, down) => (
                    <Fragment key={quadrant.id}>
                      {down > 0 ? (
                        <SplitHandle
                          direction="vertical"
                          seam
                          label="Resize the chats one over the other"
                        />
                      ) : null}
                      <SplitPane
                        id={quadrant.id}
                        order={down}
                        defaultSize={100 / column.length}
                        minSize={20}
                        className="min-h-0 min-w-0 overflow-hidden"
                      >
                        <div data-pane-layout-slot={quadrant.id} className="size-full" />
                      </SplitPane>
                    </Fragment>
                  ))}
                </SplitPanes>
              </SplitPane>
            </Fragment>
          ))}
        </SplitPanes>
      </StablePaneLayout>
    </DockedChats>
  );
}
