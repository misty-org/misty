import { Button, ChoiceRow, Field, RowGroup, StepPage } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { View } from "react-native";
import { serverAddress } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import { mistyCloud, serverName } from "@/state/servers";
import type { Pages } from "@/app/shell/pages";

/** Which server holds the account. Most people never open this page. */
export function ServerScreen({ navigation }: NativeStackScreenProps<Pages, "Server">) {
  const server = useAccount((state) => state.server);
  const [own, setOwn] = useState(server !== mistyCloud);
  const [typed, setTyped] = useState(server === mistyCloud ? "" : serverName(server));
  const { busy, problem, attempt, clear } = useAttempt();
  const address = serverAddress(typed);
  const save = async () => {
    const next = own ? address : mistyCloud;
    if (!next) return;
    if (await attempt(() => (own ? client.checkServer(next) : undefined))) {
      useAccount.setState({ server: next });
      navigation.goBack();
    }
  };
  return (
    <StepPage
      onBack={navigation.goBack}
      title="Choose a server"
      line="Your account and Spaces are kept there."
      actions={
        <Button
          size="lg"
          variant="primary"
          label="Continue"
          busy={busy}
          disabled={own && !address}
          onPress={() => void save()}
        />
      }
    >
      <View className="gap-5">
        <View className="-mx-3">
          <RowGroup>
            <ChoiceRow
              label={mistyCloud}
              line="Run by Misty"
              selected={!own}
              onPress={() => setOwn(false)}
            />
            <ChoiceRow
              label="Your own server"
              line="Run by you or your company"
              selected={own}
              onPress={() => setOwn(true)}
            />
          </RowGroup>
        </View>
        {own ? (
          <Field
            autoFocus
            label="Address"
            placeholder="misty.example.com"
            hint="Your server's https:// domain"
            value={typed}
            onChangeText={(text) => {
              setTyped(text);
              clear();
            }}
            error={problem}
            keyboardType="url"
            autoCapitalize="none"
            autoCorrect={false}
            spellCheck={false}
            textContentType="URL"
            returnKeyType="go"
            onSubmitEditing={() => void save()}
          />
        ) : null}
      </View>
    </StepPage>
  );
}
