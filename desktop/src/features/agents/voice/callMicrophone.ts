const MICROPHONE_LOCK = "misty-draft-dictation";

/**
 * Keeps the microphone for one call, so a draft's dictation or another window's call can't take it.
 * Gives nothing while something else has it.
 */
export function takeMicrophone(): Promise<(() => void) | undefined> {
  if (!navigator.locks) return Promise.resolve(() => undefined);
  return new Promise((resolve, reject) => {
    navigator.locks
      .request(MICROPHONE_LOCK, { ifAvailable: true }, (lock) => {
        if (!lock) {
          resolve(undefined);
          return undefined;
        }
        return new Promise<void>((release) => resolve(release));
      })
      .catch(reject);
  });
}
