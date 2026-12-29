import { Button } from "@misty/ui-native";
import { SwitchAccounts } from "@/account/SwitchAccounts";
import { client, useAccount } from "@/model/account_store";
import { usePresenceLock } from "@/model/presence_lock";
import { SpaceStep } from "./SpaceStep";

/** Everything in Misty is in a Space, so someone who is in none makes or joins one before anything else opens. */
export function FirstSpaceScreen() {
  const forget = useAccount((state) => state.forget);
  // The app opens by itself once the server says there is a Space.
  return (
    <SpaceStep steps={1} current={0} onDone={() => undefined}>
      <SwitchAccounts />
      <Button
        variant="quiet"
        label="Sign out"
        className="self-start"
        onPress={() => {
          void client.signOut();
          usePresenceLock.getState().reset();
          forget();
        }}
      />
    </SpaceStep>
  );
}
