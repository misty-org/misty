import { ActionSheet, EmptyState, GroupRow, IconButton, Notice, PaneLoading, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Monitor, Plus, Settings2, Star, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { ProofSheet } from "@/account/Proof";
import { useAttempt, useLoad } from "@/account/use_attempt";
import { agoText } from "@/account/words";
import { client, useAccount } from "@/model/account_store";
import type { AccountComputer } from "@/model/account_types";
import { useBots } from "@/model/bot_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import { useStore } from "@/model/store";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** The computers whose work shows up on this phone. */
export function ComputersScreen({ navigation }: NativeStackScreenProps<Pages, "Computers">) {
  const { computers, loadComputers } = useAccount();
  const { problem, retry } = useLoad(loadComputers);
  const { problem: refused, attempt } = useAttempt();
  const [picked, setPicked] = useState<AccountComputer>();
  const [sheet, setSheet] = useState<"menu" | "remove">();
  const [affectedNote, setAffectedNote] = useState<string>();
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
      {affectedNote ? (
        <Notice
          className="mx-3"
          message={affectedNote}
          action={{ label: "OK", onPress: () => setAffectedNote(undefined) }}
        />
      ) : null}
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
          ...(picked ? [{ label: "Open", icon: Settings2, onPress: () => navigation.navigate("Computer", { id: picked.id }) }] : []),
          ...(picked && !picked.main ? [{ label: "Make main", icon: Star, onPress: () => void makeMain(picked.id) }] : []),
          {
            label: "Revoke & remove",
            icon: Trash2,
            danger: true,
            onPress: () => setTimeout(() => setSheet("remove"), 300),
          },
        ]}
      />
      <ProofSheet
        danger
        open={sheet === "remove"}
        onClose={close}
        title={`Remove ${picked?.name ?? "this computer"}?`}
        body="Confirm it’s you to revoke its trust key and sign it out. Bots signed by it pause until you sign them again."
        confirm="Remove"
        onProven={async (proof) => {
          if (!picked) return;
          const { affectedBotIds } = await useDeviceTrust.getState().revokeDevice(picked.id, proof);
          useStore.getState().removeComputer(picked.id);
          await Promise.allSettled([loadComputers(), useBots.getState().load()]);
          if (affectedBotIds.length > 0) {
            setAffectedNote(
              `${picked.name} was removed. ${affectedBotIds.length} ${affectedBotIds.length === 1 ? "Bot needs" : "Bots need"} to be re-signed before running again.`,
            );
          }
        }}
      />
    </SettingsPage>
  );
}
