/** Part of a value that was too large for one message. */
export interface HostPiece {
  piece: number;
  pieces: number;
  data: string;
}

const MOST_PIECES = 4096;

export function pieceOf(data: unknown): HostPiece | null {
  const value = data as Partial<HostPiece> | null;
  return value &&
    typeof value === "object" &&
    typeof value.piece === "number" &&
    typeof value.pieces === "number" &&
    typeof value.data === "string"
    ? (value as HostPiece)
    : null;
}

function bytesOf(base64: string): Uint8Array {
  const binary = atob(base64);
  return Uint8Array.from(binary, (char) => char.charCodeAt(0));
}

/** Puts a value back together from the pieces a computer sent in order. */
export class PieceReader {
  private parts: Uint8Array[] = [];

  /** Answers with the value once its last piece is here, or "broken" when a piece doesn't belong. */
  add({ piece, pieces, data }: HostPiece): { value: unknown } | "broken" | null {
    if (piece !== this.parts.length || pieces > MOST_PIECES || piece >= pieces) return "broken";
    try {
      this.parts.push(bytesOf(data));
      if (this.parts.length < pieces) return null;
      const whole = new Uint8Array(this.parts.reduce((size, part) => size + part.length, 0));
      let at = 0;
      for (const part of this.parts) {
        whole.set(part, at);
        at += part.length;
      }
      this.parts = [];
      return { value: JSON.parse(new TextDecoder().decode(whole)) };
    } catch {
      return "broken";
    }
  }
}
