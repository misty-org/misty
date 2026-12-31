import { shellSwitchSpace } from "@/shell/shellNavigationPort";
import { Users } from "lucide-react";
import { useEffect, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";

import { useAuth, useUserStore } from "@/features/account";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceInvitationPreview } from "@/features/spaces/api/dto/entities";
import {
  Button,
  ButtonStack,
  ErrorState,
  PaneLoading,
  PlaceholderIcon,
  Surface,
  Text,
  useNotice,
} from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import {
  blockedBySecondFactor,
  isJoinPending,
  notifyJoinPending,
  notifySecondFactorNeeded,
} from "@/features/spaces/settings/spaceSecurity";

export function SpaceInvitationRedemption() {
  const { token = "" } = useParams();
  const navigate = useNavigate();
  const { user } = useAuth();
  const loadSpaces = useSpacesStore((state) => state.load);
  const [preview, setPreview] = useState<SpaceInvitationPreview | null>(null);
  const [isShareLink, setIsShareLink] = useState(false);
  const [loading, setLoading] = useState(true);
  const [joining, setJoining] = useState(false);
  const [error, setError] = useState("");
  const [readFailed, setReadFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });

  useEffect(() => {
    let active = true;
    setLoading(true);
    setReadFailed(false);
    void spacesAPI
      .invitationPreview(token)
      .then((result) => {
        if (active) {
          setPreview(result);
          setIsShareLink(false);
        }
      })
      .catch(async () => {
        if (typeof spacesAPI.previewInviteLink === "function") {
          try {
            const linkPreview = await spacesAPI.previewInviteLink(token);
            if (active) {
              setPreview({
                space_name: linkPreview.space_name,
                inviter_name: linkPreview.role_name
                  ? `Role: ${linkPreview.role_name}`
                  : "Invite link",
                invited_email: "you",
                member_count: linkPreview.member_count,
                channel_count: linkPreview.channel_count,
                expires_at: linkPreview.expires_at ?? "",
              });
              setIsShareLink(true);
              return;
            }
          } catch {
            // fall through to readFailed
          }
        }
        if (active) setReadFailed(true);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [token, attempt]);

  const join = async () => {
    if (!user || joining) return;
    setJoining(true);
    setError("");
    try {
      const space: unknown = isShareLink
        ? await spacesAPI.redeemInviteLink(token).then((res) => (res.pending ? res : res.space))
        : await spacesAPI.redeemInvitation(token);
      await loadSpaces();
      const name = preview?.space_name ?? "the Space";
      if (isJoinPending(space) || !space || typeof space !== "object" || !("id" in space)) {
        notifyJoinPending(name);
        navigate("/", { replace: true });
        return;
      }
      const spaceId = String(space.id);
      shellSwitchSpace(spaceId);
      navigate(`/spaces/${encodeURIComponent(spaceId)}`, { replace: true });
      if (!useUserStore.getState().me?.second_factor && (await blockedBySecondFactor(spaceId)))
        notifySecondFactorNeeded(name);
    } catch {
      setError(
        "Misty could not accept this invitation. Make sure you are signed in with the invited email.",
      );
    } finally {
      setJoining(false);
    }
  };

  return (
    <Surface tone="page" className="grid h-full place-items-center p-6">
      <div className="w-full max-w-md text-center">
        {loading ? (
          <PaneLoading label="Loading invitation" inline />
        ) : preview ? (
          <>
            <PlaceholderIcon icon={Users} className="mx-auto" />
            <Text as="h1" size="display" tone="bright" weight="semibold" wrap className="mb-0 mt-4">
              Join {preview.space_name}
            </Text>
            <Text as="p" size="page" tone="muted" wrap className="mb-0 mt-2">
              {preview.inviter_name} invited {preview.invited_email} to collaborate in this Space.
            </Text>
            <div className="mt-5 grid gap-2">
              <ButtonStack>
                <Button
                  type="button"
                  variant="primary"
                  size="lg"
                  disabled={joining}
                  onClick={() => void join()}
                >
                  Join Space
                </Button>
              </ButtonStack>
              {user ? (
                <Text as="p" size="meta" tone="muted" wrap className="m-0">
                  Signed in as {user.email}
                </Text>
              ) : null}
            </div>
          </>
        ) : readFailed ? (
          <ErrorState
            inline
            title="This invitation isn't available"
            line="It may have expired or been withdrawn, or Misty couldn't reach the server."
            action={{
              label: "Try again",
              variant: "secondary",
              onClick: () => setAttempt((count) => count + 1),
            }}
          />
        ) : null}
      </div>
    </Surface>
  );
}
