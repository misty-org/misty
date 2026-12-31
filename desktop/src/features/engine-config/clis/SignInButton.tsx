import { Button } from "@misty-ui/desktop";

export function SignInButton({
  label,
  disabled,
  size,
  widthOf,
  onSignIn,
}: {
  label?: string;
  disabled?: boolean;
  size?: "sm" | "md";
  widthOf?: readonly string[];
  onSignIn: (request: { provider?: string }) => void;
}) {
  return (
    <Button
      size={size}
      widthOf={widthOf}
      aria-label={label}
      disabled={disabled}
      onClick={() => onSignIn({})}
    >
      Sign in
    </Button>
  );
}
