import { createContext, useContext } from "react";
import type { SpaceMember } from "@misty/live/spaces/memberTypes";

export type PersonOpenerTarget = SpaceMember | { user_id: string; name?: string };

export const PersonOpenerContext = createContext<((target: PersonOpenerTarget) => void) | null>(
  null,
);

export function usePersonOpener(): ((target: PersonOpenerTarget) => void) | null {
  return useContext(PersonOpenerContext);
}
