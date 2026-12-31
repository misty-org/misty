import { useMemo, useRef } from "react";
import { SquareArrowOutUpRight, Wrench } from "lucide-react";
import type { ActionBarItem } from "@misty-ui/desktop";
import { chatToolInfo, sidePanelShown, useSidePanel } from "@/features/agents";

/** What a chat's header offers: its checkout in an editor, its overview and the toolkit. */
export function useSessionHeaderActions(openEditor: (() => void) | undefined): ActionBarItem[] {
  const overviewOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  const hasEditor = Boolean(openEditor);
  const openEditorRef = useRef(openEditor);
  openEditorRef.current = openEditor;

  return useMemo<ActionBarItem[]>(() => {
    const items: ActionBarItem[] = [];
    if (hasEditor)
      items.push({
        id: "editor",
        icon: SquareArrowOutUpRight,
        label: "Open checkout in editor",
        priority: 2,
        onSelect: () => openEditorRef.current?.(),
      });
    items.push(
      {
        id: "activity",
        icon: chatToolInfo.activity.icon,
        label: chatToolInfo.activity.name,
        priority: 4,
        pressed: overviewOpen,
        onSelect: () => useSidePanel.getState().toggleActivity(),
      },
      {
        id: "tools",
        icon: Wrench,
        label: "Toolkit",
        priority: 3,
        pressed: sideShown && !overviewOpen,
        onSelect: () => useSidePanel.getState().togglePanel(),
      },
    );
    return items;
  }, [hasEditor, overviewOpen, sideShown]);
}
