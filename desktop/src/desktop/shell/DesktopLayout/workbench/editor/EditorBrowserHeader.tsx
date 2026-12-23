import { TabStrip } from "@misty/ui";
import { browserPageScope, chatKey, useBrowserPages } from "@/features/agents";

/** The browser's open pages, once a link or an agent has opened more than one. */
export function EditorBrowserHeader({
  conversationId,
  onEmpty,
}: {
  conversationId: string;
  onEmpty(): void;
}) {
  const pages = useBrowserPages(chatKey(conversationId), onEmpty);
  if (!pages || pages.tabs.length < 2) return null;
  const scoped = (id: string, run: (scope: string) => unknown) => {
    const scope = browserPageScope(id);
    if (scope) void run(scope);
  };
  return (
    <TabStrip
      inline
      label="Browser pages"
      active={pages.shown}
      tabs={pages.tabs}
      onSelect={(id) => scoped(id, pages.show)}
      onClose={(id) => scoped(id, pages.close)}
    />
  );
}
