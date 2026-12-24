import { ServerError } from "@/model/server";

/** A Space that asks everyone for two-factor said no, since this person doesn't have it on. */
export const needsSecondFactor = (reason: unknown) => reason instanceof ServerError && reason.code === "second_factor_needed";

export const asksForSecondFactor = (space: string) => `${space} asks everyone to use two-factor authentication. Turn it on to open it.`;
export const joinWaits = (space: string) => `Your request to join ${space} waits for an admin’s approval.`;
