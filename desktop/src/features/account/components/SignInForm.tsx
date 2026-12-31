import { isMistyCloud, mistyWebsite, useServerChoice } from "@/api/deployment/serverChoice";
import { Button, ButtonStack, Field, InlineLink, Input, Text, notify } from "@misty-ui/desktop";
import { openSystemExternalLink } from "@/shared/platform/openExternalLink";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { FormEvent } from "react";
import { useEffect, useRef, useState } from "react";
import { useAuth } from "@/features/account/AuthContext";
import { accountAPI, AccountAPIError, SecondFactorRequired } from "@/features/account/api/api";
import { deliverGoogleSignInCode } from "@/features/account/google/googleSignInCode";
import {
  accountAnswerSecondFactor,
  accountEmailCodeSignIn,
  accountOAuthSignIn,
  accountSignIn,
} from "@/features/account/sessions/useAccountStore";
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
  const [emailCodeMode, setEmailCodeMode] = useState(false);
  const [emailCodeSent, setEmailCodeSent] = useState(false);
  const [emailOtp, setEmailOtp] = useState("");
  const [providers, setProviders] = useState<{ github?: boolean; apple?: boolean }>({});
  const [oauthPending, setOauthPending] = useState<"github" | "apple" | null>(null);
  const [oauthAwaitingCode, setOauthAwaitingCode] = useState(false);
  const [oauthCode, setOauthCode] = useState("");
  const oauthController = useRef<AbortController | null>(null);
  const cloud = useServerChoice((state) => isMistyCloud(state.choice));

  useEffect(() => {
    let active = true;
    void accountAPI
      .authProviders()
      .then((res) => {
        if (active) setProviders({ github: res.github, apple: res.apple });
      })
      .catch(() => undefined);
    return () => {
      active = false;
      oauthController.current?.abort();
    };
  }, []);

  async function handleStartEmailCode() {
    props.onErrorChange("");
    setLoading(true);
    try {
      await accountAPI.startEmailCode(props.email.trim());
      setEmailCodeSent(true);
      notify({ message: `Sent a 6-digit sign-in code to ${props.email.trim()}.` });
    } catch (err) {
      props.onErrorChange(err instanceof Error ? err.message : "Could not send a sign-in code.");
    } finally {
      setLoading(false);
    }
  }

  async function handleVerifyEmailCode(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    props.onErrorChange("");
    setLoading(true);
    try {
      await authenticateAccount(() => accountEmailCodeSignIn(props.email.trim(), emailOtp));
      props.onSuccess();
    } catch (err) {
      if (err instanceof SecondFactorRequired) askForCode(err.challenge);
      else props.onErrorChange(err instanceof Error ? err.message : "Could not verify code.");
    } finally {
      setLoading(false);
    }
  }

  async function launchOAuthProvider(provider: "github" | "apple") {
    if (oauthController.current) {
      oauthController.current.abort();
      return;
    }
    const label = provider === "github" ? "GitHub" : "Apple";
    props.onErrorChange("");
    if (
      (provider === "github" && !providers.github) ||
      (provider === "apple" && !providers.apple)
    ) {
      props.onErrorChange(`${label} sign-in is not configured on this server.`);
      return;
    }
    const popup = hasTauriInternals() ? null : window.open("about:blank", "_blank");
    if (!hasTauriInternals() && !popup) {
      props.onErrorChange(`Allow popups to sign in with ${label}.`);
      return;
    }
    if (popup) popup.opener = null;
    const operation = new AbortController();
    oauthController.current = operation;
    setOauthPending(provider);
    setOauthAwaitingCode(false);
    setOauthCode("");
    setLoading(true);
    try {
      const launch = async (url: string) => {
        if (popup) popup.location.replace(url);
        else await openSystemExternalLink(url);
      };
      await authenticateAccount(() =>
        accountOAuthSignIn(provider, launch, operation.signal, () => setOauthAwaitingCode(true)),
      );
      props.onSuccess();
    } catch (err) {
      if (err instanceof SecondFactorRequired) askForCode(err.challenge);
      else if (!operation.signal.aborted) {
        props.onErrorChange(
          err instanceof Error ? err.message : `Could not sign in with ${label}.`,
        );
      }
    } finally {
      popup?.close();
      oauthController.current = null;
      setOauthPending(null);
      setOauthAwaitingCode(false);
      setOauthCode("");
      setLoading(false);
    }
  }

  function submitOAuthCode() {
    if (!deliverGoogleSignInCode(oauthCode)) {
      props.onErrorChange("Enter the 10-character code from your browser.");
    } else {
      props.onErrorChange("");
    }
  }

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

  if (emailCodeMode) {
    return (
      <form
        key="email-code"
        className="flex flex-col gap-4"
        noValidate
        onSubmit={(event) => {
          if (emailCodeSent) void handleVerifyEmailCode(event);
          else {
            event.preventDefault();
            void handleStartEmailCode();
          }
        }}
      >
        <AuthField
          id="signin-email-otp-address"
          label="Email"
          type="email"
          value={props.email}
          autoComplete="email"
          disabled={loading || transitioning || emailCodeSent}
          onChange={props.onEmailChange}
        />
        {emailCodeSent ? (
          <AuthField
            id="signin-email-otp-code"
            label="6-digit code"
            hint="Check your inbox for the code we sent"
            error={props.error}
            value={emailOtp}
            autoComplete="one-time-code"
            autoFocus
            disabled={loading || transitioning}
            onChange={setEmailOtp}
          />
        ) : props.error ? (
          <Text size="meta" tone="danger" wrap>
            {props.error}
          </Text>
        ) : null}
        <ButtonStack row>
          <Button
            type="button"
            size="lg"
            disabled={loading || transitioning}
            onClick={() => {
              setEmailCodeMode(false);
              setEmailCodeSent(false);
              setEmailOtp("");
              props.onErrorChange("");
            }}
          >
            Back
          </Button>
          <AuthSubmitButton
            idleLabel={emailCodeSent ? "Verify & sign in" : "Email me a code"}
            loading={loading}
            disabled={
              transitioning || !props.email.trim() || (emailCodeSent && emailOtp.trim().length < 6)
            }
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
      <ButtonStack>
        <Button
          type="button"
          variant="secondary"
          size="lg"
          disabled={loading || transitioning}
          onClick={() => {
            props.onErrorChange("");
            setEmailCodeMode(true);
            setEmailCodeSent(false);
          }}
        >
          Sign in with emailed code
        </Button>
        <div className="grid grid-cols-2 gap-2">
          <Button
            type="button"
            variant="secondary"
            size="lg"
            disabled={(loading || transitioning) && oauthPending !== "github"}
            onClick={() => void launchOAuthProvider("github")}
          >
            {oauthPending === "github" ? "Cancel GitHub" : "GitHub"}
          </Button>
          <Button
            type="button"
            variant="secondary"
            size="lg"
            disabled={(loading || transitioning) && oauthPending !== "apple"}
            onClick={() => void launchOAuthProvider("apple")}
          >
            {oauthPending === "apple" ? "Cancel Apple" : "Apple"}
          </Button>
        </div>
        {oauthPending && oauthAwaitingCode ? (
          <div className="flex flex-col gap-3">
            <Field label="Code from your browser">
              <Input
                id="oauth-sign-in-code"
                value={oauthCode}
                autoComplete="one-time-code"
                placeholder="ABCDE-FGHJK"
                maxLength={11}
                onChange={(event) => setOauthCode(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key !== "Enter") return;
                  event.preventDefault();
                  submitOAuthCode();
                }}
              />
            </Field>
            <Button type="button" variant="secondary" size="lg" onClick={submitOAuthCode}>
              Finish signing in
            </Button>
          </div>
        ) : null}
      </ButtonStack>
    </form>
  );
}
