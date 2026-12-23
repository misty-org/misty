import { isMistyCloud, mistyWebsite, useServerChoice } from "@/api/deployment/server_choice";
import { Button } from "@misty/ui";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import type { FormEvent } from "react";
import { useState } from "react";
import { useAuth } from "@/features/account/AuthContext";
import { AccountAPIError, SecondFactorRequired } from "@/features/account/api/api";
import {
  accountAnswerSecondFactor,
  accountSignIn,
} from "@/features/account/sessions/use_account_store";
import AuthField from "./AuthField";
import AuthMessage from "./AuthMessage";
import AuthSubmitButton from "./AuthSubmitButton";
import GoogleSignInButton from "./GoogleSignInButton";

export default function SignInForm(props: {
  email: string;
  onEmailChange: (email: string) => void;
  error: string;
  onErrorChange: (error: string) => void;
  onSuccess: () => void;
}) {
  const { transitioning, authenticateAccount } = useAuth();
  const [password, setPassword] = useState("");
  const [loading, setLoading] = useState(false);
  const [challenge, setChallenge] = useState("");
  const [code, setCode] = useState("");
  const cloud = useServerChoice((state) => isMistyCloud(state.choice));

  function askForCode(next: string) {
    setCode("");
    props.onErrorChange("");
    setChallenge(next);
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    props.onErrorChange("");
    setLoading(true);
    try {
      await authenticateAccount(() => accountSignIn(props.email, password));
      props.onSuccess();
    } catch (signInError) {
      if (signInError instanceof SecondFactorRequired) askForCode(signInError.challenge);
      else
        props.onErrorChange(
          signInError instanceof Error ? signInError.message : "Could not sign in.",
        );
    } finally {
      setLoading(false);
    }
  }

  async function handleCode(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    props.onErrorChange("");
    setLoading(true);
    try {
      await authenticateAccount(() => accountAnswerSecondFactor(challenge, code));
      props.onSuccess();
    } catch (codeError) {
      if (codeError instanceof AccountAPIError && codeError.code === "second_factor_expired") {
        setChallenge("");
        setPassword("");
      }
      props.onErrorChange(codeError instanceof Error ? codeError.message : "Could not sign in.");
    } finally {
      setLoading(false);
    }
  }

  if (challenge) {
    return (
      <form className="flex flex-col gap-4" onSubmit={handleCode}>
        <AuthField
          id="signin-second-factor"
          label="Code from your authenticator app, or a backup code"
          value={code}
          autoComplete="one-time-code"
          required
          disabled={loading || transitioning}
          onChange={setCode}
        />
        {props.error ? <AuthMessage tone="error" message={props.error} /> : null}
        <AuthSubmitButton idleLabel="Continue" loading={loading} disabled={transitioning} />
        <Button
          type="button"
          variant="quiet"
          size="lg"
          disabled={loading || transitioning}
          onClick={() => {
            setChallenge("");
            setCode("");
            props.onErrorChange("");
          }}
        >
          Cancel
        </Button>
      </form>
    );
  }

  return (
    <form className="flex flex-col gap-4" onSubmit={handleSubmit}>
      <AuthField
        id="signin-email"
        label="Email"
        type="email"
        value={props.email}
        autoComplete="email"
        placeholder="you@example.com"
        required
        disabled={loading || transitioning}
        onChange={props.onEmailChange}
      />
      <div className="flex flex-col gap-2">
        <AuthField
          id="signin-password"
          label="Password"
          type="password"
          value={password}
          autoComplete="current-password"
          placeholder="••••••••"
          required
          disabled={loading || transitioning}
          onChange={setPassword}
        />
        {cloud ? (
          <Button
            type="button"
            variant="quiet"
            size="sm"
            className="self-start"
            onClick={() => void openSystemExternalLink(`${mistyWebsite()}/sign-in`)}
          >
            Forgot your password?
          </Button>
        ) : null}
      </div>
      {props.error ? <AuthMessage tone="error" message={props.error} /> : null}
      <AuthSubmitButton idleLabel="Sign in" loading={loading} disabled={transitioning} />
      <GoogleSignInButton
        disabled={loading || transitioning}
        onBusy={setLoading}
        onError={props.onErrorChange}
        onSecondFactor={askForCode}
        onSuccess={props.onSuccess}
      />
    </form>
  );
}
