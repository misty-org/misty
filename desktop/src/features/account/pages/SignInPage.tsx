import { routes } from "@/shell";
import {
  Avatar,
  AvatarFallback,
  Button,
  ButtonStack,
  FieldError,
  InlineLink,
  ListCard,
  ListRow,
  MenuItem,
  Spinner,
  StepPage,
  Text,
} from "@misty-ui/desktop";
import { Trash2, UserPlus } from "lucide-react";
import { useState } from "react";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { useAuth } from "@/features/account/AuthContext";
import ServerLine from "@/features/account/components/ServerLine";
import { SavedAccountSessionUnavailableError } from "@/features/account/sessions/sessionErrors";
import SignInForm from "@/features/account/components/SignInForm";
import { useFinishSignIn } from "@/features/account/sign-in-sheet/useFinishSignIn";
import type { SavedAccountSession } from "@/features/account/sessions/accountVault";

export default function SignIn() {
  const location = useLocation();
  const navigate = useNavigate();
  const { accounts, user, transitioning, resumeAccount, removeAccount } = useAuth();
  const routeState = location.state as {
    from?: string;
    addingAccount?: boolean;
    reauthenticateEmail?: string;
  } | null;
  const rawFrom = routeState?.from;
  const from =
    rawFrom && !rawFrom.startsWith("/signin") && !rawFrom.startsWith("/register")
      ? rawFrom
      : routes.build;
  const addingAccount = Boolean(routeState?.addingAccount);
  const finishSignIn = useFinishSignIn(from, !user);
  const reauthenticateEmail = routeState?.reauthenticateEmail ?? "";
  const [mode, setMode] = useState<"chooser" | "login">(
    accounts.length > 0 && !reauthenticateEmail ? "chooser" : "login",
  );
  const [email, setEmail] = useState(reauthenticateEmail);
  const [line, setLine] = useState(
    reauthenticateEmail
      ? `Your saved sign-in for ${reauthenticateEmail} has expired. Sign in again to switch to it.`
      : "",
  );
  const [error, setError] = useState("");
  const [askingForCode, setAskingForCode] = useState(false);
  const [busyAccountId, setBusyAccountId] = useState("");

  async function handleSelect(account: SavedAccountSession) {
    if (busyAccountId) return;
    setError("");
    setBusyAccountId(account.id);
    try {
      await resumeAccount(account.id);
      finishSignIn();
    } catch (resumeError) {
      if (resumeError instanceof SavedAccountSessionUnavailableError) {
        setEmail(account.email);
        setMode("login");
        setLine(
          `Your saved sign-in for ${account.email} is no longer available. Please sign in again.`,
        );
      } else {
        const detail =
          resumeError instanceof Error
            ? resumeError.message
            : String(resumeError || "Please try again.");
        setError(`Could not resume this account. ${detail}`);
      }
    } finally {
      setBusyAccountId("");
    }
  }

  async function handleRemove(account: SavedAccountSession) {
    if (busyAccountId) return;
    setBusyAccountId(account.id);
    try {
      await removeAccount(account.id);
      if (accounts.length <= 1) setMode("login");
    } finally {
      setBusyAccountId("");
    }
  }

  if (user && !addingAccount && !transitioning) return <Navigate to={from} replace />;

  const goBack = () => navigate(routes.welcome, { state: location.state });

  if (mode === "chooser") {
    return (
      <StepPage onBack={goBack} title="Choose an account">
        <div className="flex flex-col gap-4">
          <ListCard aria-label="Saved accounts">
            {accounts.map((account) => (
              <li key={account.id}>
                <ListRow
                  label={account.username || account.email}
                  description={account.username ? account.email : undefined}
                  leading={
                    <Avatar size="sm">
                      <AvatarFallback>
                        {accountInitials(account.username || account.email)}
                      </AvatarFallback>
                    </Avatar>
                  }
                  state={
                    busyAccountId === account.id
                      ? { kind: "working", label: "Signing in" }
                      : undefined
                  }
                  disabled={Boolean(busyAccountId) || transitioning}
                  onOpen={() => void handleSelect(account)}
                  menuLabel={`Actions for ${account.email}`}
                  menu={
                    <MenuItem
                      icon={Trash2}
                      label="Remove from this device"
                      onSelect={() => void handleRemove(account)}
                    />
                  }
                />
              </li>
            ))}
          </ListCard>
          {transitioning && !busyAccountId ? (
            <Text bare as="div" tone="muted" className="flex">
              <Spinner label="Updating session" />
            </Text>
          ) : null}
          <div role="alert" className="empty:hidden">
            <FieldError message={error} />
          </div>
          <ButtonStack>
            <Button
              variant="secondary"
              icon={UserPlus}
              size="lg"
              disabled={Boolean(busyAccountId) || transitioning}
              onClick={() => {
                setError("");
                setEmail("");
                setLine("");
                setMode("login");
              }}
            >
              Use another account
            </Button>
          </ButtonStack>
        </div>
      </StepPage>
    );
  }

  return (
    <StepPage
      onBack={askingForCode ? undefined : goBack}
      title={
        askingForCode
          ? "Enter your code"
          : reauthenticateEmail
            ? "Sign in again"
            : addingAccount && user
              ? "Add another account"
              : "Sign in"
      }
      line={askingForCode ? undefined : line}
      foot={
        askingForCode ? undefined : (
          <>
            Don&apos;t have an account?{" "}
            <InlineLink onClick={() => navigate("/register", { state: { from, addingAccount } })}>
              Create one
            </InlineLink>
            <ServerLine />
          </>
        )
      }
    >
      <SignInForm
        email={email}
        onEmailChange={setEmail}
        error={error}
        onErrorChange={setError}
        onSuccess={finishSignIn}
        onAskingForCode={setAskingForCode}
      />
    </StepPage>
  );
}

function accountInitials(text: string): string {
  const parts = text
    .trim()
    .split(/[\s@._-]+/)
    .filter(Boolean);
  const letters = parts
    .slice(0, 2)
    .map((part) => part[0] ?? "")
    .join("");
  return (letters || text.slice(0, 2)).toUpperCase();
}
