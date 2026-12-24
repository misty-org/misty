import { GroupRow, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Clock, KeyRound, MonitorSmartphone, ShieldAlert, ShieldCheck, Smartphone } from "lucide-react-native";
import { useEffect } from "react";
import { useMe } from "@/model/account_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** How the account is kept safe, and everywhere it is open. */
export function SecurityScreen({ navigation }: NativeStackScreenProps<Pages, "Security">) {
  const me = useMe();
  const google = me.provider === "google";
  const { confirmations, currentConfirmation, load } = useDeviceTrust();

  useEffect(() => {
    void load();
  }, [load]);

  const pendingCount = confirmations.filter((item) => item.state === "pending").length;
  const trustValue =
    currentConfirmation && !currentConfirmation.confirmed
      ? "Needs confirmation"
      : pendingCount > 0
        ? `${pendingCount} pending`
        : "Trusted";

  return (
    <SettingsPage title="Security" onBack={navigation.goBack}>
      <RowGroup note={google ? "Your account signs in with Google, so Google keeps its password." : undefined}>
        {google ? null : <GroupRow label="Password" icon={KeyRound} onPress={() => navigation.navigate("Password")} />}
        <GroupRow label="Two-factor" icon={ShieldCheck} value={me.twoFactor ? "On" : "Off"} onPress={() => navigation.navigate("TwoFactor")} />
      </RowGroup>
      <RowGroup>
        <GroupRow
          label="Device trust & Bot safety"
          icon={ShieldAlert}
          value={trustValue}
          onPress={() => navigation.navigate("DeviceTrust")}
        />
        <GroupRow label="24-hour device recovery" icon={Clock} onPress={() => navigation.navigate("Recovery")} />
      </RowGroup>
      <RowGroup>
        <GroupRow label="Where you're signed in" icon={MonitorSmartphone} onPress={() => navigation.navigate("Sessions")} />
        <GroupRow label="Sign in another device" icon={Smartphone} onPress={() => navigation.navigate("ApproveSignIn")} />
      </RowGroup>
    </SettingsPage>
  );
}
