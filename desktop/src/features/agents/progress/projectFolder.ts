import { createContext } from "react";

/** The folder the conversation works in, which its steps name their files from. */
export const ProjectFolder = createContext<string | undefined>(undefined);
