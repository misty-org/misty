import { Button, MistyMark, Notice, Text, Walkers } from "@misty/ui-native";
import { useIsFocused } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { Pressable, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { openLink } from "@/account/links";
import { SampleSheet } from "@/account/SampleSheet";
import { useAccount } from "@/model/account_store";
import { mistyCloud, serverName } from "@/model/servers";
import type { Pages } from "@/shell/pages";

const crew = ["engine:claude", "engine:codex", "engine:gemini", "bot:triage"];

/** The first page anyone sees. */
export function WelcomeScreen({ navigation }: NativeStackScreenProps<Pages, "Welcome">) {
  const { top, bottom } = useSafeAreaInsets();
  const { server, farewell } = useAccount();
  const focused = useIsFocused();
  const [sample, setSample] = useState(false);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <ScrollView alwaysBounceVertical={false} contentContainerStyle={{ flexGrow: 1, paddingTop: top + 18, paddingBottom: Math.max(bottom, 18) }}>
        {farewell ? <Notice className="mx-5" message={farewell} /> : null}
        <Pressable accessible={false} className="flex-1 items-center justify-center px-6 py-8" onLongPress={__DEV__ ? () => setSample(true) : undefined}>
          <MistyMark size={72} />
          <Text accessibilityRole="header" tone="bright" weight="semibold" className="mt-6 text-center text-[32px] leading-[38px] tracking-[-0.6px]">Welcome to Misty</Text>
          <Text size="title" tone="muted" className="mt-1 text-center">Build together with AI.</Text>
        </Pressable>
        <View className="mx-5 h-11 flex-row border-b-[0.5px] border-charcoal-border">
          <Walkers ids={crew} paused={!focused || sample} />
        </View>
        <View className="gap-2 px-5 pt-5">
          <Button size="lg" variant="primary" label="Get started" onPress={() => navigation.navigate("CreateAccount")} />
          <Button size="lg" label="Sign in" onPress={() => navigation.navigate("SignIn")} />
          <Button variant="quiet" className="self-center" label={server === mistyCloud ? "Use another server" : serverName(server)} accessibilityHint="Changes the server" onPress={() => navigation.navigate("Server")} />
        </View>
        <Text size="caption" tone="muted" className="px-8 pt-3 text-center">
          By continuing you agree to the{" "}
          <Text size="caption" accessibilityRole="link" className="underline" onPress={() => void openLink("terms")}>Terms</Text> and the{" "}
          <Text size="caption" accessibilityRole="link" className="underline" onPress={() => void openLink("privacy")}>{"Privacy\u00a0policy"}</Text>.
        </Text>
      </ScrollView>
      {__DEV__ ? <SampleSheet open={sample} onClose={() => setSample(false)} /> : null}
    </View>
  );
}
