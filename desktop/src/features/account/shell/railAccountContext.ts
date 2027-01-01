import { createContext } from "react";

// Separate module so Vite Fast Refresh on SidebarAccountBar never resets context identity.
export const RailAccountContext = createContext(false);
