import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";

vi.mock("@api/native/sessionImport", () => ({
  listImports: vi.fn(async () => []),
  undoImport: vi.fn(async () => ({ chats: [], folders: [], removed: 0, left: [] })),
}));

import {
  dismissedMigrationCardCount,
  dismissMigrationCard,
  MIGRATION_SURFACE_ORDER,
  MIGRATION_SURFACES,
  recordMigrationBatch,
  registerMigrationUndoHandler,
  restoreAllMigrationCards,
  SidebarMigrationCard,
  useMigrationCardsStore,
  useMigrationHistoryStore,
  useMigrationModalStore,
} from "@features/account/migrations";
import { MigrationsSection } from "@features/settings/sections/MigrationsSection";

beforeEach(() => {
  useMigrationCardsStore.setState({ value: {}, loaded: true } as never);
  useMigrationHistoryStore.setState({ value: [], loaded: true } as never);
  useMigrationModalStore.setState({ openSurface: null, initialSourceId: null });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("Migration system shell", () => {
  it("defines all 7 migration surfaces with distinct marks, copy, and commands", () => {
    expect(MIGRATION_SURFACE_ORDER).toEqual([
      "agents",
      "tasks",
      "automations",
      "calendar",
      "library",
      "browser",
      "social",
    ]);
    for (const surface of MIGRATION_SURFACE_ORDER) {
      const spec = MIGRATION_SURFACES[surface];
      expect(spec.marks.length).toBeGreaterThanOrEqual(2);
      expect(spec.cardTitle).toBeTruthy();
      expect(spec.ctaLabel).toBeTruthy();
    }
  });

  it("persists per-sidebar dismiss state independently and opens the surface modal on click", () => {
    render(
      <TooltipProvider>
        <SidebarMigrationCard surface="tasks" />
        <SidebarMigrationCard surface="calendar" />
      </TooltipProvider>,
    );

    expect(screen.getByText("Bring your tasks to Misty")).toBeTruthy();
    expect(screen.getByText("Bring your calendar to Misty")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Import tasks" }));
    expect(useMigrationModalStore.getState().openSurface).toBe("tasks");

    const dismissButtons = screen.getAllByRole("button", { name: "Dismiss" });
    fireEvent.click(dismissButtons[0]!);

    expect(screen.queryByText("Bring your tasks to Misty")).toBeNull();
    expect(screen.getByText("Bring your calendar to Misty")).toBeTruthy();
    expect(dismissedMigrationCardCount(useMigrationCardsStore.getState().value)).toBe(1);

    restoreAllMigrationCards();
    expect(dismissedMigrationCardCount(useMigrationCardsStore.getState().value)).toBe(0);
  });

  it("restores dismissed cards and runs batch Undo from Settings -> General Migrations section", async () => {
    dismissMigrationCard("tasks");
    dismissMigrationCard("social");
    const undoFn = vi.fn(async () => {});
    const unregister = registerMigrationUndoHandler("tasks", undoFn);
    recordMigrationBatch({
      id: "batch-tasks-1",
      surface: "tasks",
      source: "linear",
      label: "5 tasks into Core",
      itemCount: 5,
      spaceId: "space-1",
    });

    render(
      <TooltipProvider>
        <MigrationsSection />
      </TooltipProvider>,
    );

    expect(screen.getByText("2 sidebar cards currently hidden.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Restore cards" }));
    expect(dismissedMigrationCardCount(useMigrationCardsStore.getState().value)).toBe(0);

    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(undoFn).toHaveBeenCalledTimes(1));
    expect(useMigrationHistoryStore.getState().value[0]?.undone).toBe(true);
    unregister();
  });
});
