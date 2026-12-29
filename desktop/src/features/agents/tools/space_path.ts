export const spacePath = (spaceId: string, rest = "") =>
  `/spaces/${encodeURIComponent(spaceId)}${rest}`;
