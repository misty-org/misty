import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  Field,
  Input,
  LargeTitleHeader,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  StackPage,
  Switch,
  Text,
  notify,
  useStack,
} from "@misty/ui";
import { useUserStore } from "@/features/account";
import {
  spaceCan,
  spaceNavigationName,
  spaceRequest,
  useSpacesStore,
  type Space,
} from "@/features/spaces";
import { openMobilePlace, useMobileNavigation } from "@/mobile/shell/mobile_navigation";

type SpaceSecurity = {
  approve_joins: boolean;
  require_second_factor: boolean;
};

const securityPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/security`;

export function SpaceGeneralSettingsPage({ space }: { space: Space }) {
  const stack = useStack();
  const renameSpace = useSpacesStore((state) => state.renameSpace);
  const deleteSpace = useSpacesStore((state) => state.deleteSpace);
  const hasSecondFactor = useUserStore((state) => Boolean(state.me?.second_factor));
  const canRename = spaceCan(space, "space.rename");
  const canSecurity = spaceCan(space, "administrator");
  const canDelete = space.role === "owner";

  const [name, setName] = useState(space.name);
  const [savingName, setSavingName] = useState(false);
  const [nameError, setNameError] = useState("");

  const [security, setSecurity] = useState<SpaceSecurity | null>(null);
  const [securityError, setSecurityError] = useState("");
  const [savingSecurity, setSavingSecurity] = useState(false);

  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteConfirm, setDeleteConfirm] = useState("");
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState("");

  const loadSecurity = useCallback(() => {
    if (!canSecurity) return;
    setSecurityError("");
    spaceRequest<SpaceSecurity>(securityPath(space.id))
      .then(setSecurity)
      .catch((cause: unknown) =>
        setSecurityError(
          cause instanceof Error ? cause.message : "Couldn’t load security settings.",
        ),
      );
  }, [canSecurity, space.id]);

  useEffect(() => {
    loadSecurity();
  }, [loadSecurity]);

  useEffect(() => {
    setName(space.name);
  }, [space.name]);

  const saveName = async () => {
    const trimmed = name.trim();
    if (!trimmed || trimmed === space.name || savingName) return;
    setSavingName(true);
    setNameError("");
    try {
      await renameSpace(space.id, trimmed);
      notify({ message: "Space name saved." });
    } catch (cause) {
      setNameError(cause instanceof Error ? cause.message : "Couldn’t save Space name.");
    } finally {
      setSavingName(false);
    }
  };

  const updateSecurity = async (patch: Partial<SpaceSecurity>) => {
    if (!security || savingSecurity) return;
    const next = { ...security, ...patch };
    setSecurity(next);
    setSavingSecurity(true);
    try {
      const saved = await spaceRequest<SpaceSecurity>(securityPath(space.id), {
        method: "PUT",
        body: JSON.stringify(next),
      });
      setSecurity(saved);
    } catch (cause) {
      setSecurity(security);
      notify({
        message: cause instanceof Error ? cause.message : "Couldn’t save security settings.",
        tone: "error",
      });
    } finally {
      setSavingSecurity(false);
    }
  };

  const submitDelete = async () => {
    if (deleting || deleteConfirm !== space.name) return;
    setDeleting(true);
    setDeleteError("");
    try {
      await deleteSpace(space.id, deleteConfirm, () => {
        setDeleteOpen(false);
        const fallback = useSpacesStore.getState().spaces.find((item) => item.id !== space.id);
        if (fallback) useMobileNavigation.getState().setActiveSpace(fallback.id);
        else openMobilePlace({ kind: "spaces" });
        stack?.pop();
      });
    } catch (cause) {
      setDeleteError(cause instanceof Error ? cause.message : "Couldn’t delete this Space.");
    } finally {
      setDeleting(false);
    }
  };

  return (
    <StackPage>
      <LargeTitleHeader title="General & security" />
      <RowGroupStack className="px-2 pb-8">
        {canRename ? (
          <SettingsSection title="General">
            <div className="grid gap-2 px-3 py-3">
              <Field label="Space name" error={nameError || undefined}>
                <Input
                  aria-label="Space name"
                  value={name}
                  maxLength={80}
                  onChange={(event) => {
                    setName(event.target.value);
                    setNameError("");
                  }}
                />
              </Field>
              <div className="flex justify-end">
                <Button
                  variant="primary"
                  disabled={savingName || !name.trim() || name.trim() === space.name}
                  onClick={() => void saveName()}
                >
                  Save
                </Button>
              </div>
            </div>
          </SettingsSection>
        ) : null}

        {canSecurity ? (
          <SettingsSection title="Security">
            {security ? (
              <>
                <SettingsRow
                  label="Approve joins"
                  description="An admin approves each invited person before they enter"
                >
                  <Switch
                    aria-label="Approve joins"
                    checked={security.approve_joins}
                    disabled={savingSecurity}
                    onCheckedChange={(checked) => void updateSecurity({ approve_joins: checked })}
                  />
                </SettingsRow>
                <SettingsRow
                  label="Require two-factor authentication"
                  description={
                    hasSecondFactor || security.require_second_factor
                      ? "Members without it can’t open this Space until they turn it on"
                      : "Turn on two-factor authentication in You › Security first"
                  }
                >
                  <Switch
                    aria-label="Require two-factor authentication"
                    checked={security.require_second_factor}
                    disabled={
                      savingSecurity || (!hasSecondFactor && !security.require_second_factor)
                    }
                    onCheckedChange={(checked) =>
                      void updateSecurity({ require_second_factor: checked })
                    }
                  />
                </SettingsRow>
              </>
            ) : securityError ? (
              <ErrorState
                inline
                title="Security settings couldn’t load"
                line={securityError}
                action={{ label: "Try again", variant: "secondary", onClick: loadSecurity }}
              />
            ) : (
              <PaneLoading label="Loading security settings" inline />
            )}
          </SettingsSection>
        ) : null}

        {canDelete ? (
          <SettingsSection title="Danger zone">
            <SettingsRow
              label={`Delete ${spaceNavigationName(space)}`}
              description="Channels, chats, files and agents go for everyone"
            >
              <Button variant="danger" onClick={() => setDeleteOpen(true)}>
                Delete
              </Button>
            </SettingsRow>
          </SettingsSection>
        ) : null}
      </RowGroupStack>

      <Dialog
        open={deleteOpen}
        onOpenChange={(next) => {
          if (deleting) return;
          setDeleteOpen(next);
          if (!next) {
            setDeleteConfirm("");
            setDeleteError("");
          }
        }}
      >
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>{`Delete ${space.name}?`}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-3">
            <Text as="p" size="control" tone="muted" wrap>
              Its channels, chats, files and agents go for everyone. This can’t be undone.
            </Text>
            <Field label="Type the Space’s name" error={deleteError || undefined}>
              <Input
                autoFocus
                autoComplete="off"
                value={deleteConfirm}
                onChange={(event) => {
                  setDeleteConfirm(event.target.value);
                  setDeleteError("");
                }}
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button
              variant="quiet"
              size="lg"
              disabled={deleting}
              onClick={() => setDeleteOpen(false)}
            >
              Cancel
            </Button>
            <Button
              variant="danger"
              size="lg"
              disabled={deleting || deleteConfirm !== space.name}
              onClick={() => void submitDelete()}
            >
              Delete
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </StackPage>
  );
}
