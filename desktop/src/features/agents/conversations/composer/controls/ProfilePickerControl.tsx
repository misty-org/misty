import { Settings2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  TagDot,
  Text,
  type ActionBarItem,
  type ActionBarMode,
} from "@misty-ui/desktop";
import { supportsAccountProfiles } from "@misty/agent-kit/engines/engineNames";
import {
  ACCOUNT_PROFILES_CHANGED_EVENT,
  accountProfilesAPI,
  profileToneTagColor,
  type AccountProfileView,
} from "@api/native/accountProfiles";
import { openHubSection } from "@shared/lib/hubRoute";
import { profileIdForEngine, useChatChoices, useComposerChoices } from "./composerChoices";

const LOCAL_ACCOUNT_VALUE = "__local__";

/** Loads enabled managed account profiles for the active engine (Claude, Codex, Grok, Antigravity). */
export function useEngineAccountProfiles(engine: string | undefined): AccountProfileView[] {
  const [profiles, setProfiles] = useState<AccountProfileView[]>([]);
  const supported = Boolean(engine && supportsAccountProfiles(engine));

  useEffect(() => {
    if (!engine || !supported) {
      setProfiles([]);
      return;
    }
    let active = true;
    const load = () => {
      void accountProfilesAPI
        .list(engine)
        .then((list) => {
          if (active) setProfiles(list.filter((item) => item.enabled));
        })
        .catch(() => {
          if (active) setProfiles([]);
        });
    };
    load();
    window.addEventListener(ACCOUNT_PROFILES_CHANGED_EVENT, load);
    return () => {
      active = false;
      window.removeEventListener(ACCOUNT_PROFILES_CHANGED_EVENT, load);
    };
  }, [engine, supported]);

  return profiles;
}

/** Loads and updates the per-chat account profile selection, persisted in local misty.db across restarts. */
export function useChatAccountProfile(
  account: string,
  conversationId: string | undefined,
  engine: string | undefined,
): {
  profileId: string | null;
  selectProfile: (nextProfileId: string | null) => void;
} {
  const choices = useChatChoices(conversationId);
  const supported = Boolean(engine && supportsAccountProfiles(engine));
  const storedFromChoices = profileIdForEngine(choices, engine) ?? null;
  const [dbProfileId, setDbProfileId] = useState<string | null>(null);

  useEffect(() => {
    if (!account || !conversationId || !engine || !supported) {
      setDbProfileId(null);
      return;
    }
    let active = true;
    const load = () => {
      void accountProfilesAPI
        .getChatProfile(account, conversationId, engine)
        .then((bound) => {
          if (!active) return;
          setDbProfileId(bound);
          const current = useComposerChoices.getState().byConversation[conversationId];
          const prev = current?.profileByEngine?.[engine] ?? null;
          if (prev !== bound) {
            const nextMap = { ...(current?.profileByEngine ?? {}) };
            if (bound) nextMap[engine] = bound;
            else delete nextMap[engine];
            useComposerChoices.getState().choose(account, conversationId, {
              profileId: bound ?? "",
              profileByEngine: nextMap,
            });
          }
        })
        .catch(() => undefined);
    };
    load();
    window.addEventListener(ACCOUNT_PROFILES_CHANGED_EVENT, load);
    return () => {
      active = false;
      window.removeEventListener(ACCOUNT_PROFILES_CHANGED_EVENT, load);
    };
  }, [account, conversationId, engine, supported]);

  const selectProfile = useCallback(
    (nextProfileId: string | null) => {
      if (!engine || !supported) return;
      const cleaned = nextProfileId?.trim() || null;
      setDbProfileId(cleaned);
      const state = useComposerChoices.getState();
      const prevMap =
        (conversationId
          ? state.byConversation[conversationId]?.profileByEngine
          : state.draft.profileByEngine) ?? {};
      const nextMap = { ...prevMap };
      if (cleaned) nextMap[engine] = cleaned;
      else delete nextMap[engine];
      state.choose(account, conversationId, {
        profileId: cleaned ?? "",
        profileByEngine: nextMap,
      });
      if (account && conversationId) {
        void accountProfilesAPI
          .setChatProfile(account, conversationId, engine, cleaned)
          .catch(() => undefined);
      }
    },
    [account, conversationId, engine, supported],
  );

  return {
    profileId: storedFromChoices ?? dbProfileId,
    selectProfile,
  };
}

export interface ProfilePickerProps {
  profiles: readonly AccountProfileView[];
  selectedProfileId: string | null;
  onSelect: (profileId: string | null) => void;
  disabled?: boolean;
  mode?: ActionBarMode;
  onManage?: () => void;
}

