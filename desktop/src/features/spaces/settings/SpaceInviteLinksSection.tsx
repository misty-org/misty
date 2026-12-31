import { useCallback, useEffect, useState } from "react";
import { Copy, Link2, Plus, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  IconButton,
  OptionSelect,
  PaneLoading,
  SettingsSection,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { Space } from "@/features/spaces/api/dto/entities";
import type { SpaceInviteLink } from "@misty/work/spaces/onboardingApi";
import { spacesAPI } from "@/features/spaces/api/api";
import { spaceCan, useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";

export function SpaceInviteLinksSection({ space }: { space: Space }) {
  const roles = useSpaceRoles(space.id) ?? [];
  const canAssignRole =
    space.role === "owner" || spaceCan(space, "administrator") || spaceCan(space, "roles.manage");
  const [links, setLinks] = useState<SpaceInviteLink[]>([]);
  const [loading, setLoading] = useState(true);
  const [creating, setCreating] = useState(false);
  const [maxUses, setMaxUses] = useState("0");
  const [expiresHours, setExpiresHours] = useState("168");
  const [roleId, setRoleId] = useState("");
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setLinks(await spacesAPI.inviteLinks(space.id));
    } catch {
      // ignore
    } finally {
      setLoading(false);
    }
  }, [space.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const inviteUrlFor = (code: string) => {
    const origin =
      typeof window !== "undefined" && window.location.origin.startsWith("http")
        ? window.location.origin
        : "https://misty.app";
    return `${origin}/invite/${encodeURIComponent(code)}`;
  };

  const create = async () => {
    if (saving) return;
    setSaving(true);
    try {
      const created = await spacesAPI.createInviteLink(space.id, {
        max_uses: Number(maxUses) || 0,
        expires_in_hours: Number(expiresHours) || 0,
        role_id: roleId || undefined,
      });
      setLinks((current) => [created, ...current]);
      setCreating(false);
      await navigator.clipboard?.writeText(inviteUrlFor(created.code)).catch(() => undefined);
      notify({ message: "Invite link created and copied." });
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not create invite link.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  const revoke = async (link: SpaceInviteLink) => {
    setLinks((current) => current.filter((item) => item.id !== link.id));
    try {
      await spacesAPI.revokeInviteLink(space.id, link.id);
      notify({ message: "Invite link revoked." });
    } catch {
      void load();
      notify({ message: "Could not revoke invite link.", tone: "error" });
    }
  };

  const customRoles = roles.filter((r) => !r.is_default);

  return (
    <>
      <SettingsSection
        title="Invite links"
        action={{ label: "Create link", icon: Plus, onSelect: () => setCreating(true) }}
      >
        {loading ? (
          <PaneLoading label="Loading invite links" inline />
        ) : links.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-3 py-2.5">
            No active invite links
          </Text>
        ) : (
          <div className="flex flex-col gap-1.5 p-2">
            {links.map((link) => (
              <Surface
                key={link.id}
                tone="page"
                radius="md"
                className="flex items-center justify-between gap-2 px-3 py-2"
              >
                <div className="flex min-w-0 flex-col gap-0.5">
                  <div className="flex items-center gap-1.5">
                    <Link2 aria-hidden="true" />
                    <Text size="control" weight="medium" tone="bright">
                      {link.code}
                    </Text>
                    {link.role_name ? <Badge>{link.role_name}</Badge> : null}
                  </div>
                  <Text size="caption" tone="muted">
                    {[
                      link.max_uses > 0
                        ? `${link.uses} / ${link.max_uses} uses`
                        : `${link.uses} uses`,
                      link.expires_at
                        ? `Expires ${new Date(link.expires_at).toLocaleDateString()}`
                        : "Never expires",
                    ].join(", ")}
                  </Text>
                </div>
                <div className="flex items-center gap-1">
                  <IconButton
                    label="Copy invite link"
                    onClick={() =>
                      void navigator.clipboard
                        ?.writeText(inviteUrlFor(link.code))
                        .then(() => notify({ message: "Invite link copied." }))
                    }
                  >
                    <Copy />
                  </IconButton>
                  <IconButton label="Revoke invite link" onClick={() => void revoke(link)}>
                    <Trash2 />
                  </IconButton>
                </div>
              </Surface>
            ))}
          </div>
        )}
      </SettingsSection>

      <Dialog open={creating} onOpenChange={(open) => !saving && setCreating(open)}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Create invite link</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <Field label="Expires after">
              <OptionSelect
                value={expiresHours}
                onValueChange={setExpiresHours}
                options={[
                  { value: "24", label: "24 hours" },
                  { value: "168", label: "7 days" },
                  { value: "720", label: "30 days" },
                  { value: "0", label: "Never" },
                ]}
              />
            </Field>
            <Field label="Max uses">
              <OptionSelect
                value={maxUses}
                onValueChange={setMaxUses}
                options={[
                  { value: "0", label: "Unlimited" },
                  { value: "1", label: "1 use" },
                  { value: "5", label: "5 uses" },
                  { value: "10", label: "10 uses" },
                  { value: "25", label: "25 uses" },
                  { value: "100", label: "100 uses" },
                ]}
              />
            </Field>
            {canAssignRole && customRoles.length > 0 ? (
              <Field label="Assign role on join (optional)">
                <OptionSelect
                  value={roleId}
                  onValueChange={setRoleId}
                  options={[
                    { value: "", label: "No extra role" },
                    ...customRoles.map((r) => ({ value: r.id, label: r.name })),
                  ]}
                />
              </Field>
            ) : null}
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={saving} onClick={() => setCreating(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={saving} onClick={() => void create()}>
              Create link
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
