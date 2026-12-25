import { useEffect, useRef } from "react";
import { BrowserFind, ErrorState, PageStage } from "@misty/ui";
import { useBrowserRuntimeStore } from "@/features/app-windows";
import { useBrowserFind } from "@/features/browser/use_browser_find";
import { usePresentedPageHost } from "@/features/browser/webviews/presented_page_host";
import { useBrowserTabs } from "./browser_tabs";
import { useFindRequest } from "./find_request";
import { usePageGeometry, webPageKey } from "./use_page_geometry";
import { shownAddress } from "./web_address";
import { pageScope, reloadPage, useLivePage, wakePage } from "./web_pages";

/** An open web page, in place of whatever the pane showed before it. */
export function WebPage({ id }: { id: string }) {
  const host = useRef<HTMLDivElement>(null);
  const page = useLivePage(id);
  const url = useBrowserTabs((state) => state.tabs.find((tab) => tab.id === id)?.url ?? "");
  const owner = useBrowserTabs((state) => state.owner);
  const problem = page.problem;
  const { view, failure } = page;
  const placed = Boolean(view) && !page.creating && !failure;
  const presented = useBrowserRuntimeStore((state) =>
    Boolean(view && state.presented[webPageKey(view)]),
  );
  usePresentedPageHost(webPageKey(view), placed && presented);
  usePageGeometry(host, placed ? view : "");
  useEffect(() => {
    if (url && !view && !problem) void wakePage(id, host.current);
  }, [id, url, view, problem]);

  const find = useBrowserFind(owner, view, placed, view ? pageScope(view) : undefined);
  const findNow = useRef(find.open);
  findNow.current = find.open;
  const asked = useFindRequest((state) => state.asked);
  const seen = useRef(asked);
  useEffect(() => {
    if (seen.current === asked) return;
    seen.current = asked;
    findNow.current?.();
  }, [asked]);

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      {find.panel ? <BrowserFind {...find.panel} /> : null}
      <PageStage hostRef={host} placed={placed} presented={placed && presented}>
        {failure ? (
          <ErrorState
            title={
              failure.crashed
                ? "This page stopped working"
                : failure.offline
                  ? "You're offline"
                  : "This page couldn't open"
            }
            line={
              failure.crashed
                ? "Load it again to continue."
                : failure.offline
                  ? "Check your connection, then try again."
                  : `${shownAddress(failure.url)} didn't answer. ${failure.message}`
            }
            action={{ label: "Try again", onClick: () => reloadPage(id) }}
          />
        ) : problem && !view ? (
          <ErrorState
            title="This page couldn't open"
            line={problem}
            action={{ label: "Try again", onClick: () => void wakePage(id, host.current) }}
          />
        ) : null}
      </PageStage>
    </div>
  );
}
