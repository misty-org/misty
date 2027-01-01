import { Button, ButtonPair, Field, GroupRow, Notice, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { View } from "react-native";
import { deviceCode, wholeDeviceCode } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { client } from "@/state/accountStore";
import type { SignInRequest } from "@/state/accountTypes";
import { requirePresenceStepUp } from "@/state/presenceLock";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** Lets another device in: the code it shows is typed here, then what it is, then yes or no. */
export function ApproveSignInScreen({
  navigation,
}: NativeStackScreenProps<Pages, "ApproveSignIn">) {
  const [code, setCode] = useState("");
  const [request, setRequest] = useState<SignInRequest>();
  const [answer, setAnswer] = useState<boolean>();
  const { busy, problem, attempt, clear } = useAttempt();
  const find = () =>
    wholeDeviceCode(code) && void attempt(async () => setRequest(await client.signInRequest(code)));
  const reply = async (approve: boolean) => {
    setAnswer(approve);
    if (
      await attempt(async () => {
        if (approve) {
          await requirePresenceStepUp(`Confirm signing in ${request?.device ?? "this device"}`);
        }
        await client.answerSignIn(code, approve);
      })
    ) {
      if (approve) navigation.replace("ConfirmDevice", { name: request?.device });
      else navigation.goBack();
    }
  };
  if (request)
    return (
      <SettingsPage
        title="Sign in this device?"
        onBack={() => {
          setRequest(undefined);
          clear();
        }}
        foot={
          <ButtonPair>
            <Button
              size="lg"
              variant="danger"
              label="Refuse"
              busy={busy && answer === false}
              disabled={busy}
              onPress={() => void reply(false)}
            />
            <Button
              size="lg"
              variant="primary"
              label="Sign it in"
              busy={busy && answer === true}
              disabled={busy}
              onPress={() => void reply(true)}
            />
          </ButtonPair>
        }
      >
        {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
        <RowGroup note="It will reach everything in your account. Refuse it if you didn't start this.">
          <GroupRow label="Device" value={request.device} />
          <GroupRow label="Code" value={request.code} />
        </RowGroup>
      </SettingsPage>
    );
  return (
    <SettingsPage
      title="Sign in another device"
      onBack={navigation.goBack}
      foot={
        <Button
          size="lg"
          variant="primary"
          label="Continue"
          busy={busy}
          disabled={!wholeDeviceCode(code)}
          onPress={find}
        />
      }
    >
      <View className="gap-5 px-3">
        <Text className="px-1">
          Choose to sign in with a code on the other device, then type the code it shows.
        </Text>
        <Field
          autoFocus
          label="Code"
          placeholder="XXXX-XXXX"
          value={code}
          onChangeText={(text) => {
            setCode(deviceCode(text));
            clear();
          }}
          error={problem}
          autoCapitalize="characters"
          autoCorrect={false}
          spellCheck={false}
          autoComplete="off"
          onSubmitEditing={find}
          className="font-mono"
        />
      </View>
    </SettingsPage>
  );
}
