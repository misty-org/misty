import { Field, Input } from "@misty-ui/desktop";

export default function AuthField({
  id,
  label,
  type = "text",
  value,
  placeholder,
  autoComplete,
  autoFocus,
  maxLength,
  hint,
  error,
  describedBy,
  disabled,
  onBlur,
  onChange,
}: AuthFieldProps) {
  return (
    <Field label={label} hint={hint} error={error}>
      <Input
        id={id}
        type={type}
        value={value}
        placeholder={placeholder}
        autoComplete={autoComplete}
        autoCapitalize="none"
        autoCorrect="off"
        spellCheck={false}
        autoFocus={autoFocus}
        maxLength={maxLength}
        aria-describedby={describedBy}
        disabled={disabled}
        onBlur={onBlur}
        onChange={(event) => onChange(event.target.value)}
      />
    </Field>
  );
}

interface AuthFieldProps {
  id: string;
  label: string;
  type?: string;
  value: string;
  placeholder?: string;
  autoComplete?: string;
  autoFocus?: boolean;
  maxLength?: number;
  hint?: string;
  error?: string;
  describedBy?: string;
  disabled?: boolean;
  onBlur?: () => void;
  onChange: (value: string) => void;
}
