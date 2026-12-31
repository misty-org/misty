import { ButtonStack, FieldError, Text } from "@misty-ui/desktop";
import type { FormEvent } from "react";
import { useEffect, useState } from "react";
import { useAuth } from "@/features/account/AuthContext";
import { ConfirmEmailSent } from "@/features/account/sessions/confirmEmailSent";
import {
  accountRegister,
  accountSignIn,
  accountWaitForConfirmation,
} from "@/features/account/sessions/useAccountStore";
import { passwordProblem } from "@/features/account/sessions/passwordRules";
import {
  emailProblem,
  usernameOf,
  usernameProblem,
} from "@/features/account/sessions/signUpRules";
import AuthField from "./AuthField";
import AuthSubmitButton from "./AuthSubmitButton";
import GoogleSignInButton from "./GoogleSignInButton";
import NewPasswordField from "./NewPasswordField";

export default function RegisterForm(props: { onSuccess: () => void; onConfirming?: () => void }) {
  const { authenticateAccount } = useAuth();
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [left, setLeft] = useState({ username: false, email: false });
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [waitEnded, setWaitEnded] = useState(false);

  useEffect(() => {
    if (!confirming) return;
    props.onConfirming?.();
    const waiting = new AbortController();
    accountWaitForConfirmation(email.trim(), password, waiting.signal)
      .then(() => authenticateAccount(() => accountSignIn(email.trim(), password)))
      .then(() => props.onSuccess())
      .catch(() => {
        if (!waiting.signal.aborted) setWaitEnded(true);
      });
    return () => waiting.abort();
    // Starts once, when the form moves to waiting.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [confirming]);

  const ready = !usernameProblem(username) && !emailProblem(email) && !passwordProblem(password);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError("");
    if (!ready) {
      setLeft({ username: true, email: true });
      return;
    }
    setLoading(true);
    try {
      await authenticateAccount(() =>
        accountRegister(usernameOf(username), email.trim(), password),
      );
      props.onSuccess();
    } catch (registerError) {
      if (registerError instanceof ConfirmEmailSent) {
        setConfirming(true);
        return;
      }
      setError(
        registerError instanceof Error ? registerError.message : "Could not create account.",
      );
    } finally {
      setLoading(false);
    }
  }

  if (confirming) {
    return (
      <Text wrap role="status" size="body" tone="muted" className="m-0">
        {waitEnded
          ? "Misty couldn't sign you in. Open the link in your email, then sign in with your password."
          : `We sent a link to ${email.trim()}. Open it to finish creating your account.`}
      </Text>
    );
  }

  return (
    <form className="flex flex-col gap-4" noValidate onSubmit={handleSubmit}>
      <AuthField
        id="register-username"
        label="Username"
        hint="What others see you as"
        error={left.username && username ? usernameProblem(username) : undefined}
        value={username}
        autoComplete="username"
        autoFocus
        maxLength={30}
        disabled={loading}
        onBlur={() => setLeft((current) => ({ ...current, username: true }))}
        onChange={setUsername}
      />
      <AuthField
        id="register-email"
        label="Email"
        type="email"
        error={left.email && email ? emailProblem(email) : undefined}
        value={email}
        autoComplete="email"
        disabled={loading}
        onBlur={() => setLeft((current) => ({ ...current, email: true }))}
        onChange={setEmail}
      />
      <NewPasswordField
        id="register-password"
        value={password}
        disabled={loading}
        onChange={setPassword}
      />
      <div role="alert" className="empty:hidden">
        <FieldError message={error} />
      </div>
      <ButtonStack>
        <AuthSubmitButton idleLabel="Create account" loading={loading} disabled={!ready} />
      </ButtonStack>
      <GoogleSignInButton
        disabled={loading}
        onBusy={setLoading}
        onError={setError}
        onSuccess={props.onSuccess}
      />
    </form>
  );
}
