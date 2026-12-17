import { useCallback, useEffect, useRef, useState } from "react";
import { openOtRoom, type OtPeer, type OtRoomClient } from "@misty/sdk";
import { roomTransport } from "@/features/spaces/apps/room_transport";

export interface OfficeLiveOp {
  kind: "docs" | "sheets" | "slides";
  action: string;
  author: string;
  bytesBase64?: string;
  collabWire?: string;
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function base64ToBytes(encoded: string): Uint8Array {
  const binary = atob(encoded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i);
  return out;
}

export function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer;
}

export function useOfficeLiveRoom(
  spaceId: string,
  artifactId: string,
  kind: "docs" | "sheets" | "slides",
  onRemoteBytes: (bytes: Uint8Array) => void,
  onRemoteOp?: (wire: string, seq: number) => void,
) {
  const [peers, setPeers] = useState<OtPeer[]>([]);
  const roomRef = useRef<OtRoomClient<OfficeLiveOp> | null>(null);
  const onRemoteRef = useRef(onRemoteBytes);
  onRemoteRef.current = onRemoteBytes;
  const onRemoteOpRef = useRef(onRemoteOp);
  onRemoteOpRef.current = onRemoteOp;

  useEffect(() => {
    let active = true;
    let room: OtRoomClient<OfficeLiveOp> | null = null;
    void roomTransport()
      .then((transport) => {
        if (!active) return;
        room = openOtRoom<OfficeLiveOp>({
          transport,
          space: spaceId,
          fileId: artifactId,
          participant: `human:${artifactId}`,
          transform: (incoming) => incoming,
          onRemoteOp: (op, seq) => {
            if (op.collabWire && onRemoteOpRef.current) {
              onRemoteOpRef.current(op.collabWire, seq);
              return;
            }
            if (op.bytesBase64) onRemoteRef.current(base64ToBytes(op.bytesBase64));
          },
        });
        roomRef.current = room;
        const refreshPeers = () => {
          if (active && room) setPeers(room.peers());
        };
        room.awareness.on("change", refreshPeers);
        void room.synced.then(() => {
          if (active && room) {
            room.setPresence({ active: true, kind });
            refreshPeers();
          }
        });
      })
      .catch(() => undefined);

    return () => {
      active = false;
      room?.close();
      roomRef.current = null;
    };
  }, [spaceId, artifactId, kind]);

  const broadcastBytes = useCallback(
    async (bytes: Uint8Array, action = "edit") => {
      const room = roomRef.current;
      if (!room) return;
      try {
        await room.sendOp({
          kind,
          action,
          author: "human",
          bytesBase64: bytesToBase64(bytes),
        });
      } catch {
        // Offline or disconnected; persistence still saves through artifactsAPI.
      }
    },
    [kind],
  );

  const broadcastOp = useCallback(
    async (collabWire: string, action = "collab") => {
      const room = roomRef.current;
      if (!room || !collabWire) return;
      try {
        await room.sendOp({
          kind,
          action,
          author: "human",
          collabWire,
        });
      } catch {
        // Offline or disconnected; persistence still saves through artifactsAPI.
      }
    },
    [kind],
  );

  return { peers, broadcastBytes, broadcastOp };
}
