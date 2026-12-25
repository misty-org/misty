import { isMistyCloud, mistyWebsite, useServerChoice } from "@/api/deployment/server_choice";
import { Button, ButtonStack, InlineLink, Text } from "@misty/ui";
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
import AuthSubmitButton from "./AuthSubmitButton";
import GoogleSignInButton from "./GoogleSignInButton";

export default function SignInForm(props: {
  email: string;
  onEmailChange: (email: string) => void;
  error: string;
  onErrorChange: (error: string) => void;
  onSuccess: () => void;
  onAskingForCode?: (asking: boolean) => void;
}) {
  const { transitioning, authenticateAccount } = useAuth();
  const [password, setPassword] = useState("");
  const [loading, setLoading] = useState(false);
  const [challenge, setChallenge] = useState("");
  const [code, setCode] = useState("");
  const cloud = useServerChoice((state) => isMistyCloud(state.choice));

  function changeChallenge(next: string) {
    setChallenge(next);
    props.onAskingForCode?.(Boolean(next));
  }

  function askForCode(next: string) {
    setCode("");
    props.onErrorChange("");
    changeChallenge(next);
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
        changeChallenge("");
        setPassword("");
      }
      props.onErrorChange(codeError instanceof Error ? codeError.message : "Could not sign in.");
    } finally {
      setLoading(false);
    }
  }

  if (challenge) {
    return (
      <form key="code" className="flex flex-col gap-4" noValidate onSubmit={handleCode}>
        <AuthField
          id="signin-second-factor"
          label="Code"
          hint="From your authenticator app, or a backup code"
          error={props.error}
          value={code}
          autoComplete="one-time-code"
          autoFocus
          disabled={loading || transitioning}
          onChange={setCode}
        />
        <ButtonStack row>
          <Button
            type="button"
            size="lg"
            disabled={loading || transitioning}
            onClick={() => {
              changeChallenge("");
              setCode("");
              props.onErrorChange("");
            }}
          >
            Cancel
          </Button>
          <AuthSubmitButton
            idleLabel="Continue"
            loading={loading}
            disabled={transitioning || !code.trim()}
          />
        </ButtonStack>
      </form>
    );
  }

  return (
    <form key="password" className="flex flex-col gap-4" noValidate onSubmit={handleSubmit}>
      <AuthField
        id="signin-email"
        label="Email"
        type="email"
        value={props.email}
        autoComplete="email"
        autoFocus={!props.email}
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
          autoFocus={Boolean(props.email)}
          error={props.error}
          disabled={loading || transitioning}
          onChange={setPassword}
        />
        {cloud ? (
          <Text bare size="meta" tone="muted">
            <InlineLink onClick={() => void openSystemExternalLink(`${mistyWebsite()}/sign-in`)}>
              Forgot your password?
            </InlineLink>
          </Text>
        ) : null}
      </div>
      <ButtonStack>
        <AuthSubmitButton
          idleLabel="Sign in"
          loading={loading}
          disabled={transitioning || !props.email.trim() || !password}
        />
      </ButtonStack>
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
