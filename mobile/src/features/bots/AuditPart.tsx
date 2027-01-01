import { GroupRow, Notice, RowGroup, Spinner } from "@misty-ui/mobile";
import { View } from "react-native";
import { botJobsApi } from "@/state/botStore";
import { useLoaded } from "@/state/loaded";
import { useDeviceName } from "./names";
import { Quiet } from "./parts";

/** What Misty wrote down about everything this Bot did, and where. */
export function AuditPart({ botId, turn }: { botId: string; turn: number }) {
  const nameOf = useDeviceName();
  const {
    answer: entries,
    problem,
    reload,
  } = useLoaded(`${botId} ${turn}`, () => botJobsApi.listAuditLog(botId, { limit: 40 }));
  if (problem)
    return (
      <Notice
        tone="error"
        message={problem}
        action={{ label: "Try again", onPress: reload }}
        className="mx-3"
      />
    );
  if (!entries)
    return (
      <View className="items-center py-8">
        <Spinner label="Opening the audit log" />
      </View>
    );
  if (!entries.length) return <Quiet>No recorded Bot events yet.</Quiet>;
  return (
    <RowGroup>
      {entries.map((entry) => {
        const kind = entry.event_kind.replace(/[._]/g, " ");
        return (
          <GroupRow
            key={entry.id}
            label={entry.summary || kind}
            line={[
              entry.summary && kind,
              new Date(entry.created_at).toLocaleString(),
              entry.device_id && nameOf(entry.device_id),
            ]
              .filter(Boolean)
              .join(", ")}
            lines={2}
          />
        );
      })}
    </RowGroup>
  );
}
