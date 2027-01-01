import { Button, Icon, StepPage } from "@misty-ui/mobile";
import * as Haptics from "expo-haptics";
import { Check, Monitor } from "lucide-react-native";
import { useCallback, useState } from "react";
import { ConnectComputer } from "@/features/account/ConnectComputer";
import { phoneWord } from "@/app/shell/thisPhone";
import type { StepProps } from "./SetupScreen";

/** Gets the first computer online. Without one there is nowhere for an agent to run. */
export function ComputerStep({ onDone, ...step }: StepProps) {
  const [computer, setComputer] = useState<string>();
  const online = useCallback((name: string) => {
    void Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success);
    setComputer(name);
  }, []);
  if (computer)
    return (
      <StepPage
        {...step}
        icon={<Icon icon={Check} size={36} color="state-done" />}
        title={`${computer} is connected`}
        line={`Conversations you start on this ${phoneWord} run there.`}
        actions={<Button size="lg" variant="primary" label="Continue" onPress={onDone} />}
      />
    );
  return (
    <StepPage
      {...step}
      icon={<Icon icon={Monitor} size={36} color="cream-bright" />}
      title="Connect a computer"
      line={`Your agents run on your computer, and this ${phoneWord} shows you their work.`}
      actions={<Button size="lg" variant="quiet" label="Later" onPress={onDone} />}
    >
      <ConnectComputer onOnline={online} />
    </StepPage>
  );
}
