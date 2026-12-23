import { requestOpenRoute } from "@/shared/lib/open_route";

export const FILES_ROUTE = "/files";

export const openFilesPage = () => requestOpenRoute(FILES_ROUTE);
