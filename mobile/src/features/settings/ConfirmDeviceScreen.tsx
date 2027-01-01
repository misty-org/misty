import { deviceCheckCode } from "@misty/core/devices/checkCode";
import type { DeviceConfirmationRequest } from "@misty/core/devices/deviceTrustTypes";
import { Button, ButtonPair, Field, GroupRow, Notice, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { View } from "react-native";
import { phoneWord } from "@/app/shell/thisPhone";
import * as engine from "../../../modules/session";
import { confirmationCode, wholeDeviceCode } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { platformName } from "@/features/account/words";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useWatchedDevices } from "@/state/pendingDevices";
import { currentApiBase } from "@/state/server";
import { Waiting } from "@/app/onboarding/Waiting";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

const isPhone = (request: DeviceConfirmationRequest) =>
  request.target_platform === "ios" || request.target_platform === "android";
const nameOf = (request: DeviceConfirmationRequest) => request.target_name || "New device";

/** Says that a device which signed in is the person's own. Until then it can read nothing and start nothing. */
export function ConfirmDeviceScreen({
  navigation,
  route,
}: NativeStackScreenProps<Pages, "ConfirmDevice">) {
  const approveConfirmation = useDeviceTrust((state) => state.approveConfirmation);
  const refuseConfirmation = useDeviceTrust((state) => state.refuseConfirmation);
  const [request] = useWatchedDevices();
  const [typed, setTyped] = useState("");
  const [answer, setAnswer] = useState<boolean>();
  const [done, setDone] = useState<{ name: string; check?: string }>();
  const { busy, problem, attempt, clear } = useAttempt();

  const confirm = () => {
    if (!request || !wholeDeviceCode(typed)) return;
    setAnswer(true);
    void attempt(async () => {
      await approveConfirmation(request, typed);
      if (isPhone(request)) return navigation.goBack();
      const keys = await engine.deviceKeys(currentApiBase());
      setDone({
        name: nameOf(request),
        check: deviceCheckCode(keys.userPresentJkt, keys.backgroundJkt),
      });
    });
  };
  const refuse = () => {
    if (!request) return;
    setAnswer(false);
    void attempt(() => refuseConfirmation(request.id)).then(
      (worked) => worked && navigation.goBack(),
    );
  };

  if (done)
    return (
      <SettingsPage
        title={`${done.name} is confirmed`}
        onBack={navigation.goBack}
        foot={<Button size="lg" variant="primary" label="Done" onPress={navigation.goBack} />}
      >
        <View className="gap-5 px-3">
          <Text className="px-1">{`${done.name} now asks whether this ${phoneWord} may control it. Say yes there only if it shows this check code.`}</Text>
          <Text
            selectable
            mono
            tone="bright"
            weight="medium"
            accessibilityLabel={[...(done.check ?? "")].join(" ")}
            adjustsFontSizeToFit
            numberOfLines={1}
            className="rounded-xl bg-row-hover py-6 text-center text-[24px] leading-[32px] tracking-[1px]"
          >
            {done.check}
          </Text>
        </View>
      </SettingsPage>
    );
  if (!request)
    return (
      <SettingsPage title="Confirm a device" onBack={navigation.goBack}>
        <View className="gap-5 px-3">
          <Text className="px-1">
            Every new device has to be confirmed once before it can see your account.
          </Text>
          <Waiting
            text={
              route.params?.name
                ? `Waiting for ${route.params.name} to ask.`
                : "Waiting for a device to ask."
            }
          />
        </View>
      </SettingsPage>
    );
  return (
    <SettingsPage
      title={`Confirm ${nameOf(request)}?`}
      onBack={navigation.goBack}
      foot={
        <ButtonPair>
          <Button
            size="lg"
            variant="danger"
            label="Refuse"
            busy={busy && answer === false}
            disabled={busy}
            onPress={refuse}
          />
          <Button
            size="lg"
            variant="primary"
            label="Confirm"
            busy={busy && answer === true}
            disabled={busy || !wholeDeviceCode(typed)}
            onPress={confirm}
          />
        </ButtonPair>
      }
    >
      {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
      <RowGroup note="It will reach everything in your account. Refuse it if you didn't sign in there, and it's signed out.">
        <GroupRow label="Device" value={nameOf(request)} />
        <GroupRow label="Kind" value={platformName(request.target_platform)} />
      </RowGroup>
      <View className="px-3">
        <Field
          label="Code it shows now"
          placeholder="XXXX-XXXX"
          value={typed}
          onChangeText={(text) => {
            setTyped(confirmationCode(text));
            clear();
          }}
          autoCapitalize="characters"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="off"
          onSubmitEditing={confirm}
          className="font-mono"
        />
      </View>
    </SettingsPage>
  );
}
