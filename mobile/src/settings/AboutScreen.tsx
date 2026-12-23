import { GroupRow, MistyMark, RowGroup, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FileText, LifeBuoy, Scale, Server, ShieldAlert, ShieldCheck } from "lucide-react-native";
import { useState } from "react";
import { Pressable } from "react-native";
import { openLink } from "@/account/links";
import { SampleSheet } from "@/account/SampleSheet";
import { useAccount } from "@/model/account_store";
import { serverName } from "@/model/servers";
import type { Pages } from "@/shell/pages";
import { appVersion } from "./names";
import { SettingsPage } from "./SettingsPage";

/** What this app is, the papers it comes with, and who to write to. */
export function AboutScreen({ navigation }: NativeStackScreenProps<Pages, "About">) {
  const server = useAccount((state) => state.server);
  const [sample, setSample] = useState(false);
  return (
    <SettingsPage title="About Misty" onBack={navigation.goBack}>
      <Pressable
        accessible
        accessibilityLabel={`Misty, version ${appVersion}`}
        className="items-center gap-1 pt-3 pb-1"
        onLongPress={__DEV__ ? () => setSample(true) : undefined}
      >
        <MistyMark size={54} />
        <Text size="title" tone="bright" weight="semibold" className="mt-2">Misty</Text>
        <Text size="meta" tone="muted">{`Version ${appVersion}`}</Text>
      </Pressable>
      <RowGroup>
        <GroupRow label="Server" icon={Server} value={serverName(server)} />
      </RowGroup>
      <RowGroup>
        <GroupRow label="Terms of service" icon={FileText} onPress={() => void openLink("terms")} />
        <GroupRow label="Privacy policy" icon={ShieldCheck} onPress={() => void openLink("privacy")} />
        <GroupRow label="License" icon={Scale} onPress={() => void openLink("license")} />
      </RowGroup>
      <RowGroup>
        <GroupRow label="Contact support" icon={LifeBuoy} onPress={() => void openLink("support")} />
        <GroupRow label="Report a security problem" icon={ShieldAlert} onPress={() => void openLink("security")} />
      </RowGroup>
      {__DEV__ ? <SampleSheet open={sample} onClose={() => setSample(false)} /> : null}
    </SettingsPage>
  );
}
