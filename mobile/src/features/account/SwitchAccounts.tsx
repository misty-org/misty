import { SectionHeading, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useAccount } from "@/state/accountStore";
import { openAccount } from "@/state/switchAccount";
import { OtherAccounts } from "./OtherAccounts";
import { useAttempt } from "./useAttempt";

/** The way to another account of this phone, from a page nothing else can be opened on. */
export function SwitchAccounts() {
  const others = useAccount((state) => state.others);
  const [opening, setOpening] = useState<string>();
  const { problem, attempt } = useAttempt();
  if (!others.length) return null;
  return (
    <View className="-mx-3">
      <SectionHeading title="Switch accounts" />
      {problem ? (
        <Text size="meta" tone="danger" className="px-4 pb-2">
          {problem}
        </Text>
      ) : null}
      <OtherAccounts
        accounts={others}
        opening={opening}
        onPress={({ account }) => {
          setOpening(account.id);
          void attempt(() => openAccount(account.id)).then(
            (worked) => !worked && setOpening(undefined),
          );
        }}
      />
    </View>
  );
}
