import { ButtonStack, FieldError } from "@misty-ui/desktop";
import { useState, type FormEvent } from "react";
import { useAuth } from "@/features/account/AuthContext";
import { passwordProblem } from "@/features/account/sessions/passwordRules";
import {
  emailProblem,
  usernameOf,
  usernameProblem,
} from "@/features/account/sessions/signUpRules";
import { accountClaimWithOwnerCode } from "@/features/account/sessions/useAccountStore";
import { errorText } from "@/shared/lib/format";
import AuthField from "./AuthField";
import AuthSubmitButton from "./AuthSubmitButton";
import NewPasswordField from "./NewPasswordField";

/** Makes the account that owns a new server, with the one-time code the server gave. */
export default function OwnerCodeForm(props: {
  code: string;
  onCodeChange: (code: string) => void;
  codeHint: string;
  /** Runs before the account is made, such as moving this device to the new server. */
  prepare: () => Promise<void>;
  onSuccess: () => void;
}) {
  const { authenticateAccount } = useAuth();
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [left, setLeft] = useState({ username: false, email: false });
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const code = props.code.trim();
  const ready =
    Boolean(code) &&
    !usernameProblem(username) &&
    !emailProblem(email) &&
    !passwordProblem(password);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError("");
    if (!ready) {
      setLeft({ username: true, email: true });
      return;
    }
    setLoading(true);
    try {
      await props.prepare();
      await authenticateAccount(() =>
        accountClaimWithOwnerCode({
          code,
          username: usernameOf(username),
          email: email.trim(),
          password,
        }),
      );
      props.onSuccess();
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      setLoading(false);
    }
  }

  return (
    <form className="flex flex-col gap-4" noValidate onSubmit={handleSubmit}>
      <AuthField
        id="owner-code"
        label="Owner code"
        hint={props.codeHint}
        value={props.code}
        autoComplete="off"
        disabled={loading}
        onChange={props.onCodeChange}
      />
      <AuthField
        id="owner-username"
        label="Username"
        hint="What others see you as"
        error={left.username && username ? usernameProblem(username) : undefined}
        value={username}
        autoComplete="username"
        maxLength={30}
        disabled={loading}
        onBlur={() => setLeft((current) => ({ ...current, username: true }))}
        onChange={setUsername}
      />
      <AuthField
        id="owner-email"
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
        id="owner-password"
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
    </form>
  );
}
