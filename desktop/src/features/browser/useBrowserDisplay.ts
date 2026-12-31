// A site's own zoom takes priority over the device default. Keep overrides in the browser view's
// lifetime and never put URLs in preferences or IPC.
import { useMemo, useState } from "react";
import type { BrowserDisplayActionsProps } from "@misty-ui/desktop";
import { openSettings, useSettingsStore } from "@/features/settings";
import {
  appearanceOptions,
  defaultDisplay,
  pageAppearance,
  pageOrigin,
  pageViewport,
  pageZoom,
  presentationFor,
  viewportOptions,
  zoomOptions,
  type DisplayPreferences,
} from "./settings/browserDisplay";

type TabOverrides = Partial<Omit<DisplayPreferences, "zoom">> & { rotated?: boolean };
function session(owner: string) {
  return { owner, zoom: new Map<string, number>(), tabs: new Map<string, TabOverrides>() };
}
function remember<T>(previous: Map<string, T>, key: string, value?: T) {
  const next = new Map(previous);
  next.delete(key);
  if (value !== undefined) next.set(key, value);
  if (next.size > 100) next.delete(next.keys().next().value!);
  return next;
}

export const openBrowserSettings = () => openSettings("browser", "Default viewport");

export function useBrowserDisplay(owner: string, tab: string, url: string) {
  const document = useSettingsStore((state) => state.settings?.document);
  const defaults = defaultDisplay(document ?? {});
  const site = pageOrigin(url);
  const [record, setRecord] = useState(() => session(owner));
  const current = record.owner === owner ? record : session(owner);
  if (current !== record) setRecord(current);

  const siteZoom = site ? current.zoom.get(site) : undefined;
  const overrides = current.tabs.get(tab);
  const { zoom, appearance, viewport } = {
    ...defaults,
    ...overrides,
    zoom: siteZoom ?? defaults.zoom,
  };
  const rotated = overrides?.rotated === true;
  const presentation = useMemo(() => {
    const next = presentationFor({ zoom, appearance, viewport });
    if (next.viewport && rotated) {
      const [width, height] = next.viewport;
      next.viewport = [height, width];
    }
    return next;
  }, [zoom, appearance, viewport, rotated]);
  const change = (patch: TabOverrides) => {
    setRecord((old) =>
      old.owner === owner
        ? {
            ...old,
            tabs: remember(old.tabs, tab, { ...old.tabs.get(tab), ...patch }),
          }
        : old,
    );
  };
  const controls: BrowserDisplayActionsProps = {
    zoom: {
      value: String(zoom),
      options: zoomOptions,
      onChange: (value) => {
        if (!site) return;
        setRecord((old) =>
          old.owner === owner
            ? {
                ...old,
                zoom: remember(old.zoom, site, pageZoom(Number(value))),
              }
            : old,
        );
      },
    },
    viewport: {
      value: viewport,
      options: viewportOptions,
      onChange: (value) => change({ viewport: pageViewport(value), rotated: false }),
    },
    appearance: {
      value: appearance,
      options: appearanceOptions,
      onChange: (value) => change({ appearance: pageAppearance(value) }),
    },
    onRotate: presentation.viewport ? () => change({ viewport, rotated: !rotated }) : undefined,
    onResetZoom: () => {
      if (!site) return;
      setRecord((old) => (old.owner === owner ? { ...old, zoom: remember(old.zoom, site) } : old));
    },
    onReset:
      siteZoom !== undefined || overrides
        ? () => {
            setRecord((old) =>
              old.owner === owner
                ? {
                    ...old,
                    zoom: site ? remember(old.zoom, site) : old.zoom,
                    tabs: remember(old.tabs, tab),
                  }
                : old,
            );
          }
        : undefined,
    onSettings: openBrowserSettings,
  };
  return { controls, presentation, document, site };
}
