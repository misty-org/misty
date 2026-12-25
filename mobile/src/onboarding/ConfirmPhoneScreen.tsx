import { Button, Icon, StepPage, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ShieldCheck } from "lucide-react-native";
import { client, useAccount } from "@/model/account_store";
import type { Pages } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { Waiting } from "./Waiting";

/** The account is open on another device already, so that one has to say this phone belongs to it too. */
export function ConfirmPhoneScreen({ navigation }: NativeStackScreenProps<Pages, "ConfirmPhone">) {
  const code = useAccount((state) => state.confirming?.code);
  return (
    <StepPage
      icon={<Icon icon={ShieldCheck} size={36} color="cream-bright" />}
      title={`Confirm this ${phoneWord}`}
      line="Misty now asks for this code on a device where you're signed in already. There it's in Settings, under Security."
      actions={
        <>
          <Button size="lg" variant="quiet" label="I don't have my other devices" onPress={() => navigation.navigate("Recovery")} />
          <Button size="lg" variant="quiet" label="Cancel" onPress={client.stopConfirming} />
        </>
      }
    >
      {code ? (
        <Text selectable mono tone="bright" weight="medium" accessibilityLabel={[...code].join(" ")} adjustsFontSizeToFit numberOfLines={1} className="rounded-xl bg-row-hover py-6 text-center text-[34px] leading-[42px] tracking-[2px]">
          {code}
        </Text>
      ) : null}
      <Waiting text="Misty opens here once you've confirmed it there." />
    </StepPage>
  );
}
