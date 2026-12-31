import { useEffect, useMemo, useRef, useState } from "react";

import { personPortrait } from "@/shared/lib/personPortrait";
import { memberPicture } from "@/features/spaces/members/memberPictures";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { goesOn, isSameDay } from "@misty/work/spaces/messageGroups";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { usePicturePreviews } from "@/shared/lib/picturePreviews";
import { readyPicture } from "@/shared/lib/versionedPicture";

interface ChatDisplayRow {
  message: SpaceMessage;
  compact: boolean;
  dateLabel: string;
}

interface MemberAvatarRequest {
  memberId: string;
  version: number;
  spaceVersion: number;
}

export function buildChatDisplayRows(messages: SpaceMessage[]): ChatDisplayRow[] {
  return messages.map((message, index) => {
    const previous = messages[index - 1];
    const beginsDate =
      !previous || !isSameDay(Date.parse(previous.created_at), Date.parse(message.created_at));
    const compact = goesOn(previous && groupedAs(previous), groupedAs(message));
    return {
      message,
      compact,
      dateLabel: beginsDate ? formatChatDateDivider(message.created_at) : "",
    };
  });
}

function formatChatDateDivider(value: string): string {
  return new Intl.DateTimeFormat(undefined, {
    month: "long",
    day: "numeric",
    year: "numeric",
  }).format(new Date(value));
}

const groupedAs = (message: SpaceMessage) => ({
  author: [message.sender_kind, message.sender_user_id || message.sender_name].join(":"),
  at: Date.parse(message.created_at),
  reply: Boolean(message.reply_to_message_id),
});

export function messageSenderOutline(message: SpaceMessage): string | undefined {
  if (message.sender_kind !== "person" || message.origin?.author_avatar_url) return undefined;
  return (
    avatarOutline(message.sender_avatar_decoration) ??
    avatarOutline(message.sender?.avatar_decoration)
  );
}

export function memberOutlineFor(
  outlines: Map<string, string>,
  message: SpaceMessage,
): string | undefined {
  if (message.sender_kind !== "person" || message.origin?.author_avatar_url) return undefined;
  return outlines.get(message.sender_user_id);
}

export function useMemberOutlines(spaceId: string, messages: SpaceMessage[]): Map<string, string> {
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  return useMemo(() => {
    const outlines = new Map<string, string>();
    const known = new Set<string>();
    (members ?? []).forEach((member) => {
      known.add(member.user_id);
      const outline = avatarOutline(member.avatar_decoration);
      if (outline) outlines.set(member.user_id, outline);
    });
    messages.forEach((message) => {
      const userId = message.sender_user_id;
      if (message.sender_kind !== "person" || !userId || known.has(userId)) return;
      if (message.origin?.author_avatar_url) return;
      const outline = messageSenderOutline(message);
      if (outline) outlines.set(userId, outline);
      else outlines.delete(userId);
    });
    return outlines;
  }, [members, messages]);
}

export function useMemberAvatarUrls(
  spaceId: string,
  messages: SpaceMessage[],
): Map<string, string> {
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const avatarRequests = useMemo(() => {
    const versionsByMember = new Map<string, { version: number; spaceVersion: number }>();
    const current = new Map(
      (members ?? []).map(
        (member) =>
          [
            member.user_id,
            { version: member.avatar_version ?? 0, spaceVersion: member.space_avatar_version ?? 0 },
          ] as const,
      ),
    );
    messages.forEach((message) => {
      if (message.sender_kind === "person" && message.sender_user_id) {
        const now = current.get(message.sender_user_id);
        if (now !== undefined) {
          versionsByMember.set(message.sender_user_id, now);
          return;
        }
      }
      if (
        message.sender_kind !== "person" ||
        !message.sender_user_id ||
        message.origin?.author_avatar_url
      ) {
        return;
      }
      const prev = versionsByMember.get(message.sender_user_id);
      versionsByMember.set(message.sender_user_id, {
        version: Math.max(prev?.version ?? 0, message.sender_avatar_version ?? 0),
        spaceVersion: prev?.spaceVersion ?? 0,
      });
    });
    return Array.from(versionsByMember, ([memberId, info]) => ({
      memberId,
      version: info.version,
      spaceVersion: info.spaceVersion,
    })).sort((left, right) => left.memberId.localeCompare(right.memberId));
  }, [members, messages]);
  const avatarRequestKey = useMemo(
    () =>
      avatarRequests
        .map(({ memberId, version, spaceVersion }) => `${memberId}:${version}:${spaceVersion}`)
        .join("|"),
    [avatarRequests],
  );
  const avatarRequestsRef = useRef<MemberAvatarRequest[]>(avatarRequests);
  const [urls, setUrls] = useState<Map<string, string>>(() => new Map());
  const previews = usePicturePreviews();

  avatarRequestsRef.current = avatarRequests;

  useEffect(() => {
    let canceled = false;
    const requests = avatarRequestsRef.current;
    const wanted = new Set(requests.map((request) => request.memberId));
    const known = new Map<string, string>();
    const missing = requests.filter((request) => {
      const key =
        request.spaceVersion > 0
          ? `space-person:${spaceId}:${request.memberId}`
          : `person:${request.memberId}`;
      const ver = request.spaceVersion > 0 ? request.spaceVersion : request.version;
      const url = readyPicture(key, ver);
      if (url === undefined) return true;
      if (url) known.set(request.memberId, url);
      return false;
    });
    setUrls((current) => {
      const next = new Map(current);
      let changed = false;
      known.forEach((url, memberId) => {
        if (next.get(memberId) !== url) {
          next.set(memberId, url);
          changed = true;
        }
      });
      next.forEach((_, memberId) => {
        if (!wanted.has(memberId)) {
          next.delete(memberId);
          changed = true;
        }
      });
      return changed ? next : current;
    });
    missing.forEach((request) => {
      void memberPicture(
        request.memberId,
        request.version,
        request.spaceVersion > 0 ? spaceId : undefined,
        request.spaceVersion,
      ).then((url) => {
        if (canceled || !url) return;
        setUrls((current) =>
          current.get(request.memberId) === url
            ? current
            : new Map(current).set(request.memberId, url),
        );
      });
    });
    return () => {
      canceled = true;
    };
  }, [avatarRequestKey, spaceId]);

  return useMemo(() => {
    const shown = new Map<string, string>();
    const slots = new Map(members?.map((m) => [m.user_id, m.portrait_slot]));
    for (const { memberId, version, spaceVersion } of avatarRequests) {
      const effectiveVer = spaceVersion > 0 ? spaceVersion : version;
      const previewKey =
        spaceVersion > 0 ? `space-person:${spaceId}:${memberId}` : `person:${memberId}`;
      const url =
        previews.get(previewKey) ??
        previews.get(`person:${memberId}`) ??
        (effectiveVer > 0 ? urls.get(memberId) : null) ??
        personPortrait(memberId, slots.get(memberId));
      if (url) shown.set(memberId, url);
    }
    return shown;
  }, [urls, previews, avatarRequests, members, spaceId]);
}
