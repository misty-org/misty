import { createContext, useContext, useMemo, useState, type ReactNode } from "react";
import { FramedPage } from "@misty/ui";
import {
  ACTIVITY_MAX_WIDTH,
  ACTIVITY_MIN_WIDTH,
  ACTIVITY_WIDTH,
  CHAT_MIN_WIDTH,
  SIDE_PANEL_MAX_WIDTH,
  SIDE_PANEL_MIN_WIDTH,
  SIDE_PANEL_WIDTH,
  sidePanelShown,
  sidePanelWidened,
  useSidePanel,
} from "@/features/agents/context-panel/side_panel_store";

/** The places of the page that several chats share: its bar, and the side column's bar and body. */
interface SharedPlaces {
  head: HTMLElement | null;
  bar: HTMLElement | null;
  body: HTMLElement | null;
}

/** Where a chat that shares its page stands: whether it has the focus, and the shared places. */
export interface DockedChat extends SharedPlaces {
  focused: boolean;
}

/**
 * Set around a chat that shares its page with others. Its frame then draws only the chat, and the
 * one that has the focus puts its bar and its Toolkit into the page's shared places.
 */
export const DockedChatContext = createContext<DockedChat | null>(null);

const PlacesContext = createContext<SharedPlaces | null>(null);
const away: DockedChat = { focused: false, head: null, bar: null, body: null };

/**
 * The page of a chat area split between several chats: one bar across the top and one side column
 * at the far right for the Toolkit and the activity, exactly as a single chat has them, with the
 * split chats (`children`, each in a `DockedChat`) as the work between. The bar and the column are
 * the page's, and the chat that has the focus fills them, so neither moves when the focus does.
 */
export function DockedChats({ children }: { children: ReactNode }) {
  const [head, setHead] = useState<HTMLElement | null>(null);
  const [bar, setBar] = useState<HTMLElement | null>(null);
  const [body, setBody] = useState<HTMLElement | null>(null);
  const activity = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  const widened = useSidePanel(sidePanelWidened);
  const places = useMemo<SharedPlaces>(() => ({ head, bar, body }), [head, bar, body]);
  const place = <div ref={setBody} className="flex min-h-0 min-w-0 flex-1 flex-col" />;
  // The bar runs over the side column too, except beside the Toolkit, which has a bar of its own.
  const beside = sideShown && !activity;
  const top = <div ref={setHead} className="min-w-0" />;
  return (
    <FramedPage
      autoSaveId="agent-chat"
      workMinWidth={CHAT_MIN_WIDTH}
      toolbar={beside ? undefined : top}
      header={beside ? top : undefined}
      end={
        activity
          ? {
              id: "activity",
              label: "Resize the activity",
              width: ACTIVITY_WIDTH,
              minWidth: ACTIVITY_MIN_WIDTH,
              maxWidth: ACTIVITY_MAX_WIDTH,
              narrow: "cover",
              onClose: () => useSidePanel.getState().closeActivity(),
              content: place,
            }
          : sideShown
            ? {
                id: "side-panel",
                label: "Resize the side panel",
                width: SIDE_PANEL_WIDTH,
                minWidth: SIDE_PANEL_MIN_WIDTH,
                maxWidth: SIDE_PANEL_MAX_WIDTH,
                narrow: "cover",
                expanded: widened,
                header: <div ref={setBar} className="min-w-0" />,
                content: place,
              }
            : null
      }
    >
      <PlacesContext value={places}>{children}</PlacesContext>
    </FramedPage>
  );
}

/** One of the chats sharing a `DockedChats` page. The one with the focus fills the shared places. */
export function DockedChat({ focused, children }: { focused: boolean; children: ReactNode }) {
  const places = useContext(PlacesContext);
  const value = useMemo<DockedChat>(
    () => (focused && places ? { focused: true, ...places } : away),
    [focused, places],
  );
  return <DockedChatContext value={value}>{children}</DockedChatContext>;
}
