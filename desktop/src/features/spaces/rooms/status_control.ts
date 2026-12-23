export type StatusControl = (patch: Record<string, unknown>) => Promise<unknown>;

let connected: StatusControl | null = null;

/** Presence hands over the control that sets a person's status, for the agent tool that uses it. */
export function connectStatusControl(control: StatusControl) {
  connected = control;
  return () => {
    if (connected === control) connected = null;
  };
}

export const statusControl = (): StatusControl | null => connected;
