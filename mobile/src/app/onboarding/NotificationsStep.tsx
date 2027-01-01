import { Button, ButtonPair, Icon, StepPage, Text } from "@misty-ui/mobile";
import { AtSign, Bell, Bot, MessageCircle, ShieldCheck, SquareCheck } from "lucide-react-native";
import { View } from "react-native";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import type { StepProps } from "./SetupScreen";

const sent = [
  { icon: AtSign, text: "Someone mentions you in a Space" },
  { icon: MessageCircle, text: "You get a direct message" },
  { icon: SquareCheck, text: "A task is given to you or due" },
  { icon: Bot, text: "An agent needs you or finishes" },
  { icon: ShieldCheck, text: "Your account is signed in somewhere new" },
];

/** Says what will be sent before the phone asks, since it hardly asks twice. */
export function NotificationsStep({ onDone, ...step }: StepProps) {
  const { busy, problem, attempt } = useAttempt();
  const ask = async () => {
    if (await attempt(async () => useAccount.setState({ push: await client.askToNotify() })))
      onDone();
  };
  return (
    <StepPage
      {...step}
      icon={<Icon icon={Bell} size={36} color="cream-bright" />}
      title="Turn on notifications"
      line="Misty can tell you when:"
      actions={
        <ButtonPair>
          <Button size="lg" variant="quiet" label="Not now" disabled={busy} onPress={onDone} />
          <Button
            size="lg"
            variant="primary"
            label="Turn on"
            busy={busy}
            onPress={() => void ask()}
          />
        </ButtonPair>
      }
    >
      <View className="gap-4 px-1">
        {sent.map(({ icon, text }) => (
          <View key={text} accessible className="flex-row items-center gap-3">
            <Icon icon={icon} color="cream-muted" />
            <Text size="body" className="min-w-0 flex-1">
              {text}
            </Text>
          </View>
        ))}
        {problem ? (
          <Text size="meta" tone="danger">
            {problem}
          </Text>
        ) : null}
      </View>
    </StepPage>
  );
}
