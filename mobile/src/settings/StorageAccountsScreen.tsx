import { GroupRow, Notice, RowGroup, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Cloud, Plus } from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { reasonOf } from "@/model/reason";
import { accountLine, serviceOrder, storageServices } from "@/places/storage_services";
import { loadStorage, useStorage } from "@/places/storage_accounts";
import type { Pages } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { hasEngine } from "../../modules/session";
import { SettingsPage } from "./SettingsPage";

/** The storage accounts Files opens on this phone, and the kinds that can be added. */
export function StorageAccountsScreen({ navigation }: NativeStackScreenProps<Pages, "StorageAccounts">) {
  const accounts = useStorage((state) => state.accounts);
  const [problem, setProblem] = useState<string>();
  const load = () => {
    setProblem(undefined);
    void loadStorage().catch((error: unknown) => setProblem(reasonOf(error)));
  };
  useEffect(load, []);
  return (
    <SettingsPage title="Storage accounts" onBack={navigation.goBack}>
      {hasEngine ? null : <Notice tone="error" className="mx-3" message="This build of Misty can’t sign in to storage." />}
      {problem ? <Notice tone="error" className="mx-3" message={problem} action={{ label: "Try again", onPress: load }} /> : null}
      {accounts?.length ? (
        <View>
          <SectionHeading title="In Files" />
          <RowGroup>
            {accounts.map((account) => (
              <GroupRow
                key={account.id}
                icon={Cloud}
                label={account.name}
                line={[storageServices[account.service].title, accountLine(account)].filter(Boolean).join(", ")}
                onPress={() => navigation.navigate("StorageAccount", { service: account.service, id: account.id })}
              />
            ))}
          </RowGroup>
        </View>
      ) : null}
      <View>
        <SectionHeading title="Add" />
        <RowGroup note={`This ${phoneWord} signs in to each one itself and keeps the sign-in in its secure storage. It isn’t shared with your computers, and it stays here when you sign out of Misty.`}>
          {serviceOrder.map((service) => (
            <GroupRow
              key={service}
              icon={Plus}
              label={storageServices[service].title}
              line={storageServices[service].line}
              disabled={!hasEngine}
              onPress={() => navigation.navigate("StorageAccount", { service })}
            />
          ))}
        </RowGroup>
      </View>
    </SettingsPage>
  );
}
