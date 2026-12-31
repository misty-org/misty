import { memberOf, stopWords, type SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { Button, Notice, Text } from "@misty-ui/mobile";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { me } from "@/model/chatStore";
import { useShared } from "@/model/sharedStore";

/** Says why the queue stands still. Nothing runs until someone looks and carries on. */
export function Stopped({ workspace }: { workspace: SharedWorkspace }) {
  const { doing, problem, run } = useDoing();
  if (workspace.state !== "stopped" || workspace.archived_at) return null;
  const { title, line, detail } = stopWords(workspace.stop_reason);
  return (
    <View className="mx-3 gap-1.5 rounded-xl bg-row-hover px-3.5 py-3">
      <Text tone="bright" weight="medium">
        {title}
      </Text>
      {detail ? <Text size="meta">{detail}</Text> : null}
      <Text size="meta" tone="muted">
        {line}
      </Text>
      {problem ? <Notice tone="error" message={problem} /> : null}
      {memberOf(workspace, me)?.ready ? (
        <Button
          variant="primary"
          label="Carry on"
          busy={Boolean(doing)}
          className="mt-1 self-end"
          onPress={() =>
            void run("carry on", () => useShared.getState().change(workspace, { state: "active" }))
          }
        />
      ) : null}
    </View>
  );
}
