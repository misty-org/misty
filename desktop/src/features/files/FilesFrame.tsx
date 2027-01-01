// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { useState, type ReactNode } from "react";
import { FramedPage } from "@misty-ui/desktop";
import type { PaneSlots } from "./FilesPane";
import { useFilesChoices } from "./settings/filesChoices";

export interface FrameSlots extends PaneSlots {
  /** Over the whole page, for the tabs of its only pane. Two panes each hold their own. */
  tabs: HTMLElement | null;
  sidebar: HTMLElement | null;
}

const WORK_MIN = 360;

export function FilesFrame({
  panes,
  children,
}: {
  /** How many panes stand side by side, which decides how much room the work keeps. */
  panes: number;
  children: (slots: FrameSlots) => ReactNode;
}) {
  const choices = useFilesChoices();
  const [tabs, setTabs] = useState<HTMLElement | null>(null);
  const [toolbar, setToolbar] = useState<HTMLElement | null>(null);
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const [side, setSide] = useState<HTMLElement | null>(null);
  const [inspector, setInspector] = useState<HTMLElement | null>(null);
  const showPreview = choices.info;
  const slots: FrameSlots = {
    tabs,
    toolbar,
    tools,
    sidebar: side,
    inspector: showPreview ? inspector : null,
  };

  return (
    <FramedPage
      toolbar={[
        panes > 1 ? null : <div key="tabs" ref={setTabs} />,
        <div key="nav" ref={setToolbar} />,
        <div key="tools" ref={setTools} />,
      ]}
      autoSaveId="files-browser"
      workMinWidth={panes > 1 ? WORK_MIN * 1.5 : WORK_MIN}
      start={{
        id: "files-sidebar",
        label: "Resize the sidebar",
        width: 288,
        minWidth: 192,
        maxWidth: 416,
        content: (
          <div className="flex size-full flex-col gap-3 overflow-y-auto p-3">
            <div ref={setSide} className="min-w-0" />
          </div>
        ),
      }}
      end={
        showPreview
          ? {
              id: "files-inspector",
              label: "Resize the preview",
              width: 384,
              minWidth: 256,
              maxWidth: 640,
              content: <div ref={setInspector} className="size-full min-h-0" />,
            }
          : null
      }
    >
      {children(slots)}
    </FramedPage>
  );
}
