import { useEffect, useRef, useState } from "react";
import { PageStage } from "@misty/ui";
import { usePresentedPageHost } from "@/features/browser/webviews/presented_page_host";
import { useBrowserRuntimeStore } from "@/features/app-windows";
import { actOnPageMedia, setPageMuted } from "@/features/browser/media/page_media";
import { useWebPageGeometry, webPageKey } from "./use_web_page_geometry";
import { showPreview } from "./web_preview";
import { useWebTabs, webTab } from "./web_tab_store";

const clickLeadsFor = 4000;

const withoutHash = (address: string) => address.split("#")[0] ?? address;

/**
 * A web page shown live in a preview, edge to edge in its place, and usable only a little: it
 * scrolls, plays and answers hover and clicks that change what it shows (play, show more), but
 * never takes typing, which stays with Search. A click that takes it to another address hands it
 * on (`onLeave`), so the caller keeps this same page as a tab there instead of the preview going.
 */
export function WebPreviewStage({
  tabId,
  url,
  spaceId,
  muted = false,
  onLeave,
}: {
  tabId: string;
  url: string;
  spaceId: string;
  muted?: boolean;
  onLeave: () => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const clicked = useRef<{ at: number; address: string } | null>(null);
  const address = useWebTabs((state) => state.tabs[tabId]?.url ?? "");
  const [viewId, setViewId] = useState("");
  const presented = useBrowserRuntimeStore((state) =>
    Boolean(viewId && state.presented[webPageKey(viewId)]),
  );
  useEffect(() => {
    let live = true;
    const timer = window.setTimeout(() => {
      void showPreview(tabId, url, spaceId, host.current).then((id) => live && setViewId(id));
    }, 200);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [tabId, url, spaceId]);
  useEffect(
    () => () => {
      const id = webTab(tabId)?.viewId;
      if (id) actOnPageMedia({ kind: "browser", id }, "pause");
    },
    [tabId],
  );
  useEffect(() => {
    if (viewId) setPageMuted({ kind: "browser", id: viewId }, muted);
  }, [viewId, muted]);
  useEffect(() => {
    clicked.current = null;
  }, [url]);
  useEffect(() => {
    const place = stage.current;
    if (!place) return;
    const noted = () => {
      clicked.current = { at: Date.now(), address: webTab(tabId)?.url ?? "" };
    };
    place.addEventListener("misty:web-preview-pointer-down", noted);
    return () => place.removeEventListener("misty:web-preview-pointer-down", noted);
  }, [tabId]);
  useEffect(() => {
    const click = clicked.current;
    if (!click || !address || Date.now() - click.at > clickLeadsFor) return;
    if (withoutHash(address) === withoutHash(click.address)) return;
    clicked.current = null;
    onLeave();
  }, [address, onLeave]);
  usePresentedPageHost(webPageKey(viewId), Boolean(viewId) && presented);
  useWebPageGeometry(host, viewId);
  return (
    <div ref={stage} data-web-preview={tabId} className="flex min-h-0 flex-1">
      <PageStage hostRef={host} placed={Boolean(viewId)} presented={Boolean(viewId) && presented} />
    </div>
  );
}
