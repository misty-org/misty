import { LogIn, LogOut, Pencil, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { DesktopSettingsRow, DesktopSettingsSection } from "@features/settings";
import {
  AgentLogo,
  Button,
  ConfirmDeleteDialog,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  ListRow,
  MenuItem,
  PaneLoading,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Switch,
  TagDot,
  Text,
  notify,
} from "@misty-ui/desktop";
import { SignInDialog } from "@features/agents/engine-config/clis/SignInDialog";
import {
  ACCOUNT_PROFILES_CHANGED_EVENT,
  PROFILE_TONES,
  accountProfilesAPI,
  notifyAccountProfilesChanged,
  profileToneTagColor,
  type AccountProfileView,
  type ProfileTone,
} from "@api/native/accountProfiles";
import { errorText } from "@shared/lib/format";
import { engineName, type ProfileCapableEngineId } from "./engines";

interface ProfileDialogProps {
  engine: ProfileCapableEngineId;
  editing?: AccountProfileView;
  onCreated(profile: AccountProfileView): void;
  onUpdated(): void;
  onClose(): void;
}

function ProfileFormDialog({ engine, editing, onCreated, onUpdated, onClose }: ProfileDialogProps) {
  const display = engineName(engine);
  const [name, setName] = useState(editing?.name ?? "");
  const [tone, setTone] = useState<ProfileTone>(editing?.tone ?? "blue");
  const [shareLocalExtras, setShareLocalExtras] = useState(editing?.shareLocalExtras ?? false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const canShareExtras = !editing && (engine === "claude" || engine === "codex");

  const submit = async () => {
    const trimmed = name.trim();
    if (!trimmed) {
      setError("Enter a name for this account.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      if (editing) {
        await accountProfilesAPI.update(engine, editing.id, { name: trimmed, tone });
        notifyAccountProfilesChanged();
        onUpdated();
        onClose();
      } else {
        const created = await accountProfilesAPI.create({
          engine,
          name: trimmed,
          tone,
          shareLocalExtras: canShareExtras ? shareLocalExtras : false,
        });
        notifyAccountProfilesChanged();
        onCreated(created);
      }
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent aria-describedby={undefined} size="md">
        <DialogHeader>
          <DialogTitle>
            <span className="inline-flex items-center gap-2">
              <AgentLogo agent={engine} name={display} />
              <span>{editing ? "Edit account" : `Add ${display} account`}</span>
            </span>
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <Text size="meta" tone="muted" wrap>
            {editing
              ? "Rename or recolor this account profile. Its sign-in stays on this computer and never syncs."
              : "Creates an isolated sign-in folder on this computer, then launches the CLI login so your default account stays untouched."}
          </Text>
          <Field label="Name">
            <Input
              autoFocus
              placeholder="Work, Personal, Client"
              value={name}
              onChange={(event) => {
                setName(event.target.value);
                setError(null);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  void submit();
                }
              }}
            />
          </Field>
          <Field label="Color">
            <Select value={tone} onValueChange={(value) => setTone(value as ProfileTone)}>
              <SelectTrigger aria-label="Account color">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {PROFILE_TONES.map((option) => (
                  <SelectItem
                    key={option.value}
                    value={option.value}
                    icon={<TagDot color={option.tagColor} label={option.label} />}
                    label={option.label}
                  />
                ))}
              </SelectContent>
            </Select>
          </Field>
          {canShareExtras ? (
            <DesktopSettingsRow
              label="Share local skills and instructions"
              description="Links non-credential skills and rules from your default folder. Account login stays strictly separate."
            >
              <Switch
                aria-label="Share local skills and instructions"
                checked={shareLocalExtras}
                onCheckedChange={setShareLocalExtras}
              />
            </DesktopSettingsRow>
          ) : null}
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={saving || !name.trim()} onClick={() => void submit()}>
            {editing ? "Save" : "Continue"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function profileDescription(profile: AccountProfileView): string {
  const parts: string[] = [];
  if (profile.signedIn === true) parts.push("Signed in");
  else if (profile.signedIn === false) parts.push("Signed out");
  else parts.push("Isolated profile");
  if (profile.detail) parts.push(profile.detail);
  return parts.join(", ");
}

export function AccountProfilesSection({ engine }: { engine: ProfileCapableEngineId }) {
  const display = engineName(engine);
  const [profiles, setProfiles] = useState<AccountProfileView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [dialog, setDialog] = useState<{ editing?: AccountProfileView } | null>(null);
  const [signInTarget, setSignInTarget] = useState<{
    profile: AccountProfileView;
    signOut?: boolean;
  } | null>(null);
  const [pendingDelete, setPendingDelete] = useState<AccountProfileView | null>(null);

  const load = useCallback(async () => {
    try {
      const list = await accountProfilesAPI.list(engine);
      setProfiles(list);
      setError(null);
    } catch (reason) {
      setError(errorText(reason));
      setProfiles([]);
    }
  }, [engine]);

  useEffect(() => {
    void load();
    const onChanged = () => void load();
    window.addEventListener(ACCOUNT_PROFILES_CHANGED_EVENT, onChanged);
    return () => window.removeEventListener(ACCOUNT_PROFILES_CHANGED_EVENT, onChanged);
  }, [load]);

  const checkSignIn = async (profile: AccountProfileView) => {
    setBusyId(profile.id);
    try {
      await accountProfilesAPI.checkSignIn(engine, profile.id);
      notifyAccountProfilesChanged();
      await load();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setBusyId(null);
    }
  };

  const toggleEnabled = async (profile: AccountProfileView, enabled: boolean) => {
    setBusyId(profile.id);
    try {
      await accountProfilesAPI.update(engine, profile.id, { enabled });
      notifyAccountProfilesChanged();
      await load();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setBusyId(null);
    }
  };

  const confirmDelete = async () => {
    if (!pendingDelete) return;
    const target = pendingDelete;
    setPendingDelete(null);
    setBusyId(target.id);
    try {
      await accountProfilesAPI.remove(engine, target.id);
      notifyAccountProfilesChanged();
      await load();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setBusyId(null);
    }
  };

  return (
    <>
      <DesktopSettingsSection
        title="Accounts"
        section="engines-accounts"
        action={{
          label: "Add account",
          icon: Plus,
          showLabel: true,
          onSelect: () => setDialog({}),
        }}
      >
        <DesktopSettingsRow
          label="Local sign-in"
          description={`Default ${display} login on this computer. Extra accounts stay isolated and never sync.`}
          leading={<AgentLogo agent={engine} name={display} />}
        >
          <TagDot color={1} label="Default account" />
        </DesktopSettingsRow>

        {error ? (
          <DesktopSettingsRow label="Couldn't load accounts">
            <Text size="meta" tone="danger">
              {error}
            </Text>
          </DesktopSettingsRow>
        ) : profiles === null ? (
          <PaneLoading label="Reading accounts" inline />
        ) : (
          profiles.map((profile) => {
            const rowBusy = busyId === profile.id;
            return (
              <ListRow
                key={profile.id}
                label={profile.name}
                description={profileDescription(profile)}
                badge={
                  <TagDot
                    color={profileToneTagColor(profile.tone)}
                    label={`${profile.name} color`}
                    hollow={!profile.enabled}
                  />
                }
                trailing={
                  <div className="flex items-center gap-2">
                    {profile.signedIn !== true ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={rowBusy}
                        onClick={() => setSignInTarget({ profile })}
                      >
                        Sign in
                      </Button>
                    ) : null}
                    <Switch
                      aria-label={`Enable ${profile.name}`}
                      checked={profile.enabled}
                      disabled={rowBusy}
                      onCheckedChange={(checked) => void toggleEnabled(profile, checked)}
                    />
                  </div>
                }
                menuLabel={`Actions for ${profile.name}`}
                menu={
                  <>
                    <MenuItem
                      icon={LogIn}
                      label={profile.signedIn ? "Sign in again" : "Sign in"}
                      disabled={rowBusy}
                      onSelect={() => setSignInTarget({ profile })}
                    />
                    <MenuItem
                      icon={RefreshCw}
                      label="Check sign-in"
                      disabled={rowBusy}
                      onSelect={() => void checkSignIn(profile)}
                    />
                    <MenuItem
                      icon={Pencil}
                      label="Edit"
                      disabled={rowBusy}
                      onSelect={() => setDialog({ editing: profile })}
                    />
                    {profile.signedIn ? (
                      <MenuItem
                        icon={LogOut}
                        label="Sign out"
                        disabled={rowBusy}
                        onSelect={() => setSignInTarget({ profile, signOut: true })}
                      />
                    ) : null}
                    <MenuItem
                      icon={Trash2}
                      label="Delete"
                      danger
                      disabled={rowBusy}
                      onSelect={() => setPendingDelete(profile)}
                    />
                  </>
                }
              />
            );
          })
        )}
      </DesktopSettingsSection>

      {dialog ? (
        <ProfileFormDialog
          engine={engine}
          editing={dialog.editing}
          onCreated={(created) => {
            setDialog(null);
            void load();
            setSignInTarget({ profile: created });
          }}
          onUpdated={() => void load()}
          onClose={() => setDialog(null)}
        />
      ) : null}

      <SignInDialog
        request={
          signInTarget
            ? {
                engine,
                profileId: signInTarget.profile.id,
                profileName: signInTarget.profile.name,
                signOut: signInTarget.signOut,
              }
            : null
        }
        onFinished={() => {
          if (signInTarget) {
            void checkSignIn(signInTarget.profile);
          }
        }}
        onClose={() => {
          const target = signInTarget?.profile;
          setSignInTarget(null);
          if (target) {
            void checkSignIn(target);
          } else {
            void load();
          }
        }}
      />

      <ConfirmDeleteDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => (open ? undefined : setPendingDelete(null))}
        title={pendingDelete ? `Delete "${pendingDelete.name}"?` : "Delete account?"}
        what="Removes this account profile and its isolated sign-in folder from this computer. Your default sign-in is not affected."
        onConfirm={() => void confirmDelete()}
      />
    </>
  );
}
