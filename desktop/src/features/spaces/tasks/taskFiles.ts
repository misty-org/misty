import { notify } from "@misty-ui/desktop";
import { spaceAttachmentsAPI } from "@/features/spaces/api/attachments";
import { tasksAPI } from "./tasksApi";
import { isImageType, type UploadedTaskFile } from "@misty/work/tasks/taskWriting";

export async function uploadTaskFiles(
  spaceId: string,
  taskId: string,
  files: File[],
): Promise<UploadedTaskFile[]> {
  if (!files.length) return [];
  const made: UploadedTaskFile[] = [];
  try {
    for (const file of files) {
      const result = await spaceAttachmentsAPI.uploadLibraryBlob(
        spaceId,
        file,
        file.name || "file",
        "attachment",
      );
      if (result.attachment)
        made.push({
          id: result.attachment.id,
          name: result.attachment.display_name,
          image: isImageType(file.type),
        });
    }
    if (made.length)
      await tasksAPI.attach(
        spaceId,
        taskId,
        made.map((file) => file.id),
      );
    return made;
  } catch (error) {
    notify({
      message: error instanceof Error ? error.message : "The file couldn't be attached.",
      tone: "error",
    });
    return [];
  }
}
