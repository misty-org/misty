import { createElement, isValidElement } from "react";
import { NavList, NavRow, OverflowFadeText, StateMark, Text } from "@misty-ui/desktop";
import type { HubPart } from "@shared/lib/hubRoute";
import { useSpacesConnection } from "@features/spaces";
import { useSyncStatusStore, useSyncSummary } from "@features/account/sync";
import { hubParts } from "./hubParts";

/** Vertical Hub navigation rail in the FramedPage start column. */
export function HubSidebar({ part, onPart }: { part: HubPart; onPart(part: HubPart): void }) {
  const connection = useSpacesConnection((state) => state.state);
  const summary = useSyncSummary();
  const networkOnline = useSyncStatusStore((state) => state.networkOnline);

  let serverMark: "failed" | "waiting" | "working" | "done" | undefined;
  if (summary.state === "error") {
    serverMark = "failed";
  } else if (!networkOnline || connection === "reconnecting") {
    serverMark = "waiting";
  } else if (summary.state === "syncing" || connection === "connecting") {
    serverMark = "working";
  } else if (connection === "connected" || summary.totalItems > 0) {
    serverMark = "done";
  }

  return (
    <Text bare as="div" tone="muted" className="flex min-h-0 flex-1 flex-col pt-3 pb-4">
      <nav
        aria-label="Hub sections"
        className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-3"
      >
        <NavList className="gap-1">
          {hubParts.map((entry) => {
            const icon = entry.icon
              ? isValidElement(entry.icon)
                ? entry.icon
                : createElement(entry.icon, { "aria-hidden": true })
              : null;
            return (
              <NavRow
                key={entry.value}
                tone="page"
                current={part === entry.value}
                data-hub-nav={entry.value}
                data-misty-window-drag-block="true"
                onClick={() => onPart(entry.value)}
              >
                {icon}
                <OverflowFadeText className="flex-1">{entry.label}</OverflowFadeText>
                {entry.value === "server" && serverMark ? (
                  <StateMark kind={serverMark} label="Server status" />
                ) : null}
              </NavRow>
            );
          })}
        </NavList>
      </nav>
    </Text>
  );
}
