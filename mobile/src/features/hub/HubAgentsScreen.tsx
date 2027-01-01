import { EmptyState, SectionHeading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { View } from "react-native";
import { useStore } from "@/state/store";
import { ComputerAgents } from "@/features/settings/ComputerAgents";
import { SettingsPage } from "@/features/settings/SettingsPage";
import type { Pages } from "@/app/shell/pages";

/** Which agents each of the person's computers has, and whether they are signed in there. */
export function HubAgentsScreen({ navigation }: NativeStackScreenProps<Pages, "HubAgents">) {
  const computers = useStore((state) => state.computers);
  return (
    <SettingsPage title="Agents" onBack={navigation.goBack}>
      {computers.map(({ id, name, online }) => (
        <View key={id} className="gap-1">
          <SectionHeading title={online ? name : `${name}, off now`} />
          <ComputerAgents id={id} online={online} />
        </View>
      ))}
      {computers.length ? null : (
        <EmptyState
          title="No computers yet"
          line="Agents run on your computers, never on a phone."
          action={{
            label: "Connect a computer",
            onPress: () => navigation.navigate("ConnectComputer"),
          }}
        />
      )}
    </SettingsPage>
  );
}
