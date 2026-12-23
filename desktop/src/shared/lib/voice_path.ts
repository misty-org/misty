export const voicePath = (spaceId: string, channelId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/voice/${encodeURIComponent(channelId)}`;
