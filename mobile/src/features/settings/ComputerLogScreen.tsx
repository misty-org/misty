import { askApp } from "@misty/agent-kit/host/appRequests";
import type { ControlLogEntry } from "@misty/agent-kit/host/computerRequests";
import { EmptyState, GroupRow, PaneLoading, RowGroup } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback } from "react";
import { agoText } from "@/features/account/words";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";
import { logName } from "./computerWords";
import { SettingsPage } from "./SettingsPage";
import { useAsked } from "./useAsked";

/** It was let through and then didn't work, which the computer notes the same way as a refusal. */
const failed = (entry: ControlLogEntry) => entry.outcome !== "allowed" && entry.about === "failed";

/** What the owner's other devices asked of a computer. The newest is first. */
export function ComputerLogScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ComputerLog">) {
  const { id } = route.params;
  const workspaces = useStore((state) => state.workspaces);
  const ask = useCallback(() => askApp(id, "computer.log", {}), [id]);
  const { value, problem, reload } = useAsked(ask);
  // React Native's engine has no `toSorted`.
  const entries = value && [...value.entries].sort((a, b) => b.at - a.at);
  return (
    <SettingsPage title="Control log" onBack={navigation.goBack}>
      {!entries ? (
        <PaneLoading
          label="Reading the control log"
          problem={problem}
          onRetry={() => void reload()}
        />
      ) : entries.length ? (
        <RowGroup>
          {entries.map((entry, index) => (
            <GroupRow
              key={`${entry.at} ${index}`}
              label={logName(entry.op)}
              line={
                workspaces.find((workspace) => workspace.id === entry.about)?.name ??
                (failed(entry) ? undefined : entry.about || undefined)
              }
              lines={2}
              tone={entry.outcome === "allowed" ? "muted" : "danger"}
              value={
                entry.outcome === "allowed"
                  ? agoText(entry.at)
                  : `${failed(entry) ? "Failed" : "Refused"} ${agoText(entry.at)}`
              }
            />
          ))}
        </RowGroup>
      ) : (
        <EmptyState
          title="Nothing yet"
          line="What your other devices do on that computer shows here."
        />
      )}
    </SettingsPage>
  );
}
