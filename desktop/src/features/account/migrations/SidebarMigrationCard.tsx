import { MigrationCard } from "@misty-ui/desktop";
import {
  dismissMigrationCard,
  MIGRATION_SURFACES,
  openMigrationModal,
  useMigrationCardsStore,
  type MigrationSurface,
} from "./migrationSurfaces";

export interface SidebarMigrationCardProps {
  surface: MigrationSurface;
  /** Optional quiet count hint shown beside the card title (e.g. "3 found"). */
  badge?: string;
}

export function SidebarMigrationCard({
  surface,
  badge,
}: SidebarMigrationCardProps) {
  const dismissed = useMigrationCardsStore((state) => state.value[surface] === true);
  if (dismissed) return null;

  const spec = MIGRATION_SURFACES[surface];
  return (
    <div className="shrink-0 px-2 pb-2" data-migration-surface={surface}>
      <MigrationCard
        marks={spec.marks}
        title={spec.cardTitle}
        description={spec.cardDescription}
        ctaLabel={spec.ctaLabel}
        badge={badge}
        onAction={() => openMigrationModal(surface)}
        onDismiss={() => dismissMigrationCard(surface)}
      />
    </div>
  );
}
