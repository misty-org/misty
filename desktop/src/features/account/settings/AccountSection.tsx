import { accountAPI } from "@/features/account/api/api";
import type { AccountMeResponse } from "@/features/account/api/accountTypes";
import { AccountDeleteDialog } from "@/features/account/export/AccountDeleteDialog";
import { AccountExportDialog } from "@/features/account/export/AccountExportDialog";
import { useAuth } from "@/features/account/sessions/authState";
import { signOutSheetPort } from "@/features/account/accountSeams";
import { openSignInSheet } from "@/features/account/setup/serverSetup";
import { useUserStore } from "@/features/account/sessions/useUserStore";
import {
  Button,
  Input,
  PaneLoading,
  Switch,
  Text,
  Textarea,
  notify,
  useNotice,
} from "@misty-ui/desktop";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { DesktopSettingsNotice, DesktopSettingsRow as Row } from "@/features/settings";
import { AccountBannerRow } from "./AccountBannerRow";
import { AccountPictureRow } from "./AccountPictureRow";

function UsernameRow({ account }: { account: AccountMeResponse }) {
  const [username, setUsername] = useState(account.username);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const next = username.trim();
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (saving || !next || next === account.username) return;
    setSaving(true);
    setError("");
    try {
      const saved = await accountAPI.updateUsername(next);
      setUsername(saved.username);
      useUserStore.getState().patchMe({ username: saved.username });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Your username couldn't be saved.");
    } finally {
      setSaving(false);
    }
  };
  return (
    <Row label="Username">
      <form className="flex min-w-0 items-center gap-2" onSubmit={(event) => void save(event)}>
        <Input
          aria-label="Username"
          autoComplete="username"
          className="w-60 min-w-0"
          value={username}
          disabled={saving}
          onChange={(event) => setUsername(event.target.value)}
        />
        <Button
          type="submit"
          variant="secondary"
          disabled={!next || next === account.username || saving}
        >
          Save
        </Button>
      </form>
    </Row>
  );
}

function AccountValue(props: { children: string }) {
  return (
    <Text bare size="control" tone="muted" className="min-w-0 break-all select-text">
      {props.children}
    </Text>
  );
}

function ProfileFields({ account }: { account: AccountMeResponse }) {
  const [displayName, setDisplayName] = useState(account.display_name ?? "");
  const [pronouns, setPronouns] = useState(account.pronouns ?? "");
  const [aboutMe, setAboutMe] = useState(account.about_me ?? "");
  const [shareActivity, setShareActivity] = useState(Boolean(account.share_activity));

  useEffect(() => {
    setDisplayName(account.display_name ?? "");
    setPronouns(account.pronouns ?? "");
    setAboutMe(account.about_me ?? "");
    setShareActivity(Boolean(account.share_activity));
  }, [account.display_name, account.pronouns, account.about_me, account.share_activity]);

  const commitPatch = async (
    patch: {
      display_name?: string;
      about_me?: string;
      pronouns?: string;
      share_activity?: boolean;
    },
    undoPatch: {
      display_name?: string;
      about_me?: string;
      pronouns?: string;
      share_activity?: boolean;
    },
    label: string,
  ) => {
    try {
      const saved = await accountAPI.updateProfile(patch);
      useUserStore.getState().patchMe(saved);
      notify({
        message: `${label} updated.`,
        action: {
          label: "Undo",
          onSelect: () => {
            void accountAPI
              .updateProfile(undoPatch)
              .then((restored) => useUserStore.getState().patchMe(restored))
              .catch(() => undefined);
          },
        },
      });
    } catch (cause) {
      setDisplayName(account.display_name ?? "");
      setPronouns(account.pronouns ?? "");
      setAboutMe(account.about_me ?? "");
      setShareActivity(Boolean(account.share_activity));
      notify({
        message:
          cause instanceof Error ? cause.message : `Could not update ${label.toLowerCase()}.`,
        tone: "error",
      });
    }
  };

  return (
    <>
      <Row label="Display name" description="Shown across Spaces unless you pick a Space name.">
        <Input
          aria-label="Display name"
          className="w-60 min-w-0"
          maxLength={64}
          placeholder={account.username}
          value={displayName}
          onChange={(event) => setDisplayName(event.target.value)}
          onBlur={() => {
            const next = displayName.trim();
            if (next !== (account.display_name ?? "")) {
              void commitPatch(
                { display_name: next },
                { display_name: account.display_name ?? "" },
                "Display name",
              );
            }
          }}
        />
      </Row>
      <Row label="Pronouns">
        <Input
          aria-label="Pronouns"
          className="w-60 min-w-0"
          maxLength={40}
          placeholder="Optional"
          value={pronouns}
          onChange={(event) => setPronouns(event.target.value)}
          onBlur={() => {
            const next = pronouns.trim();
            if (next !== (account.pronouns ?? "")) {
              void commitPatch(
                { pronouns: next },
                { pronouns: account.pronouns ?? "" },
                "Pronouns",
              );
            }
          }}
        />
      </Row>
      <Row label="About me" description="Shown on your profile card in Spaces.">
        <Textarea
          aria-label="About me"
          className="w-72 min-w-0"
          rows={3}
          maxLength={300}
          placeholder="Tell people a bit about yourself"
          value={aboutMe}
          onChange={(event) => setAboutMe(event.target.value)}
          onBlur={() => {
            const next = aboutMe.trim();
            if (next !== (account.about_me ?? "")) {
              void commitPatch(
                { about_me: next },
                { about_me: account.about_me ?? "" },
                "About me",
              );
            }
          }}
        />
      </Row>
      <Row
        label="Share current activity"
        description="Show 'In a call' or 'Working in Build' beside your status. Project names are never shared."
      >
        <Switch
          aria-label="Share current activity"
          checked={shareActivity}
          onCheckedChange={(checked) => {
            setShareActivity(checked);
            void commitPatch(
              { share_activity: checked },
              { share_activity: Boolean(account.share_activity) },
              "Activity sharing",
            );
          }}
        />
      </Row>
    </>
  );
}

