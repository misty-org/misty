import { Button } from "@misty-ui/mobile";
import { SwitchAccounts } from "@/features/account/SwitchAccounts";
import { client, useAccount } from "@/state/accountStore";
import { usePresenceLock } from "@/state/presenceLock";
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
