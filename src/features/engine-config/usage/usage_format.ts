export function windowLength(seconds: number): string {
  const hours = Math.max(1, Math.round(seconds / 3600));
  if (hours < 24) return `${hours}-hour`;
  const days = Math.round(hours / 24);
  if (days === 1) return "Daily";
  if (days === 7) return "Weekly";
  if (days >= 28 && days <= 31) return "Monthly";
  if (days % 7 === 0) return `${days / 7}-week`;
  return `${days}-day`;
}
