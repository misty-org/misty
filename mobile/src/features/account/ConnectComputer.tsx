import { Button, Notice, Spinner, Text } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Send, SquareAsterisk } from "lucide-react-native";
import { useEffect } from "react";
import { Share, View } from "react-native";
import { client, useAccount } from "@/state/accountStore";
import { useWatchedDevices } from "@/state/pendingDevices";
import type { PagesNavigation } from "@/app/shell/pages";
import { links } from "./links";

const steps = [
  "Open mistysys.com/download on your computer.",
  "Install Misty and open it.",
  "Sign in with this account.",
];

/** How to get Misty onto a computer. It waits, and says so as soon as another one comes online. */
export function ConnectComputer({ onOnline }: { onOnline: (name: string) => void }) {
  const navigation = useNavigation<PagesNavigation>();
  useEffect(() => {
    const leaving = new AbortController();
    const already =
      useAccount
        .getState()
        .computers?.filter((item) => item.online)
        .map((item) => item.id) ?? [];
    client.computerOnline(already, leaving.signal).then(
      (name) => !leaving.signal.aborted && onOnline(name),
      () => undefined,
    );
    return () => leaving.abort();
  }, [onOnline]);
  const [asking] = useWatchedDevices();
  return (
    <View className="gap-5">
      {asking ? (
        <Notice
          message={`${asking.target_name || "A new device"} signed in and waits to be confirmed.`}
          action={{ label: "Confirm", onPress: () => navigation.navigate("ConfirmDevice") }}
        />
      ) : null}
      <View className="gap-3 px-1">
        {steps.map((step, index) => (
          <View key={step} accessible className="flex-row gap-3">
            <Text tone="muted" weight="medium" className="w-4 tabular-nums">
              {index + 1}
            </Text>
            <Text className="min-w-0 flex-1">{step}</Text>
          </View>
        ))}
      </View>
      <View className="gap-2">
        <Button
          size="lg"
          label="Send me the link"
          icon={Send}
          onPress={() => void Share.share({ url: links.download })}
        />
        <Button
          size="lg"
          variant="quiet"
          label="Enter a computer's code"
          icon={SquareAsterisk}
          onPress={() => navigation.navigate("ApproveSignIn")}
        />
      </View>
      <View accessible className="flex-row items-center gap-2.5 px-1">
        <Spinner label="Waiting" />
        <Text size="meta" tone="muted" className="min-w-0 flex-1">
          This page moves on when your computer comes online.
        </Text>
      </View>
    </View>
  );
}
