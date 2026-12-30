import { PermissionsAndroid, Platform } from "react-native";
import { nativeModule } from "../native";

type Native = {
  scan(): Promise<string | null>;
};

const native = nativeModule<Native>("MistyQrScanner");

export type QrScannerErrorCode = "unavailable" | "permission_denied" | "failed";

export class QrScannerError extends Error {
  constructor(
    readonly code: QrScannerErrorCode,
    message: string,
  ) {
    super(message);
    this.name = "QrScannerError";
  }
}

function classifyNativeError(cause: unknown): QrScannerError {
  if (cause instanceof QrScannerError) return cause;
  const rawCode =
    cause && typeof cause === "object" && "code" in cause
      ? String((cause as { code?: unknown }).code ?? "")
      : "";
  const message =
    cause instanceof Error && cause.message.trim()
      ? cause.message.trim()
      : "The camera couldn't scan a QR code. Enter or paste the pairing code instead.";

  if (rawCode === "ERR_CAMERA_DENIED" || /camera access|permission/i.test(message)) {
    return new QrScannerError("permission_denied", message);
  }
  if (rawCode === "ERR_CAMERA_UNAVAILABLE" || /no camera|unavailable/i.test(message)) {
    return new QrScannerError("unavailable", message);
  }
  return new QrScannerError("failed", message);
}

/**
 * Opens the native on-device camera QR scanner. Resolves with the scanned QR string, or `null`
 * if the user dismissed the scanner. Throws `QrScannerError` on denied permission or missing camera.
 */
export async function scanQrCode(): Promise<string | null> {
  if (!native) {
    throw new QrScannerError(
      "unavailable",
      "Camera scanning isn't available in this build. Enter or paste the pairing code below.",
    );
  }
  if (Platform.OS === "android") {
    const answer = await PermissionsAndroid.request(PermissionsAndroid.PERMISSIONS.CAMERA!);
    if (answer !== PermissionsAndroid.RESULTS.GRANTED) {
      throw new QrScannerError(
        "permission_denied",
        "Camera access is off. Allow camera access in this phone's settings, or enter the pairing code below.",
      );
    }
  }
  try {
    const value = await native.scan();
    return typeof value === "string" && value.trim() ? value.trim() : null;
  } catch (cause) {
    throw classifyNativeError(cause);
  }
}
