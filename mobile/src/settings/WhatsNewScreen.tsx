import { Markdown, SectionHeading } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { View } from "react-native";
import { releases } from "@/model/whatsNew";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** What came with this version of Misty and the ones before. */
export function WhatsNewScreen({ navigation }: NativeStackScreenProps<Pages, "WhatsNew">) {
  return (
    <SettingsPage title="What’s new" onBack={navigation.goBack}>
      {releases.map(({ version, notes }) => (
        <View key={version}>
          <SectionHeading title={`Misty ${version}`} />
          <View className="px-4">
            <Markdown text={notes} />
          </View>
        </View>
      ))}
    </SettingsPage>
  );
}
