import { useAuth } from "@/features/account/sessions/authState";
import AuthField from "@/features/account/components/AuthField";
import NewPasswordField from "@/features/account/components/NewPasswordField";
import { passwordProblem } from "@/features/account/sessions/passwordRules";
import { accountSetFirstPassword } from "@/features/account/sessions/accountPassword";
import { Button, ButtonStack } from "@misty-ui/desktop";
import { useState, type FormEvent } from "react";

export function ChoosePasswordScreen(props: {
  onDone: () => void;
  onBusy: (busy: boolean) => void;
}) {
  const { user } = useAuth();
  const [password, setPassword] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!user) {
      setError("Your session ended. Use a new setup key to sign in again.");
      return;
    }
    if (password !== confirmation) {
      setError("The passwords don't match.");
      return;
    }
    setError("");
    setBusy(true);
    props.onBusy(true);
    try {
      await accountSetFirstPassword(user.id, password);
      props.onDone();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Misty couldn't set that password.");
    } finally {
      setBusy(false);
      props.onBusy(false);
    }
  }

  return (
    <form className="flex flex-col gap-4" noValidate onSubmit={(event) => void submit(event)}>
      <NewPasswordField
        id="first-password"
        value={password}
        autoFocus
        disabled={busy}
        onChange={setPassword}
      />
      <AuthField
        id="first-password-confirm"
        label="Confirm password"
        type="password"
        value={confirmation}
        autoComplete="new-password"
        error={error}
        disabled={busy}
        onChange={setConfirmation}
      />
      <ButtonStack>
        <Button
          type="submit"
          variant="primary"
          size="lg"
          disabled={busy || Boolean(passwordProblem(password)) || !confirmation}
        >
          Continue
        </Button>
      </ButtonStack>
    </form>
  );
}