function AccountDetails({ account }: { account: AccountMeResponse }) {
  return (
    <>
      <AccountPictureRow account={account} />
      <AccountBannerRow account={account} />
      <UsernameRow account={account} />
      <ProfileFields account={account} />
      <Row label="Email">
        <AccountValue>{account.email}</AccountValue>
      </Row>
      <Row label="Member since">
        <AccountValue>
          {new Date(account.created_at).toLocaleDateString(undefined, {
            year: "numeric",
            month: "long",
            day: "numeric",
          })}
        </AccountValue>
      </Row>
      <Row label="User ID">
        <AccountValue>{account.id}</AccountValue>
      </Row>
    </>
  );
}

function useShownAccount() {
  const { user } = useAuth();
  const me = useUserStore((state) => state.me);
  return user && me?.id === user.id ? me : null;
}

export function AccountRemovalSection() {
  const account = useShownAccount();
  const { logout } = useAuth();
  const [exporting, setExporting] = useState(false);
  const [deleting, setDeleting] = useState(false);
  if (!account) return null;
  return (
    <>
      <Row label="Export my data" description="Download a copy of your account information.">
        <Button variant="secondary" onClick={() => setExporting(true)}>
          Export…
        </Button>
        <AccountExportDialog
          open={exporting}
          onOpenChange={setExporting}
          email={account.email}
          google={account.provider === "google"}
        />
      </Row>
      <Row label="Sign out" description="Sign out of Misty on this device.">
        <Button
          variant="secondary"
          onClick={() => {
            const openSheet = signOutSheetPort.maybe();
            if (openSheet) openSheet();
            else void logout();
          }}
        >
          Sign out
        </Button>
      </Row>
      <Row label="Delete account" description="Removed after 30 days.">
        <Button variant="danger" onClick={() => setDeleting(true)}>
          Delete…
        </Button>
        <AccountDeleteDialog
          open={deleting}
          onOpenChange={setDeleting}
          email={account.email}
          google={account.provider === "google"}
          onDeleted={() => void logout().catch(() => undefined)}
        />
      </Row>
    </>
  );
}

export function AccountSection() {
  const { user } = useAuth();
  const account = useShownAccount();
  const [failed, setFailed] = useState(false);
  const userId = user?.id;
  const load = useCallback(() => {
    if (!userId) return;
    setFailed(false);
    const matches = (loaded: AccountMeResponse) => loaded.id === userId;
    void accountAPI
      .meCached((saved) => {
        const shown = useUserStore.getState().me;
        if (matches(saved) && shown?.id !== userId) useUserStore.getState().setMe(saved);
      })
      .then((loaded) => {
        if (matches(loaded)) useUserStore.getState().setMe(loaded);
      })
      .catch(() => setFailed(true));
  }, [userId]);
  useEffect(() => {
    load();
  }, [load]);

  if (!user)
    return (
      <Row label="Not signed in">
        <Button variant="secondary" onClick={() => openSignInSheet("account")}>
          Sign in
        </Button>
      </Row>
    );
  if (account) return <AccountDetails key={account.id} account={account} />;
  if (failed)
    return (
      <DesktopSettingsNotice
        action={
          <Button variant="quiet" onClick={load}>
            Retry
          </Button>
        }
      >
        Your account couldn't be loaded.
      </DesktopSettingsNotice>
    );
  return <PaneLoading label="Details" inline />;
}
