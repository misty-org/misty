// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { useState, type ReactNode } from "react";
import { BottomBar, FramedPage } from "@misty/ui";
import type { PaneSlots } from "./FilesPane";
import { useFilesChoices } from "./files_choices";

export function FilesFrame({
  picking,
  children,
}: {
  picking: boolean;
  children: (slots: PaneSlots) => ReactNode;
}) {
  const choices = useFilesChoices();
  const [toolbar, setToolbar] = useState<HTMLElement | null>(null);
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const [side, setSide] = useState<HTMLElement | null>(null);
  const [inspector, setInspector] = useState<HTMLElement | null>(null);
  const [footer, setFooter] = useState<HTMLElement | null>(null);
  const showPreview = choices.info;
  const slots: PaneSlots = {
    toolbar,
    tools,
    sidebar: side,
    inspector: showPreview ? inspector : null,
    footer,
  };

  return (
    <FramedPage
      toolbar={[<div key="nav" ref={setToolbar} />, <div key="tools" ref={setTools} />]}
      autoSaveId="files-browser"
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
      footer={
        picking ? (
          <BottomBar
            size="standard"
            aria-label="Pick"
            start={<div ref={setFooter} className="flex min-w-0 flex-1 items-center gap-2" />}
          />
        ) : undefined
      }
    >
      {children(slots)}
    </FramedPage>
  );
}
