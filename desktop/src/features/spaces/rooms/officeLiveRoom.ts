import { fromBase64, toBase64 } from "@misty/core/text/base64";
import { useCallback, useEffect, useRef, useState } from "react";
import { openOtRoom, type OtPeer, type OtRoomClient } from "@misty/live";
import { roomTransport } from "@features/spaces/rooms/roomTransport";

export interface OfficeLiveOp {
  kind: "docs" | "sheets" | "slides";
  action: string;
  author: string;
  bytesBase64: string;
  /** The version these bytes were saved as. */
  version?: number;
}

export function useOfficeLiveRoom(
  spaceId: string,
  artifactId: string,
  kind: "docs" | "sheets" | "slides",
  onRemoteBytes: (bytes: Uint8Array, version?: number) => void,
) {
  const [peers, setPeers] = useState<OtPeer[]>([]);
  const roomRef = useRef<OtRoomClient<OfficeLiveOp> | null>(null);
  const onRemoteRef = useRef(onRemoteBytes);
  onRemoteRef.current = onRemoteBytes;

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
          onRemoteOp: (op) => {
            onRemoteRef.current(fromBase64(op.bytesBase64), op.version);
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
    async (bytes: Uint8Array, version: number) => {
      const room = roomRef.current;
      if (!room) return;
      try {
        await room.sendOp({
          kind,
          action: "edit",
          author: "human",
          bytesBase64: toBase64(bytes),
          version,
        });
      } catch {
        // Offline or disconnected; persistence still saves through artifactsAPI.
      }
    },
    [kind],
  );

  return { peers, broadcastBytes };
}
