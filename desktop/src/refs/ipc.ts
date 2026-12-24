import { invoke } from "@tauri-apps/api/core";
import type { View } from "../ipc";

export type Accounts = { login: string; orgs: string[] };
export type Repository = {
	name: string;
	description: string | null;
	updatedAt: string;
};
export type Tool = "claude-code" | "codex" | "opencode";
export type Update = { tool: Tool; current: string; latest: string };
export type Source =
	| { kind: "folder" }
	| { kind: "github"; owner: string; repo: string; folder: string };

export type Kind = "pr" | "issue";
export type Item = {
	number: number;
	title: string;
	url: string;
	updatedAt: string;
	author: { login: string } | null;
	isDraft: boolean;
};

export const refs = {
	items: (epoch: number, kind: Kind) =>
		invoke<Item[]>("github_items", { epoch, kind }),
	openItem: (epoch: number, kind: Kind, number: number) =>
		invoke<void>("github_open", { epoch, kind, number }),
	marks: (ids: string[]) =>
		invoke<Record<string, string>>("project_marks", { ids }),
	pickFolder: () => invoke<string | null>("project_pick"),
	create: (source: Source, name: string) =>
		invoke<View>("project_create", { source, name }),
	cancel: () => invoke<void>("project_cancel"),
	accounts: () => invoke<Accounts>("github_accounts"),
	repos: (owner: string) => invoke<Repository[]>("github_repos", { owner }),
	updates: () => invoke<Update[]>("cli_updates"),
	update: (tool: Tool) => invoke<string>("cli_update", { tool }),
};
