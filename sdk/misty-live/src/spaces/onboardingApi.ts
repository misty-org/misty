import type { SpaceRoleDef } from "./roleTypes";
import type { Space } from "./spaceTypes";
import type { SpaceRequest } from "./spaceRequest";

export interface SpaceInviteLink {
  id: string;
  space_id: string;
  code: string;
  created_by_user_id?: string;
  creator_name?: string;
  role_id?: string;
  role_name?: string;
  channel_ids: string[];
  max_uses: number;
  uses: number;
  expires_at?: string | null;
  created_at: string;
}

export interface SpaceInviteLinkPreview {
  code: string;
  space_id: string;
  space_name: string;
  member_count: number;
  channel_count: number;
  role_name?: string;
  expires_at?: string | null;
}

export interface WelcomeChecklistItem {
  id: string;
  title: string;
  channel_id?: string;
}

export interface SpaceWelcome {
  welcome_message: string;
  checklist: WelcomeChecklistItem[];
  checked_ids: string[];
  dismissed: boolean;
}

export interface OnboardingOption {
  id: string;
  label: string;
  emoji?: string;
  channel_ids: string[];
  role_ids: string[];
}

export interface OnboardingQuestion {
  id: string;
  question: string;
  multiple: boolean;
  required: boolean;
  position: number;
  options: OnboardingOption[];
}

export interface SpaceOnboardingState {
  questions: OnboardingQuestion[];
  completed: boolean;
  self_assignable_roles: SpaceRoleDef[];
  my_role_ids: string[];
  my_joined_channel_ids: string[];
}

export function createSpaceOnboardingAPI(request: SpaceRequest) {
  return {
    inviteLinks: (spaceId: string) =>
      request<{ invite_links: SpaceInviteLink[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/invite-links`,
      ).then((res) => res.invite_links ?? []),
    createInviteLink: (
      spaceId: string,
      input: {
        role_id?: string;
        channel_ids?: string[];
        max_uses?: number;
        expires_in_hours?: number;
      },
    ) =>
      request<{ invite_link: SpaceInviteLink }>(
        `/spaces/${encodeURIComponent(spaceId)}/invite-links`,
        { method: "POST", body: JSON.stringify(input) },
      ).then((res) => res.invite_link),
    revokeInviteLink: (spaceId: string, linkId: string) =>
      request<void>(
        `/spaces/${encodeURIComponent(spaceId)}/invite-links/${encodeURIComponent(linkId)}`,
        { method: "DELETE" },
      ),
    previewInviteLink: (code: string) =>
      request<{ invite: SpaceInviteLinkPreview }>(`/invite-links/${encodeURIComponent(code)}`).then(
        (res) => res.invite,
      ),
    redeemInviteLink: (code: string) =>
      request<{ space?: Space; pending?: boolean }>(`/invite-links/${encodeURIComponent(code)}`, {
        method: "POST",
      }),
    spaceWelcome: (spaceId: string) =>
      request<SpaceWelcome>(`/spaces/${encodeURIComponent(spaceId)}/welcome`),
    setSpaceWelcome: (
      spaceId: string,
      input: { welcome_message: string; checklist: WelcomeChecklistItem[] },
    ) =>
      request<SpaceWelcome>(`/spaces/${encodeURIComponent(spaceId)}/welcome`, {
        method: "PUT",
        body: JSON.stringify(input),
      }),
    updateMyWelcomeProgress: (
      spaceId: string,
      input: { checked_ids: string[]; dismissed?: boolean },
    ) =>
      request<SpaceWelcome>(`/spaces/${encodeURIComponent(spaceId)}/me/welcome`, {
        method: "PUT",
        body: JSON.stringify(input),
      }),
    spaceOnboarding: (spaceId: string) =>
      request<SpaceOnboardingState>(`/spaces/${encodeURIComponent(spaceId)}/onboarding`),
    setSpaceOnboarding: (spaceId: string, questions: OnboardingQuestion[]) =>
      request<SpaceOnboardingState>(`/spaces/${encodeURIComponent(spaceId)}/onboarding`, {
        method: "PUT",
        body: JSON.stringify({ questions }),
      }),
    submitMyOnboarding: (
      spaceId: string,
      input: { option_ids?: string[]; role_ids?: string[]; channel_ids?: string[] },
    ) =>
      request<SpaceOnboardingState>(`/spaces/${encodeURIComponent(spaceId)}/me/onboarding`, {
        method: "POST",
        body: JSON.stringify(input),
      }),
  };
}
