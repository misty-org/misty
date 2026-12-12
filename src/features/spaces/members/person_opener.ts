import { createContext, useContext } from "react";
import type { SpaceMember } from "@/features/spaces/api/dto/member_types";

export const PersonOpenerContext = createContext<((member: SpaceMember) => void) | null>(null);

export function usePersonOpener(): ((member: SpaceMember) => void) | null {
  return useContext(PersonOpenerContext);
}
