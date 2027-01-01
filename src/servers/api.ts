import { invoke } from "@tauri-apps/api/core";
import { type Pack, reporting, type Step } from "../api";

export interface Server {
  name: string;
  address: string;
  /** A PNG image as Base64. */
  icon: string | null;
  /** Seconds since 1970, or null if it was never played on. */
  last_played: number | null;
}

export interface RecentServer extends Server {
  pack_id: string;
}

export interface ServerStatus {
  /** Null if the server keeps it to itself. */
  players: number | null;
  max_players: number | null;
  /** Some of those who are on it. */
  names: string[];
  version: string | null;
  /** In milliseconds. */
  ping: number;
  icon: string | null;
  /** The message of the day as the server sends it. */
  description?: unknown;
}

export const listServers = (id: string) => invoke<Server[]>("list_servers", { id });
export const recentServers = () => invoke<RecentServer[]>("recent_servers");
/** Null if the server doesn't answer. */
export const serverStatus = (address: string) =>
  invoke<ServerStatus | null>("server_status", { address });
/** Adds a server, or changes the one with the address `old`. */
export const saveServer = (id: string, old: string | null, name: string, address: string) =>
  invoke<void>("save_server", { id, old, name, address });
export const removeServer = (id: string, address: string) =>
  invoke<void>("remove_server", { id, address });
export interface PublicServer {
  project_id: string;
  name: string;
  summary: string;
  icon_url: string | null;
  address: string;
  /** How many were on it when Modrinth last looked. */
  players: number | null;
  content:
    | { kind: "modpack"; project: string; version: string; name: string }
    | { kind: "vanilla"; minecraft: string };
}

export interface ServerPage {
  hits: PublicServer[];
  /** Where the next page starts. */
  next: number;
  total_hits: number;
}

export const publicServers = (text: string, offset: number) =>
  invoke<ServerPage>("public_servers", { text, offset });
/** Makes a pack with what the server is played with, and the server in it. */
export const addPublicServer = (
  { name, address, content }: PublicServer,
  onStep: (step: Step) => void,
) =>
  invoke<Pack>("add_public_server", { name, address, content, progress: reporting(onStep) });
/** Returns the name of the installation to pick in the official launcher, or null if the game started. */
export const joinServer = (id: string, { name, address }: Server, onStep: (step: Step) => void) =>
  invoke<string | null>("join_server", { id, name, address, progress: reporting(onStep) });
