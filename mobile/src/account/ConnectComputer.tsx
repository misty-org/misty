import { Button, Spinner, Text } from "@misty/ui-native";
import { Send } from "lucide-react-native";
import { useEffect } from "react";
import { Share, View } from "react-native";
import { client, useAccount } from "@/model/account_store";
import { links } from "./links";

const steps = ["Open mistysys.com/download on your computer.", "Install Misty and open it.", "Sign in with this account."];

/** How to get Misty onto a computer. It waits, and says so as soon as another one comes online. */
export function ConnectComputer({ onOnline }: { onOnline: (name: string) => void }) {
  useEffect(() => {
    const leaving = new AbortController();
    const already = useAccount.getState().computers?.filter((item) => item.online).map((item) => item.id) ?? [];
    client.computerOnline(already, leaving.signal).then(
      (name) => !leaving.signal.aborted && onOnline(name),
      () => undefined,
    );
    return () => leaving.abort();
  }, [onOnline]);
  return (
    <View className="gap-5">
      <View className="gap-3 px-1">
        {steps.map((step, index) => (
          <View key={step} accessible className="flex-row gap-3">
            <Text tone="muted" weight="medium" className="w-4 tabular-nums">{index + 1}</Text>
            <Text className="min-w-0 flex-1">{step}</Text>
          </View>
        ))}
      </View>
      <Button size="lg" label="Send me the link" icon={Send} onPress={() => void Share.share({ url: links.download })} />
      <View accessible className="flex-row items-center gap-2.5 px-1">
        <Spinner label="Waiting" />
        <Text size="meta" tone="muted" className="min-w-0 flex-1">This page moves on when your computer comes online.</Text>
      </View>
    </View>
  );
}
