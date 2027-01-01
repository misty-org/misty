import { GroupRow, MistyMark, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Bug,
  Code,
  FileText,
  LifeBuoy,
  PackageOpen,
  Scale,
  Server,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
} from "lucide-react-native";
import { View } from "react-native";
import { openLink, openProblemReportDraft } from "@/features/account/links";
import { useAccount } from "@/state/accountStore";
import { serverName } from "@/state/servers";
import type { Pages } from "@/app/shell/pages";
import { appVersion } from "./names";
import { SettingsPage } from "./SettingsPage";

/** What this app is, the papers it comes with, and who to write to. */
export function AboutScreen({ navigation }: NativeStackScreenProps<Pages, "About">) {
  const server = useAccount((state) => state.server);
  return (
    <SettingsPage title="About Misty" onBack={navigation.goBack}>
      <View
        accessible
        accessibilityLabel={`Misty, version ${appVersion}`}
        className="items-center gap-1 pt-3 pb-1"
      >
        <MistyMark size={54} />
        <Text size="title" tone="bright" weight="semibold" className="mt-2">
          Misty
        </Text>
        <Text size="meta" tone="muted">{`Version ${appVersion}`}</Text>
      </View>
      <RowGroup>
        <GroupRow label="Server" icon={Server} value={serverName(server)} />
        <GroupRow
          label="What’s new"
          icon={Sparkles}
          onPress={() => navigation.navigate("WhatsNew")}
        />
      </RowGroup>
      <RowGroup>
        <GroupRow label="Terms of service" icon={FileText} onPress={() => void openLink("terms")} />
        <GroupRow
          label="Privacy policy"
          icon={ShieldCheck}
          onPress={() => void openLink("privacy")}
        />
        <GroupRow label="License" icon={Scale} onPress={() => void openLink("license")} />
        <GroupRow
          label="Third-party notices"
          icon={PackageOpen}
          onPress={() => navigation.navigate("Licenses")}
        />
        <GroupRow label="View source" icon={Code} onPress={() => void openLink("source")} />
      </RowGroup>
      <RowGroup>
        <GroupRow
          label="Report a problem"
          icon={Bug}
          onPress={() => void openProblemReportDraft()}
        />
        <GroupRow
          label="Contact support"
          icon={LifeBuoy}
          onPress={() => void openLink("support")}
        />
        <GroupRow
          label="Report a security problem"
          icon={ShieldAlert}
          onPress={() => void openLink("security")}
        />
      </RowGroup>
    </SettingsPage>
  );
}
