import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { ProjectPicker } from "./TasksRail";
import type { SpaceProject } from "@misty/work/tasks/task_types";

afterEach(cleanup);

it.each(["Beta", "New project"])(
  "offers only project radios and creation, selecting %s",
  async (label) => {
    const onScope = vi.fn();
    const onNewProject = vi.fn();
    const projects = ["Alpha", "Beta", "Archived"].map(
      (name) =>
        ({
          id: name,
          name,
          archived_at: name === "Archived" ? "2026-12-19" : undefined,
          can_manage: true,
        }) as SpaceProject,
    );
    render(
      <TooltipProvider>
        <ProjectPicker
          spaceId="team"
          scope={{ kind: "project", id: "Alpha" }}
          projects={projects}
          onScope={onScope}
          onNewProject={onNewProject}
        />
      </TooltipProvider>,
    );
    const button = screen.getByRole("button", { name: "Pick a project" });
    expect(button.textContent).toContain("Alpha");
    fireEvent.keyDown(button, { key: "Enter" });
    const radios = await screen.findAllByRole("menuitemradio");
    expect(radios.map((row) => row.getAttribute("aria-checked"))).toEqual(["true", "false"]);
    expect(screen.getAllByRole("menuitem").map((row) => row.textContent)).toEqual(["New project"]);
    fireEvent.click(screen.getByText(label));
    if (label === "Beta") {
      expect(onScope).toHaveBeenCalledWith({ kind: "project", id: "Beta" });
      expect(onNewProject).not.toHaveBeenCalled();
    } else {
      expect(onNewProject).toHaveBeenCalledOnce();
      expect(onScope).not.toHaveBeenCalled();
    }
  },
);
