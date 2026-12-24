import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { useShallow } from "zustand/react/shallow";
import { canManageSpaceLifecycle } from "@misty/work/spaces/space_lifecycle";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { defaultSpaceRoute } from "@/features/spaces/routes/default_space_route";
import { errorText } from "@/shared/lib/format";

export function useSpaceLifecycleActions(spaceId: string) {
  const navigate = useNavigate();
  const { space, error, leaveSpace, deleteSpace, clearError } = useSpacesStore(
    useShallow((state) => ({
      space: state.spaces.find((item) => item.id === spaceId),
      error: state.error,
      leaveSpace: state.leaveSpace,
      deleteSpace: state.deleteSpace,
      clearError: state.clearError,
    })),
  );
  const [leaveOpen, setLeaveOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteConfirmation, setDeleteConfirmation] = useState("");
  const [dangerBusy, setDangerBusy] = useState(false);
  const isOwner = space?.role === "owner";
  const canLeave = !isOwner && canManageSpaceLifecycle(space, "leave");
  const canDelete = isOwner && canManageSpaceLifecycle(space, "delete");
  const openFallbackSpace = () => {
    const remaining = useSpacesStore.getState().spaces.filter((item) => item.id !== spaceId);
    const fallback = remaining[0];
    navigate(fallback ? defaultSpaceRoute(fallback.id) : "/spaces", {
      replace: true,
      state: {
        spaceSwitch: true,
      },
    });
  };
  const submitLeave = async () => {
    if (!space || !canLeave || dangerBusy) return;
    setDangerBusy(true);
    clearError();
    try {
      await leaveSpace(spaceId, () => {
        setLeaveOpen(false);
        openFallbackSpace();
      });
    } catch (reason) {
      if (!useSpacesStore.getState().error) {
        useSpacesStore.setState({ error: errorText(reason) });
      }
      console.error("Failed to leave Space:", reason);
    } finally {
      setDangerBusy(false);
    }
  };
  const submitDelete = async () => {
    if (!space || !canDelete || deleteConfirmation !== space.name || dangerBusy) return;
    setDangerBusy(true);
    clearError();
    try {
      await deleteSpace(spaceId, deleteConfirmation, () => {
        setDeleteOpen(false);
        setDeleteConfirmation("");
        openFallbackSpace();
      });
    } catch (reason) {
      if (!useSpacesStore.getState().error) {
        useSpacesStore.setState({ error: errorText(reason) });
      }
      console.error("Failed to delete Space:", reason);
    } finally {
      setDangerBusy(false);
    }
  };
  return {
    error,
    leaveOpen,
    setLeaveOpen,
    deleteOpen,
    setDeleteOpen,
    deleteConfirmation,
    setDeleteConfirmation,
    dangerBusy,
    clearError,
    submitLeave,
    submitDelete,
  };
}

export type SpaceLifecycleActions = ReturnType<typeof useSpaceLifecycleActions>;
