import { EmptyState } from "@misty/ui";

export function NoMatches({ query }: { query: string }) {
  return <EmptyState inline title="No results" line={`Nothing here matches “${query.trim()}”.`} />;
}
