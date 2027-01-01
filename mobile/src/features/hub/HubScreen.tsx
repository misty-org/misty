import { GroupRow, RowGroup } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect } from "react";
import { useAccount } from "@/state/accountStore";
import { serverName } from "@/state/servers";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import { SettingsPage } from "@/features/settings/SettingsPage";
import type { Pages } from "@/app/shell/pages";
import { hubPages } from "@/app/shell/settingsPages";

/** What the person's agents run on and with. */
export function HubScreen({ navigation }: NativeStackScreenProps<Pages, "Hub">) {
  const { computers, loadComputers } = useAccount();
  const server = useAccount((state) => state.server);
  const online = computers?.filter((item) => item.online).length;
  // The number beside Devices is what it was until this comes, so nothing is said if it doesn't.
  useEffect(() => void loadComputers().catch(() => undefined), [loadComputers]);
  return (
    <SettingsPage title="Hub" onBack={navigation.goBack} actions={<AgentRulesButton page="hub" />}>
      <RowGroup>
        <GroupRow
          label={hubPages.Extensions.label}
          icon={hubPages.Extensions.icon}
          onPress={() => navigation.navigate("Extensions")}
        />
        <GroupRow
          label={hubPages.HubAgents.label}
          icon={hubPages.HubAgents.icon}
          onPress={() => navigation.navigate("HubAgents")}
        />
        <GroupRow
          label={hubPages.Computers.label}
          icon={hubPages.Computers.icon}
          value={!computers ? undefined : computers.length ? `${online} online` : "None"}
          onPress={() => navigation.navigate("Computers")}
        />
        <GroupRow
          label={hubPages.ServerStatus.label}
          icon={hubPages.ServerStatus.icon}
          value={serverName(server)}
          onPress={() => navigation.navigate("ServerStatus")}
        />
      </RowGroup>
    </SettingsPage>
  );
}