function ProfileMenuRows({
  profiles,
  selectedValue,
  onSelect,
  onManage,
}: {
  profiles: readonly AccountProfileView[];
  selectedValue: string;
  onSelect: (profileId: string | null) => void;
  onManage: () => void;
}) {
  return (
    <>
      <MenuRadioGroup
        showIcons
        value={selectedValue}
        onValueChange={(value) => onSelect(value === LOCAL_ACCOUNT_VALUE ? null : value)}
      >
        <MenuRadioItem
          value={LOCAL_ACCOUNT_VALUE}
          icon={<TagDot color={1} label="Local sign-in" />}
          label="Local sign-in"
        />
        {profiles.map((profile) => (
          <MenuRadioItem
            key={profile.id}
            value={profile.id}
            icon={<TagDot color={profileToneTagColor(profile.tone)} label={profile.name} />}
            label={profile.name}
            state={
              profile.signedIn === false ? (
                <Text bare size="caption" tone="muted">
                  Signed out
                </Text>
              ) : undefined
            }
          />
        ))}
      </MenuRadioGroup>
      <MenuSeparator />
      <MenuItem icon={Settings2} label="Manage accounts" onSelect={onManage} />
    </>
  );
}

/** Standalone per-chat account profile picker button + dropdown menu. */
export function ProfilePickerControl({
  profiles,
  selectedProfileId,
  onSelect,
  disabled = false,
  mode = "full",
  onManage = () => openHubSection("engines-channels"),
}: ProfilePickerProps) {
  const [open, setOpen] = useState(false);
  if (profiles.length === 0) return null;

  const activeProfile = selectedProfileId
    ? profiles.find((profile) => profile.id === selectedProfileId)
    : undefined;
  const selectedValue = activeProfile ? activeProfile.id : LOCAL_ACCOUNT_VALUE;
  const shownLabel = activeProfile ? activeProfile.name : "Local sign-in";
  const dotColor = activeProfile ? profileToneTagColor(activeProfile.tone) : 1;
  const icon = <TagDot color={dotColor} label={shownLabel} />;

  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      {mode === "icon" ? (
        <MenuTrigger
          label={`Account: ${shownLabel}`}
          iconOnly
          icon={icon}
          disabled={disabled}
          data-composer-control="account-profile"
        />
      ) : (
        <MenuTrigger
          label="Account"
          icon={icon}
          value={shownLabel}
          chevron
          disabled={disabled}
          data-composer-control="account-profile"
        />
      )}
      <DropdownMenuContent align="end" side="top" width="md" data-misty-layer-portal>
        <ProfileMenuRows
          profiles={profiles}
          selectedValue={selectedValue}
          onSelect={onSelect}
          onManage={onManage}
        />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** Builds an ActionBarItem for the composer bar when the active engine has extra sign-in profiles. */
export function profilePickerItem(props: {
  engine: string | undefined;
  profiles: readonly AccountProfileView[];
  selectedProfileId: string | null;
  onSelect: (profileId: string | null) => void;
  disabled?: boolean;
  onManage?: () => void;
}): ActionBarItem | null {
  const {
    engine,
    profiles,
    selectedProfileId,
    onSelect,
    disabled = false,
    onManage = () => openHubSection("engines-channels"),
  } = props;
  if (!engine || !supportsAccountProfiles(engine) || profiles.length === 0) return null;

  const activeProfile = selectedProfileId
    ? profiles.find((profile) => profile.id === selectedProfileId)
    : undefined;
  const selectedValue = activeProfile ? activeProfile.id : LOCAL_ACCOUNT_VALUE;
  const shownLabel = activeProfile ? activeProfile.name : "Local sign-in";
  const dotColor = activeProfile ? profileToneTagColor(activeProfile.tone) : 1;
  const icon = <TagDot color={dotColor} label={shownLabel} />;

  return {
    id: "account-profile",
    icon,
    label: shownLabel,
    priority: 4,
    place: "end",
    disabled,
    menu: (
      <ProfileMenuRows
        profiles={profiles}
        selectedValue={selectedValue}
        onSelect={onSelect}
        onManage={onManage}
      />
    ),
    render: (mode: ActionBarMode) => (
      <ProfilePickerControl
        profiles={profiles}
        selectedProfileId={selectedProfileId}
        onSelect={onSelect}
        disabled={disabled}
        mode={mode}
        onManage={onManage}
      />
    ),
  };
}
