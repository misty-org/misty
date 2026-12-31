import { requestOpenRoute } from "@/shared/lib/openRoute";

export const FILES_ROUTE = "/files";

export const openFilesPage = () => requestOpenRoute(FILES_ROUTE);
