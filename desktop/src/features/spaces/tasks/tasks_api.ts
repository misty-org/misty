import { createTasksAPI } from "@misty/work/tasks/tasks_api";
import { spaceRequest } from "@/features/spaces/api/api";

const rawTasksAPI = createTasksAPI(spaceRequest);

export const tasksAPI: typeof rawTasksAPI = {
  ...rawTasksAPI,
  createTask: async (...args) => {
    const created = await rawTasksAPI.createTask(...args);
    if (typeof window !== "undefined" && created) {
      window.dispatchEvent(
        new CustomEvent("misty:task-created", {
          detail: {
            id: created.id,
            key: created.key,
            title: created.title,
          },
        }),
      );
    }
    return created;
  },
};
