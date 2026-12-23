import { ActionSheet, ConfirmSheet, EmptyState, GroupRow, IconButton, Notice, PaneLoading, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Monitor, Plus, Star, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { useAttempt, useLoad } from "@/account/use_attempt";
import { agoText } from "@/account/words";
import { client, useAccount } from "@/model/account_store";
import type { AccountComputer } from "@/model/account_types";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** The computers whose work shows up on this phone. */
export function ComputersScreen({ navigation }: NativeStackScreenProps<Pages, "Computers">) {
  const { computers, loadComputers } = useAccount();
  const { problem, retry } = useLoad(loadComputers);
  const { problem: refused, attempt } = useAttempt();
  const [picked, setPicked] = useState<AccountComputer>();
  const [sheet, setSheet] = useState<"menu" | "remove">();
  const close = () => setSheet(undefined);
  const makeMain = (id: string) =>
    attempt(async () => {
      await client.makeMain(id);
      await loadComputers();
    });
  const connect = () => navigation.navigate("ConnectComputer");
  return (
    <SettingsPage title="Computers" onBack={navigation.goBack} actions={<IconButton label="Connect a computer" icon={Plus} onPress={connect} />}>
      {refused ? <Notice tone="error" className="mx-3" message={refused} /> : null}
      {!computers ? (
        <PaneLoading label="Loading your computers" problem={problem} onRetry={retry} />
      ) : computers.length ? (
        <RowGroup note="Work sent to a computer that is offline waits there until it is back.">
          {computers.map((item) => (
            <GroupRow
              key={item.id}
              acts
              label={item.name}
              line={item.main ? "Main computer" : undefined}
              icon={Monitor}
              tone={item.online ? "done" : "muted"}
              value={item.online ? "Online" : `Last seen ${agoText(item.lastSeenAt)}`}
              onPress={() => {
                setPicked(item);
                setSheet("menu");
              }}
            />
          ))}
        </RowGroup>
      ) : (
        <EmptyState title="No computers yet" action={{ label: "Connect a computer", onPress: connect }} />
      )}
      <ActionSheet
        open={sheet === "menu"}
        onClose={close}
        label={picked?.name ?? "Computer"}
        rows={[
          ...(picked && !picked.main ? [{ label: "Make main", icon: Star, onPress: () => void makeMain(picked.id) }] : []),
          { label: "Remove", icon: Trash2, danger: true, onPress: () => setTimeout(() => setSheet("remove"), 300) },
        ]}
      />
      <ConfirmSheet
        danger
        open={sheet === "remove"}
        onClose={close}
        title={`Remove ${picked?.name ?? "this computer"}?`}
        body="It is signed out, and its conversations leave this phone. Everything on the computer stays there."
        confirm="Remove"
        onConfirm={async () => {
          if (!picked) return;
          await client.removeComputer(picked.id);
          await loadComputers();
        }}
      />
    </SettingsPage>
  );
}
