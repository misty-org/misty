import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ChevronRight, Server, Smartphone } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Field,
  FieldError,
  InlineLink,
  Input,
  LargeTitleHeader,
  PaneLoading,
  QrCode,
  RowGroupStack,
  Separator,
  SettingsRow,
  SettingsSection,
  StackNavigator,
  StackPage,
  Text,
  notify,
  useStack,
  type StackRoute,
} from "@misty/ui";
import { isAllowedServerUrl } from "@/api/client/base_url";
import {
  configuredServerBase,
  currentAPIBase,
  isMistyCloud,
  mistyCloudServer,
  useServerChoice,
} from "@/api/deployment/server_choice";
import {
  ServerSection,
  SignInForm,
  accountCompleteDeviceSignIn,
  accountRegister,
  accountSignIn,
  accountWaitForConfirmation,
  deviceSignInAPI,
  useAuth,
  type DeviceSignInStart,
} from "@/features/account";

export interface MobileAuthFlowProps {
  onSuccess?: () => void;
}

const serverModes = [
  { value: "cloud", label: "Misty Cloud" },
  { value: "custom", label: "Custom server" },
] as const;

function displayHost(apiBase: string): string {
  try {
    return new URL(apiBase).host;
  } catch {
    return apiBase;
  }
}

function MobileRegisterScreen({ onSuccess }: { onSuccess: () => void }) {
  const stack = useStack();
  const { authenticateAccount, transitioning } = useAuth();
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [waitEnded, setWaitEnded] = useState(false);

  useEffect(() => {
    if (!confirming) return;
    const waiting = new AbortController();
    accountWaitForConfirmation(email, password, waiting.signal)
      .then(() => authenticateAccount(() => accountSignIn(email, password)))
      .then(() => onSuccess())
      .catch(() => {
        if (!waiting.signal.aborted) setWaitEnded(true);
      });
    return () => waiting.abort();
  }, [authenticateAccount, confirming, email, onSuccess, password]);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError("");
    const normalizedUsername = username.trim().toLowerCase();
    if (!/^[a-z0-9_]{3,30}$/.test(normalizedUsername)) {
      setError("Username must be 3–30 letters, numbers, or underscores.");
      return;
    }
    setLoading(true);
    try {
      await authenticateAccount(() => accountRegister(normalizedUsername, email, password));
      onSuccess();
    } catch (registerError) {
      if (registerError instanceof Error && registerError.name === "ConfirmEmailSent") {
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

  return (
    <StackPage>
      <LargeTitleHeader title="Create an account" />
      <div className="mx-auto flex w-full max-w-sm flex-col gap-5 px-4 py-4">
        {confirming ? (
          <div className="flex flex-col gap-4">
            <Text wrap role="status" size="control" tone="default" className="m-0">
              {waitEnded
                ? "Misty couldn't sign you in. Open the link in your email, then sign in with your password."
                : `We sent a link to ${email}. Open it to finish creating your account.`}
            </Text>
            <Button type="button" variant="secondary" size="lg" onClick={() => stack?.pop()}>
              Back to sign in
            </Button>
          </div>
        ) : (
          <form className="flex flex-col gap-4" onSubmit={(event) => void handleSubmit(event)}>
            <Field label="Username">
              <Input
                id="mobile-register-username"
                value={username}
                autoComplete="username"
                autoCapitalize="none"
                autoCorrect="off"
                placeholder="misty_user"
                minLength={3}
                maxLength={30}
                pattern="[a-zA-Z0-9_]{3,30}"
                required
                disabled={loading || transitioning}
                onChange={(event) => setUsername(event.target.value)}
              />
            </Field>
            <Field label="Email">
              <Input
                id="mobile-register-email"
                type="email"
                value={email}
                autoComplete="email"
                autoCapitalize="none"
                autoCorrect="off"
                placeholder="you@example.com"
                required
                disabled={loading || transitioning}
                onChange={(event) => setEmail(event.target.value)}
              />
            </Field>
            <Field label="Password">
              <Input
                id="mobile-register-password"
                type="password"
                value={password}
                autoComplete="new-password"
                placeholder="Password"
                required
                disabled={loading || transitioning}
                onChange={(event) => setPassword(event.target.value)}
              />
            </Field>
            {error ? <FieldError message={error} /> : null}
            <Button type="submit" variant="primary" size="lg" disabled={loading || transitioning}>
              Create account
            </Button>
          </form>
        )}
        <Separator />
        <div className="flex justify-center">
          <Text bare size="control" tone="muted">
            Already have an account?{" "}
            <InlineLink onClick={() => stack?.pop()}>Sign in</InlineLink>
          </Text>
        </div>
      </div>
    </StackPage>
  );
}

function MobileServerScreen() {
  const stack = useStack();
  const choice = useServerChoice((state) => state.choice);
  const onCloud = !choice || isMistyCloud(choice);
  const [mode, setMode] = useState<"cloud" | "custom">(onCloud ? "cloud" : "custom");
  const [address, setAddress] = useState(() => (onCloud ? "" : currentAPIBase()));
  const [error, setError] = useState("");

  function applyCloud() {
    setError("");
    useServerChoice.setState({
      loaded: true,
      choice: { mode: "server", url: mistyCloudServer() },
    });
    notify({ message: "Using Misty Cloud." });
    stack?.pop();
  }

  function applyCustom(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError("");
    const normalized = configuredServerBase(address);
    if (!normalized || !isAllowedServerUrl(normalized)) {
      setError("Use your server's https:// domain, such as misty.example.com.");
      return;
    }
    useServerChoice.setState({
      loaded: true,
      choice: { mode: "server", url: normalized },
    });
    notify({ message: `Using ${displayHost(normalized)}.` });
    stack?.pop();
  }

  return (
    <StackPage>
      <LargeTitleHeader title="Server" />
      <RowGroupStack className="px-2 pb-8">
        <SettingsSection>
          <ServerSection />
        </SettingsSection>
        <SettingsSection title="Choose server">
          <SettingsRow label="Server type">
            <ChoiceGroup
              label="Server type"
              value={mode}
              options={[...serverModes]}
              onChange={(value) => {
                setError("");
                setMode(value === "custom" ? "custom" : "cloud");
              }}
            />
          </SettingsRow>
        </SettingsSection>
        <div className="px-2">
          {mode === "cloud" ? (
            <div className="flex flex-col gap-4">
              <Text wrap size="meta" tone="muted" className="m-0">
                Sign in with your Misty Cloud account.
              </Text>
              <Button type="button" variant="primary" size="lg" onClick={applyCloud}>
                Use Misty Cloud
              </Button>
            </div>
          ) : (
            <form className="flex flex-col gap-4" onSubmit={applyCustom}>
              <Field label="Server address" error={error}>
                <Input
                  id="mobile-server-address"
                  type="url"
                  inputMode="url"
                  autoCapitalize="none"
                  autoCorrect="off"
                  placeholder="https://misty.example.com"
                  value={address}
                  onChange={(event) => {
                    setAddress(event.target.value);
                    if (error) setError("");
                  }}
                />
              </Field>
              <Button type="submit" variant="primary" size="lg">
                Use this server
              </Button>
            </form>
          )}
        </div>
      </RowGroupStack>
    </StackPage>
  );
}

function MobilePairDesktopScreen({ onSuccess }: { onSuccess: () => void }) {
  const { authenticateAccount } = useAuth();
  const [attempt, setAttempt] = useState(0);
  const [started, setStarted] = useState<DeviceSignInStart | null>(null);
  const [error, setError] = useState("");
  const [waiting, setWaiting] = useState(true);

  useEffect(() => {
    const controller = new AbortController();
    let active = true;
    setStarted(null);
    setError("");
    setWaiting(true);
    void (async () => {
      try {
        const next = await deviceSignInAPI.start({ name: "Misty Mobile", client: "mobile" });
        if (!active || controller.signal.aborted) return;
        setStarted(next);
        const result = await deviceSignInAPI.wait(next.id, controller.signal);
        if (!active || controller.signal.aborted) return;
        if (result.status === "approved") {
          await authenticateAccount(() => accountCompleteDeviceSignIn());
          onSuccess();
          return;
        }
        setWaiting(false);
        setError(
          result.status === "refused"
            ? "Pairing was declined on desktop."
            : "This pairing code expired. Generate a new code to try again.",
        );
      } catch (cause: unknown) {
        if (!active || controller.signal.aborted) return;
        setWaiting(false);
        setError(
          cause instanceof Error && cause.message
            ? cause.message
            : "Could not start desktop pairing.",
        );
      }
    })();
    return () => {
      active = false;
      controller.abort();
    };
  }, [attempt, authenticateAccount, onSuccess]);

  return (
    <StackPage>
      <LargeTitleHeader title="Pair with desktop" />
      <div className="mx-auto flex w-full max-w-sm flex-col items-center gap-5 px-4 py-4">
        <Text wrap size="control" tone="muted" className="m-0 text-center">
          Open Misty Desktop, go to Mobile, and enter this code or scan the QR code.
        </Text>
        {started ? (
          <div className="flex flex-col items-center gap-3 rounded-lg border border-edge bg-surface p-4">
            <QrCode value={started.verification_url} label="Pair with Misty Desktop" />
            <Text size="body" weight="semibold">
              {started.user_code}
            </Text>
          </div>
        ) : waiting ? (
          <PaneLoading inline label="Starting desktop pairing" />
        ) : null}
        {error ? <FieldError message={error} /> : null}
        {!waiting ? (
          <Button
            type="button"
            variant="primary"
            size="lg"
            onClick={() => setAttempt((n) => n + 1)}
          >
            Generate new code
          </Button>
        ) : null}
      </div>
    </StackPage>
  );
}

function MobileSignInScreen({ onSuccess }: { onSuccess: () => void }) {
  const stack = useStack();
  const [email, setEmail] = useState("");
  const [error, setError] = useState("");
  const choice = useServerChoice((state) => state.choice);
  const serverLabel =
    !choice || isMistyCloud(choice)
      ? "Misty Cloud"
      : displayHost(choice.mode === "server" ? choice.url : currentAPIBase());

  const openRegister = () => {
    stack?.push({
      key: "auth:register",
      title: "Create an account",
      render: () => <MobileRegisterScreen onSuccess={onSuccess} />,
    });
  };

  const openServer = () => {
    stack?.push({
      key: "auth:server",
      title: "Server",
      render: () => <MobileServerScreen />,
    });
  };

  const openPairDesktop = () => {
    stack?.push({
      key: "auth:pair-desktop",
      title: "Pair with desktop",
      render: () => <MobilePairDesktopScreen onSuccess={onSuccess} />,
    });
  };

  return (
    <StackPage>
      <LargeTitleHeader title="Sign in" />
      <div className="mx-auto flex w-full max-w-sm flex-col gap-5 px-4 py-4">
        <SignInForm
          email={email}
          onEmailChange={setEmail}
          error={error}
          onErrorChange={setError}
          onSuccess={onSuccess}
        />
        <Button type="button" variant="secondary" size="lg" onClick={openPairDesktop}>
          <Smartphone aria-hidden="true" />
          Pair with desktop
        </Button>
        <Separator />
        <div className="flex justify-center">
          <Text bare size="control" tone="muted">
            New to Misty?{" "}
            <InlineLink onClick={openRegister}>Create an account</InlineLink>
          </Text>
        </div>
        <SettingsSection>
          <SettingsRow label="Server" description={serverLabel} leading={<Server />}>
            <Button variant="quiet" size="sm" iconEnd={ChevronRight} onClick={openServer}>
              Change
            </Button>
          </SettingsRow>
        </SettingsSection>
      </div>
    </StackPage>
  );
}

export function MobileAuthFlow({ onSuccess }: MobileAuthFlowProps) {
  const handleSuccess = useMemo(() => onSuccess ?? (() => undefined), [onSuccess]);
  const initialRoutes = useMemo<readonly StackRoute[]>(
    () => [
      {
        key: "auth:sign-in",
        title: "Sign in",
        render: () => <MobileSignInScreen onSuccess={handleSuccess} />,
      },
    ],
    [handleSuccess],
  );
  return <StackNavigator label="Account" initialRoutes={initialRoutes} />;
}
