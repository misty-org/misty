import {
  Button,
  HeroPage,
  InlineLink,
  MistyIcon,
  Notice,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { QrCode } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { openLink } from "@/features/account/links";
import { OtherAccounts } from "@/features/account/OtherAccounts";
import { useAttempt } from "@/features/account/useAttempt";
import { useAccount } from "@/state/accountStore";
import { openAccount } from "@/state/switchAccount";
import { mistyCloud, serverName } from "@/state/servers";
import type { Pages } from "@/app/shell/pages";

/** The first page anyone sees. */
export function WelcomeScreen({ navigation }: NativeStackScreenProps<Pages, "Welcome">) {
  const { server, farewell, others } = useAccount();
  const [opening, setOpening] = useState<string>();
  const { problem, attempt } = useAttempt();
  return (
    <HeroPage
      mark={<MistyIcon />}
      title="Misty"
      actions={
        <>
          <Button
            size="lg"
            variant="primary"
            icon={QrCode}
            label="Scan QR code"
            onPress={() => navigation.navigate("ComputerSignIn", { scan: true })}
          />
          <Button
            size="lg"
            variant="quiet"
            label="Use email instead"
            onPress={() => navigation.navigate("SignIn")}
          />
          <Button
            size="lg"
            variant="quiet"
            label={server === mistyCloud ? "Use another server" : serverName(server)}
            accessibilityHint="Changes the server"
            onPress={() => navigation.navigate("Server")}
          />
        </>
      }
      legal={
        <>
          By continuing you agree to the{" "}
          <InlineLink onPress={() => void openLink("terms")}>Terms</InlineLink> and the{" "}
          <InlineLink onPress={() => void openLink("privacy")}>{"Privacy\u00a0policy"}</InlineLink>.
        </>
      }
    >
      {farewell ? <Notice className="mb-5" message={farewell} /> : null}
      {others.length ? (
        <View className="-mx-3 pb-5">
          <SectionHeading title="Saved accounts" />
          {problem ? <Notice tone="error" className="mx-3 mb-2" message={problem} /> : null}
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
      ) : null}
      <Text tone="muted" className="pb-4 text-center">
        On your computer, open Hub, then Devices.
      </Text>
    </HeroPage>
  );
}
