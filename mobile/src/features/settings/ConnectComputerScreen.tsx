import { Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback } from "react";
import { View } from "react-native";
import { ConnectComputer } from "@/features/account/ConnectComputer";
import type { Pages } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

/** Adds another computer to the account. */
export function ConnectComputerScreen({
  navigation,
}: NativeStackScreenProps<Pages, "ConnectComputer">) {
  const done = useCallback(() => navigation.goBack(), [navigation]);
  return (
    <SettingsPage title="Connect a computer" onBack={navigation.goBack}>
      <View className="gap-6 px-3">
        <Text className="px-1">
          Your agents run on your computers, and this {phoneWord} shows you their work.
        </Text>
        <ConnectComputer onOnline={done} />
      </View>
    </SettingsPage>
  );
}
