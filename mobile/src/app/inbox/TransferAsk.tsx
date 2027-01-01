import { transferExpiryLabel, type SharedWorkspaceTransfer } from "@misty/live/spaces/sharedWorkspaceAccess";
import { Button, Notice, Text } from "@misty-ui/mobile";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { useShared } from "@/state/sharedStore";
import { say } from "@/features/settings/notices/passing";
import { nameTo, usePersonOf } from "@/shared/people";

/** Someone asks the person, or their team, to take over a shared workspace. */
export function TransferAsk({ transfer, onOpen }: { transfer: SharedWorkspaceTransfer; onOpen: () => void }) {
  const personOf = usePersonOf();
  const { doing, problem, run } = useDoing();
  const known = nameTo(personOf(transfer.from_user_id));
  const from = transfer.from_user_id === me ? "You" : known !== "Someone" ? known : transfer.from_username || "Someone";
  const name = transfer.workspace_name || "shared workspace";
  const answer = (action: "accept" | "decline") =>
    void run(action, async () => {
      await useShared.getState().respondTransfer(transfer.space_id, transfer.id, action);
      say({ id: `shared-transfer-${action}-${transfer.id}`, message: action === "accept" ? `“${name}” is yours now` : "Transfer declined" });
    });
  return (
    <View className="mx-3 gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
      <View className="gap-0.5">
        <Text>{`${from} asked ${transfer.to_team_id ? transfer.to_team_name || "your team" : "you"} to take over “${name}”`}</Text>
        <Text size="meta" tone="muted">{transferExpiryLabel(transfer.expires_at, Date.now())}</Text>
        {transfer.message ? <Text size="meta">{transfer.message}</Text> : null}
      </View>
      {problem ? <Notice tone="error" message={problem} /> : null}
      <View className="flex-row flex-wrap gap-2">
        <Button label="Decline" variant="quiet" busy={doing === "decline"} disabled={Boolean(doing)} onPress={() => answer("decline")} />
        <Button label="Accept" variant="primary" busy={doing === "accept"} disabled={Boolean(doing)} onPress={() => answer("accept")} />
        <Button label="View" variant="secondary" disabled={Boolean(doing)} onPress={onOpen} />
      </View>
    </View>
  );
}
