import { invoke } from "@tauri-apps/api/core";

export interface NewsItem {
  title: string;
  text: string;
  /** Such as 2026-12-08. */
  date: string;
  link: string;
  picture: string | null;
}

export const news = () => invoke<NewsItem[]>("news");
