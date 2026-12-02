import { routes } from "@/app/shell";
import {
  Avatar,
  AvatarFallback,
  Button,
  InlineLink,
  ListCard,
  ListRow,
  MenuItem,
  Spinner,
  Text,
} from "@misty/ui";
import { Trash2, UserPlus } from "lucide-react";
import { useState } from "react";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { useAuth } from "@/features/account/AuthContext";
import { SavedAccountSessionUnavailableError } from "@/features/account/sessions/session_errors";
import AuthCard from "@/features/account/components/AuthCard";
import AuthMessage from "@/features/account/components/AuthMessage";
import AuthShell from "@/features/account/components/AuthShell";
import SignInForm from "@/features/account/components/SignInForm";
import { ServerStep, useNeedsServer } from "@/features/account/setup/ServerStep";
import { useFinishSignIn } from "@/features/account/sign-in-sheet/use_finish_sign_in";
import type { SavedAccountSession } from "@/features/account/sessions/account_vault";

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
      : routes.agents;
  const addingAccount = Boolean(routeState?.addingAccount);
  const finishSignIn = useFinishSignIn(from, !user);
  const needsServer = useNeedsServer();
  const reauthenticateEmail = routeState?.reauthenticateEmail ?? "";
  const [mode, setMode] = useState<"chooser" | "login">(
    accounts.length > 0 && !reauthenticateEmail ? "chooser" : "login",
  );
  const [email, setEmail] = useState(reauthenticateEmail);
  const [error, setError] = useState(
    reauthenticateEmail
      ? `Your saved sign-in for ${reauthenticateEmail} has expired. Sign in again to switch to it.`
      : "",
  );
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
        setError(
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

  if (needsServer) {
    return (
      <AuthShell title="Sign in to Misty">
        <AuthCard>
          <ServerStep />
        </AuthCard>
      </AuthShell>
    );
  }

  if (mode === "chooser") {
    return (
      <AuthShell title="Choose an account">
        <AuthCard>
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
                        label="Remove from this computer"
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
            {error ? <AuthMessage tone="error" message={error} /> : null}
            <Button
              variant="secondary"
              icon={UserPlus}
              size="lg"
              disabled={Boolean(busyAccountId) || transitioning}
              onClick={() => {
                setError("");
                setEmail("");
                setMode("login");
              }}
            >
              Use another account
            </Button>
          </div>
        </AuthCard>
      </AuthShell>
    );
  }

  return (
    <AuthShell
      title={
        reauthenticateEmail
          ? "Sign in again"
          : addingAccount && user
            ? "Add another account"
            : "Welcome back"
      }
    >
      <AuthCard
        footer={
          <Text bare size="control" tone="muted">
            Don&apos;t have an account?{" "}
            <InlineLink onClick={() => navigate("/register", { state: { from, addingAccount } })}>
              Create one
            </InlineLink>
          </Text>
        }
      >
        <SignInForm
          email={email}
          onEmailChange={setEmail}
          error={error}
          onErrorChange={setError}
          onSuccess={finishSignIn}
        />
      </AuthCard>
    </AuthShell>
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
