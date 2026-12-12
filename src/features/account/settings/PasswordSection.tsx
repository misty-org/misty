import { accountAPI } from "@/features/account/api/api";
import { useAuth } from "@/features/account/sessions/auth_state";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { DesktopSettingsRow as Row } from "@/features/settings";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Button,
  Field,
  FieldError,
  Input,
  notify,
} from "@misty/ui";
import { useEffect, useState } from "react";

export function PasswordSection() {
  const { user } = useAuth();
  const me = useUserStore((state) => state.me);
  const account = user && me?.id === user.id ? me : null;
  const [open, setOpen] = useState(false);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setCurrentPassword("");
    setNewPassword("");
    setConfirmPassword("");
    setError("");
    setSaving(false);
  }, [open]);

  if (!account || account.provider === "google") return null;

  const submit = async () => {
    if (saving) return;
    if (newPassword.length < 8) {
      setError("New password must be at least 8 characters.");
      return;
    }
    if (newPassword !== confirmPassword) {
      setError("New passwords don't match.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await accountAPI.changePassword(currentPassword, newPassword);
      setOpen(false);
      notify({ message: "Password updated." });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Your password couldn't be changed.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Row label="Password" description="Change the password you use to sign in to Misty.">
      <Button variant="secondary" onClick={() => setOpen(true)}>
        Change password…
      </Button>
      <AlertDialog
        open={open}
        onOpenChange={(next) => {
          if (!saving) setOpen(next);
        }}
      >
        <AlertDialogContent className="max-w-sm">
          <AlertDialogHeader>
            <AlertDialogTitle>Change password</AlertDialogTitle>
            <AlertDialogDescription>
              Enter your current password and choose a new one.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <div className="grid gap-3">
            <Field label="Current password">
              <Input
                type="password"
                autoComplete="current-password"
                value={currentPassword}
                disabled={saving}
                onChange={(event) => setCurrentPassword(event.target.value)}
              />
            </Field>
            <Field label="New password">
              <Input
                type="password"
                autoComplete="new-password"
                value={newPassword}
                disabled={saving}
                onChange={(event) => setNewPassword(event.target.value)}
              />
            </Field>
            <Field label="Confirm new password">
              <Input
                type="password"
                autoComplete="new-password"
                value={confirmPassword}
                disabled={saving}
                onChange={(event) => setConfirmPassword(event.target.value)}
              />
            </Field>
            {error ? <FieldError message={error} /> : null}
          </div>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={saving}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={!currentPassword || !newPassword || !confirmPassword}
              loading={saving}
              onClick={(event) => {
                event.preventDefault();
                void submit();
              }}
            >
              Update password
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Row>
  );
}
