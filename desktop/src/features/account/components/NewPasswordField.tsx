import { RuleChecklist } from "@misty-ui/desktop";
import { passwordRules, passwordTooLong } from "@/features/account/sessions/passwordRules";
import AuthField from "./AuthField";

export default function NewPasswordField(props: {
  id: string;
  value: string;
  disabled?: boolean;
  autoFocus?: boolean;
  onChange: (value: string) => void;
}) {
  const rulesId = `${props.id}-rules`;
  return (
    <div className="grid gap-2">
      <AuthField
        {...props}
        label="Password"
        type="password"
        autoComplete="new-password"
        describedBy={rulesId}
        error={passwordTooLong(props.value)}
      />
      <RuleChecklist id={rulesId} label="Password rules" rules={passwordRules(props.value)} />
    </div>
  );
}
