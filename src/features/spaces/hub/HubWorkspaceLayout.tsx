import { Fragment, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Separator, SplitHandle, SplitPane, SplitPanes } from "@misty/ui";
import type { HubPaneItem, HubWorkspace } from "./hub_workspaces";

export function HubWorkspaceLayout({
  spaceId,
  activeWorkspace,
  renderPane,
}: {
  spaceId: string;
  activeWorkspace: HubWorkspace;
  renderPane: (pane: HubPaneItem) => ReactNode;
}) {
  const host = useRef<HTMLDivElement>(null);
  const [narrow, setNarrow] = useState(false);
  const panes = activeWorkspace.panes;
  useLayoutEffect(() => {
    const element = host.current;
    if (!element) return;
    const measure = () => {
      // A wide app window can contain a narrow split, or many short rows.
      const { width, height } = element.getBoundingClientRect();
      const rows = panes.length > 2 ? Math.max(2, Math.ceil((panes.length - 2) / 2)) : 1;
      if (width && height) setNarrow(width < 768 || height < rows * 150);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [panes.length]);
  const renderTiledLayout = () => {
    if (panes.length === 1) {
      return <div className="flex min-h-0 min-w-0 flex-1">{renderPane(panes[0]!)}</div>;
    }
    if (panes.length === 2) {
      return (
        <SplitPanes
          direction="horizontal"
          autoSaveId={`hub-ws-2-${spaceId}-${activeWorkspace.id}`}
          className="min-h-0 min-w-0 flex-1"
        >
          <SplitPane
            id={panes[0]!.key}
            order={1}
            defaultSize={55}
            minSize={20}
            className="flex min-h-0 min-w-0"
          >
            {renderPane(panes[0]!)}
          </SplitPane>
          <SplitHandle direction="horizontal" label="Resize panes" seam />
          <SplitPane
            id={panes[1]!.key}
            order={2}
            defaultSize={45}
            minSize={20}
            className="flex min-h-0 min-w-0"
          >
            {renderPane(panes[1]!)}
          </SplitPane>
        </SplitPanes>
      );
    }

    const leftPanes = panes.slice(0, 2);
    const rightPanes = panes.slice(2);
    const rightRows: HubPaneItem[][] = [];
    for (let i = 0; i < rightPanes.length; i += 2) {
      rightRows.push(rightPanes.slice(i, i + 2));
    }

    return (
      <SplitPanes
        direction="horizontal"
        autoSaveId={`hub-ws-outer-${spaceId}-${activeWorkspace.id}`}
        className="min-h-0 min-w-0 flex-1"
      >
        <SplitPane
          id="master"
          order={1}
          defaultSize={52}
          minSize={24}
          className="flex h-full min-h-0 min-w-0 flex-col"
        >
          <SplitPanes direction="vertical" className="min-h-0 min-w-0 flex-1">
            <SplitPane
              key={leftPanes[0]!.key}
              id={leftPanes[0]!.key}
              order={1}
              defaultSize={58}
              minSize={20}
              className="flex h-full min-h-0 min-w-0 flex-col"
            >
              {renderPane(leftPanes[0]!)}
            </SplitPane>
            <SplitHandle direction="vertical" label="Resize left panes" seam />
            <SplitPane
              key={leftPanes[1]!.key}
              id={leftPanes[1]!.key}
              order={2}
              defaultSize={42}
              minSize={18}
              className="flex h-full min-h-0 min-w-0 flex-col"
            >
              {renderPane(leftPanes[1]!)}
            </SplitPane>
          </SplitPanes>
        </SplitPane>

        <SplitHandle direction="horizontal" label="Resize columns" seam />

        <SplitPane
          id="slave"
          order={2}
          defaultSize={48}
          minSize={24}
          className="flex h-full min-h-0 min-w-0 flex-col"
        >
          {rightRows.length === 1 && rightRows[0]!.length === 1 ? (
            renderPane(rightRows[0]![0]!)
          ) : (
            <SplitPanes direction="vertical" className="min-h-0 min-w-0 flex-1">
              {rightRows.map((row, rowIdx) => (
                <div key={`row-${rowIdx}`} className="contents">
                  {rowIdx > 0 ? (
                    <SplitHandle direction="vertical" label="Resize right rows" seam />
                  ) : null}
                  <SplitPane
                    id={`row-${rowIdx}`}
                    order={rowIdx + 1}
                    defaultSize={Math.floor(100 / rightRows.length)}
                    minSize={16}
                    className="flex h-full min-h-0 min-w-0 flex-col"
                  >
                    {row.length === 1 ? (
                      renderPane(row[0]!)
                    ) : (
                      <SplitPanes direction="horizontal" className="min-h-0 min-w-0 flex-1">
                        <SplitPane
                          key={row[0]!.key}
                          id={row[0]!.key}
                          order={1}
                          defaultSize={50}
                          minSize={20}
                          className="flex h-full min-h-0 min-w-0 flex-col"
                        >
                          {renderPane(row[0]!)}
                        </SplitPane>
                        <SplitHandle direction="horizontal" label="Resize row panes" seam />
                        <SplitPane
                          key={row[1]!.key}
                          id={row[1]!.key}
                          order={2}
                          defaultSize={50}
                          minSize={20}
                          className="flex h-full min-h-0 min-w-0 flex-col"
                        >
                          {renderPane(row[1]!)}
                        </SplitPane>
                      </SplitPanes>
                    )}
                  </SplitPane>
                </div>
              ))}
            </SplitPanes>
          )}
        </SplitPane>
      </SplitPanes>
    );
  };

  return (
    <div ref={host} data-hub-dashboard="" className="flex min-h-0 min-w-0 flex-1">
      {narrow && panes.length > 1 ? (
        <div className="misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto">
          {panes.map((pane, index) => (
            <Fragment key={pane.key}>
              {index > 0 && <Separator />}
              <div className="flex h-56 shrink-0">{renderPane(pane)}</div>
            </Fragment>
          ))}
        </div>
      ) : (
        renderTiledLayout()
      )}
    </div>
  );
}
