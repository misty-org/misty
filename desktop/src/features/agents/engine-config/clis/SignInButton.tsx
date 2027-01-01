import { Button } from "@misty-ui/desktop";

export function SignInButton({
  label,
  onSignIn,
}: {
  label?: string;
  onSignIn: (request: { provider?: string }) => void;
}) {
  return (
    <Button
      aria-label={label}
      onClick={() => onSignIn({})}
    >
      Sign in
    </Button>
  );
}
