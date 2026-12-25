import { Button, MistyMark, Notice, SectionHeading, Text, Walkers } from "@misty/ui-native";
import { useIsFocused } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { openLink } from "@/account/links";
import { OtherAccounts } from "@/account/OtherAccounts";
import { useAttempt } from "@/account/use_attempt";
import { useAccount } from "@/model/account_store";
import { openAccount } from "@/model/switch_account";
import { mistyCloud, serverName } from "@/model/servers";
import type { Pages } from "@/shell/pages";

const crew = ["engine:claude", "engine:codex", "engine:gemini", "bot:triage"];

/** The first page anyone sees. */
export function WelcomeScreen({ navigation }: NativeStackScreenProps<Pages, "Welcome">) {
  const { top, bottom } = useSafeAreaInsets();
  const { server, farewell, others } = useAccount();
  const [opening, setOpening] = useState<string>();
  const { problem, attempt } = useAttempt();
  const focused = useIsFocused();
  return (
    <View className="flex-1 bg-charcoal-bg">
      <ScrollView
        alwaysBounceVertical={false}
        contentContainerStyle={{ flexGrow: 1, paddingTop: top + 18, paddingBottom: Math.max(bottom, 18) }}
      >
        {farewell ? <Notice className="mx-5" message={farewell} /> : null}
        <View className="flex-1 items-center justify-center px-6 py-8">
          <MistyMark size={72} />
          <Text
            accessibilityRole="header"
            tone="bright"
            weight="semibold"
            className="mt-6 text-center text-[32px] leading-[38px] tracking-[-0.6px]"
          >
            Welcome to Misty
          </Text>
          <Text size="title" tone="muted" className="mt-1 text-center">
            Build together with AI.
          </Text>
        </View>
        {others.length ? (
          <View className="mx-2 pb-5">
            <SectionHeading title="Saved accounts" />
            {problem ? <Notice tone="error" className="mx-3 mb-2" message={problem} /> : null}
            <OtherAccounts
              accounts={others}
              opening={opening}
              onPress={({ account }) => {
                setOpening(account.id);
                void attempt(() => openAccount(account.id)).then((worked) => !worked && setOpening(undefined));
              }}
            />
          </View>
        ) : null}
        <View className="mx-5 h-11 flex-row border-b-[0.5px] border-charcoal-border">
          <Walkers ids={crew} paused={!focused} />
        </View>
        <View className="w-full max-w-[460px] gap-2 self-center px-5 pt-5">
          <Button size="lg" variant="primary" label="Get started" onPress={() => navigation.navigate("CreateAccount")} />
          <Button size="lg" label="Sign in" onPress={() => navigation.navigate("SignIn")} />
          <Button
            variant="quiet"
            className="self-center"
            label={server === mistyCloud ? "Use another server" : serverName(server)}
            accessibilityHint="Changes the server"
            onPress={() => navigation.navigate("Server")}
          />
        </View>
        <Text size="caption" tone="muted" className="px-8 pt-3 text-center">
          By continuing you agree to the{" "}
          <Text size="caption" accessibilityRole="link" className="underline" onPress={() => void openLink("terms")}>
            Terms
          </Text>{" "}
          and the{" "}
          <Text size="caption" accessibilityRole="link" className="underline" onPress={() => void openLink("privacy")}>
            {"Privacy\u00a0policy"}
          </Text>
          .
        </Text>
      </ScrollView>
    </View>
  );
}
