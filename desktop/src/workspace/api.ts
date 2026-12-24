import { Channel } from "@tauri-apps/api/core";
import { tr } from "../i18n";
import { ipc } from "../ipc";
import { get } from "../store";
import type { Catalog } from "./plans";

export type Check = "typecheck" | "lint" | "test";
export type Cli = "claude-code" | "codex" | "opencode" | "terminal";
export const providers: Record<Cli, string> = {
	"claude-code": "Claude Code",
	codex: "Codex",
	opencode: "OpenCode",
	terminal: tr("CLI de terminal"),
};
export type Capabilities = { catalog: Catalog; providers: Cli[] };
export type Edit = { path: string; firstLine: number; lastLine: number };
export type Cursor = { path: string; line: number; column: number };
export type Handoff = {
	intention: string;
	cursor: Cursor | null;
	recent: readonly Edit[];
	terminalError: string | null;
};
export type TaskState =
	"preparing" | "open" | "review" | "archived" | "interrupted";
export type Task = {
	id: string;
	branch: string;
	base: string;
	createdAt: number;
	state: TaskState;
	handoff: Handoff;
};
export type Decision = { avoid: string; reason: string };
export type Graveyard = {
	inherited: boolean;
	revision: string | null;
	decisions: Decision[];
};
export type Overlay = { path: string; text: string | null };
export type Finding = {
	check: Check;
	tool: string;
	outcome: "passed" | "failed" | "unavailable";
	elapsedMs: number;
	output: string;
	truncated: boolean;
};
export type Report = {
	copies: {
		reflinked: number;
		copied: number;
		overlays: number;
		skipped: number;
	};
	changed: string[];
	findings: Finding[];
};
export type Candidate = {
	task: string;
	provider: Cli;
	elapsedMs: number;
	usage: { changed: string[]; bytes: number; runs: number };
	outcome:
		| { kind: "changed"; diff: string }
		| { kind: "unchanged" }
		| { kind: "failed"; reason: string };
};
export type Comparison = {
	path: string;
	base: string;
	candidates: [Candidate, Candidate];
};
export type ArenaProgress = {
	provider: Cli;
	stage: "generating" | "validating" | Candidate["outcome"]["kind"];
	elapsedMs: number;
};
export type ArenaRequest = {
	path: string;
	handoff: Handoff;
	providers: [Cli, Cli];
	budget: number | null;
	inputLimit: number;
	turnMinutes: number;
};

type Other =
	| { kind: "mode"; mode: "ide" | "ade" }
	| { kind: "terminal" }
	| { kind: "verify"; check: Check };
export type Command = {
	version: 1;
	command: { kind: "open"; target: string } | Other;
};
export type Action = { kind: "open"; path: string; line: number } | Other;

/** One IPC route. A producer of model commands is only handed resolve(). */
export function workspace(epoch: number) {
	const current = () => get().view?.epoch === epoch;
	async function call<T>(action: object, progress?: Channel<ArenaProgress>) {
		if (!current()) throw new Error("stale");
		const value = await ipc.workspaceAction<T>(epoch, action, progress);
		if (!current()) throw new Error("stale");
		return value;
	}
	return {
		epoch,
		current,
		catalog: () => call<Capabilities>({ kind: "catalog" }),
		inbox: (archived = false) => call<Task[]>({ kind: "inbox", archived }),
		create: (handoff: Handoff) => call<Task>({ kind: "create", handoff }),
		change: (task: Task, to: TaskState) =>
			call<Task>({ kind: "change", id: task.id, from: task.state, to }),
		register: (id: string) => call<string>({ kind: "register", id }),
		graveyard: () => call<Graveyard>({ kind: "graveyard" }),
		save: (base: string | null, decisions: Decision[]) =>
			call<Graveyard>({ kind: "saveGraveyard", base, decisions }),
		resolve: (request: Command) => call<Action>({ kind: "resolve", request }),
		verify: (check: Check) => call<Report>({ kind: "verify", check }),
		startShadow: () => call<null>({ kind: "startShadow" }),
		stopShadow: () => call<null>({ kind: "stopShadow" }),
		shadow: (buffers: Overlay[]) => call<Report>({ kind: "shadow", buffers }),
		async arena(
			request: ArenaRequest,
			onProgress?: (event: ArenaProgress) => void,
		) {
			if (!onProgress) return call<Comparison>({ kind: "arena", request });
			const progress = new Channel<ArenaProgress>();
			let live = true;
			progress.onmessage = (event) => {
				if (live && current()) onProgress(event);
			};
			try {
				return await call<Comparison>({ kind: "arena", request }, progress);
			} finally {
				live = false;
			}
		},
		cancel: () => call<null>({ kind: "cancel" }),
	};
}
export type WorkspaceApi = ReturnType<typeof workspace>;
