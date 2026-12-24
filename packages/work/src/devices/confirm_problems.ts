/** Why a device couldn't be confirmed, from the server's code. */
export const confirmProblems: Record<string, string> = {
  wrong_code: "That isn't the code it shows. Check it and try again.",
  confirmation_locked: "Too many wrong codes. Sign in on that device again to get a new one.",
  confirmation_expired: "That code has ended. Sign in on that device again to get a new one.",
  not_found: "That device isn't waiting anymore. Sign in on it again.",
  invalid_signed_record:
    "This device's signature wasn't accepted. Sign out and in here, then try again.",
  device_revoked: "That device was removed from your account, so it can't be confirmed.",
  device_limit_reached: "Your account has as many devices as it can hold. Remove one first.",
};
