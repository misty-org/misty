export type PageSourceRef = {
  title: string;
  url: string;
  checked_at: string;
};

export type OwnerPageRecord = {
  id: string;
  bot_id: string;
  job_id: string;
  title: string;
  body: string;
  sources: PageSourceRef[];
  not_checked: string[];
  origin: "you" | "agent" | "website" | "teammate";
  source_detail: string;
  taint_private: boolean;
  taint_outside: boolean;
  published_artifact_id: string;
  published_space_id: string;
  revision: number;
  trashed_at: string | null;
  created_at: string;
  updated_at: string;
};
