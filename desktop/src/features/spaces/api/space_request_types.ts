export type SpaceRequestInit = RequestInit & {
  allowWhileReferenceOnly?: boolean;
  onCached?: (value: never) => void;
};
