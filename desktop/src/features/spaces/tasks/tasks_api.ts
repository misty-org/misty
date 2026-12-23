import { createTasksAPI } from "@misty/work/tasks/tasks_api";
import { spaceRequest } from "@/features/spaces/api/api";

export const tasksAPI = createTasksAPI(spaceRequest);
