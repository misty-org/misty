import { GroupRow, RowGroup } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { KeyRound, MonitorSmartphone, ShieldCheck, Smartphone } from "lucide-react-native";
import { useMe } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** How the account is kept safe, and everywhere it is open. */
export function SecurityScreen({ navigation }: NativeStackScreenProps<Pages, "Security">) {
  const me = useMe();
  const google = me.provider === "google";

  return (
    <SettingsPage title="Security" onBack={navigation.goBack}>
      <RowGroup
        note={
          google ? "Your account signs in with Google, so Google keeps its password." : undefined
        }
      >
        {google ? null : (
          <GroupRow
            label="Password"
            icon={KeyRound}
            onPress={() => navigation.navigate("Password")}
          />
        )}
        <GroupRow
          label="Two-factor"
          icon={ShieldCheck}
          value={me.twoFactor ? "On" : "Off"}
          onPress={() => navigation.navigate("TwoFactor")}
        />
      </RowGroup>
      <RowGroup>
        <GroupRow
          label="Where you're signed in"
          icon={MonitorSmartphone}
          onPress={() => navigation.navigate("Sessions")}
        />
        <GroupRow
          label="Sign in another device"
          icon={Smartphone}
          onPress={() => navigation.navigate("ApproveSignIn")}
        />
      </RowGroup>
    </SettingsPage>
  );
}
