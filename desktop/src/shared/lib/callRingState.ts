const activeOutgoingRings = new Map<string, string>();

export function noteOutgoingCallRing(
  spaceId: string,
  conversationId: string,
  ringId: string,
): void {
  activeOutgoingRings.set(`${spaceId}:${conversationId}`, ringId);
}

export function takeOutgoingCallRing(spaceId: string, conversationId: string): string | undefined {
  const key = `${spaceId}:${conversationId}`;
  const ringId = activeOutgoingRings.get(key);
  if (ringId) activeOutgoingRings.delete(key);
  return ringId;
}

export function clearOutgoingCallRingById(endedId: string): void {
  for (const [key, ringId] of activeOutgoingRings) {
    if (ringId === endedId) activeOutgoingRings.delete(key);
  }
}
