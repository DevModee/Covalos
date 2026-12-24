import { Channel } from "@tauri-apps/api/core";
import type { Guide } from "./assist/plan";
import { invoke } from "./i18n.host";
import { forTransport } from "./workspace/adapters";

export type Workspace = { id: string; name: string; path: string };
export type Status = "running" | "done" | "failed" | "stopped";
export type Thread = {
	id: string;
	title: string;
	provider: string;
	status: Status;
	updatedAt: number;
	/** Already dealt with. Running it again brings it back. */
	settled: boolean;
	/** The conversation it branched from. */
	parent: string | null;
	/** The start of the last message sent. */
	last: string | null;
};
/** A task of a project that is not open. */
export type Elsewhere = Thread & { workspace: string; project: string };
export type Message = {
	seq: number;
	role: "user" | "agent" | "tool" | "error" | "usage";
	body: string;
	path: string | null;
};
export type Model = {
	id: string;
	name: string;
	efforts: string[];
	defaultEffort: string | null;
	isDefault: boolean;
	more: boolean;
};
/** What one model used in a quarter of an hour. */
export type UsageRow = {
	provider: string;
	model: string;
	at: number;
	input: number;
	read: number;
	write: number;
	output: number;
	calls: number;
};
export type Limit = {
	name: string;
	used: number;
	resetsAt: number | null;
	minutes: number | null;
};
export type Quota = {
	plan: string | null;
	limits: Limit[];
	resets: number | null;
};
export type Task = {
	guide: Guide;
	provider: string;
	prompt: string;
	edits: boolean;
	approve?: boolean;
	model: string | null;
	effort: string | null;
	/** Dollars after which the turn stops. */
	budget: number | null;
	/** Pictures in base64. */
	images: Picture[];
	/** Name for the conversation, when the message does not start with its subject. */
	title: string | null;
	/** Start from what this other conversation knows. */
	fork: string | null;
	/** Ask for short answers. */
	brief: boolean;
	/** Ask for the next step and what to remember. */
	hints: boolean;
	/** Go on with the essentials of the conversation only. */
	compact: boolean;
	/** Ask what is missing before doing it. */
	ask: boolean;
};
/** Files and which one uses which, by position. */
export type Graph = {
	files: string[];
	links: [number, number][];
	/** What each file says about itself, in its first comment. */
	about: (string | null)[];
	/** What each file defines, with its line. */
	names: [string, number][][];
	partial: boolean;
};
export type Picture = { media: string; data: string };
export type Provider = { key: string; label: string; ready: boolean };
export type View = {
	epoch: number;
	workspace: Workspace;
	threads: Thread[];
	others: Elsewhere[];
	live: boolean;
};
export type Boot = {
	version: string;
	providers: Provider[];
	recent: Workspace[];
	view: View | null;
};
export type TreeAction = {
	kind: "file" | "folder" | "move" | "trash";
	path: string;
	to?: string;
};
export type Entry = { name: string; path: string; dir: boolean };
export type Doc = {
	path: string;
	text: string;
	hash: string;
	readOnly: string | null;
};
export type Change = {
	path: string;
	kind: "new" | "edited" | "deleted" | "conflict";
	added: number | null;
	removed: number | null;
};
export type Changes = { branch: string | null; items: Change[] };
export type Permission = {
	thread: string;
	request: {
		id: string;
		tool: string;
		detail: string;
		paths?: string[];
		questions?: {
			text: string;
			options: string[];
			descriptions: string[];
			multiple: boolean;
		}[];
	};
};
export type HistoryFile = {
	path: string;
	kind: "created" | "modified" | "deleted";
	status: "ready" | "restored" | "conflict" | "unavailable";
	reason?: string;
};
export type Turn = {
	id: string;
	at: number;
	files: HistoryFile[];
	incomplete: boolean;
	/** Writes that can be watched again. */
	steps?: number;
};
export type Replay = { steps: { seq: number; path: string }[]; cut: boolean };
export type Frame = { before: string | null; after: string | null };
/** One turn of Covalos, as its provider reported it. The cost is in millionths of a dollar. */
export type Spent = {
	workspace: string;
	project: string;
	thread: string;
	title: string;
	provider: string;
	at: number;
	input: number;
	output: number;
	cost: number | null;
};
export type Preview = {
	before: string | null;
	after: string | null;
	originalAfter: string | null;
	revision: string;
	lines: { id: number; beforeLine: number | null; afterLine: number | null }[];
};
export type Event = { epoch: number } & (
	| ({ type: "permission" } & Permission)
	| { type: "permissionEnd"; thread: string; id: string }
	| { type: "status"; thread: string; status: Status; edited?: string[] }
	| { type: "text"; thread: string; text: string }
	| { type: "message"; thread: string; message: Message }
	| { type: "write"; thread: string; path: string; old: string | null }
	| { type: "writeText"; thread: string; text: string }
	| { type: "writeEnd"; thread: string }
	| { type: "files"; paths: string[] }
	| { type: "install"; extension: string }
);

export type TerminalOutput = { data: string; exit: boolean };
export type Problem = {
	kind:
		| "conflict"
		| "deps"
		| "syntax"
		| "run"
		| "types"
		| "lint"
		| "tests"
		| "build";
	path: string;
	line: number;
	column: number;
	warning: boolean;
	message: string;
};
export type Check = {
	id: string;
	kind: Problem["kind"];
	folder: string;
	command: string;
};
export type Overview = { checks: Check[]; issues: Problem[] };
export type Report = {
	ok: boolean;
	stopped: boolean;
	millis: number;
	issues: Problem[];
	truncated: boolean;
	output: string;
};
export type WebTargets = {
	starts: { folder: string; command: string }[];
	ports: number[];
};
export type Location = {
	path: string;
	line: number;
	column: number;
	length: number;
	/** Puts the cursor there without taking the keyboard. */
	quiet?: boolean;
};
export type Hit = Location & { text: string };
export type Results = { hits: Hit[]; truncated: boolean };
export type Transport = "status" | "toggle" | "previous" | "next";
export type Track = {
	title: string;
	artist: string;
	playing: boolean;
	position: number;
	duration: number;
	previous: boolean;
	next: boolean;
	toggle: boolean;
	cover?: string | null;
};
export const ipc = {
	spotify: (action: Transport, known = "") =>
		invoke<Track | null>("spotify_transport", { action, known }),
	workspaceAction: <T>(
		epoch: number,
		action: object,
		progress?: Channel<import("./workspace/api").ArenaProgress>,
	) =>
		invoke<T>("workspace_action", {
			epoch,
			action,
			progress: progress ?? null,
		}),
	localCompletion: (epoch: number, text: string, cursor: number) =>
		invoke<string | null>("local_completion", { epoch, text, cursor }),
	lumaCompletion: (
		epoch: number,
		path: string,
		before: string,
		after: string,
	) => invoke<string | null>("luma_completion", { epoch, path, before, after }),
	search: (
		epoch: number,
		id: number,
		query: string,
		definition = false,
		caseSensitive = false,
	) =>
		invoke<Results>("project_search", {
			epoch,
			id,
			query,
			definition,
			caseSensitive,
		}),
	cancelSearch: (epoch: number, id: number) =>
		invoke<void>("search_cancel", { epoch, id }),
	checks: (epoch: number) => invoke<Overview>("checks_list", { epoch }),
	check: (epoch: number, id: string) =>
		invoke<Report>("check_run", { epoch, id }),
	stopCheck: (epoch: number) => invoke<void>("check_stop", { epoch }),
	webTargets: (epoch: number) => invoke<WebTargets>("web_targets", { epoch }),
	runIssues: (epoch: number, text: string) =>
		invoke<Problem[]>("run_issues", { epoch, text }),
	openTerminal(
		epoch: number,
		id: number,
		cols: number,
		rows: number,
		onOutput: (o: TerminalOutput) => void,
	) {
		const channel = new Channel<TerminalOutput>();
		channel.onmessage = onOutput;
		return invoke<void>("terminal_open", { epoch, id, cols, rows, channel });
	},
	writeTerminal: (epoch: number, id: number, data: string) =>
		invoke<void>("terminal_write", { epoch, id, data }),
	sizeTerminal: (epoch: number, id: number, cols: number, rows: number) =>
		invoke<void>("terminal_resize", { epoch, id, cols, rows }),
	closeTerminal: (epoch: number, id: number) =>
		invoke<void>("terminal_close", { epoch, id }),
	boot: () => invoke<Boot>("boot"),
	subscribe(on: (event: Event) => void) {
		const channel = new Channel<Event>();
		channel.onmessage = on;
		return invoke<void>("subscribe", { channel });
	},
	window: (
		action: "drag" | "minimize" | "toggle" | "close" | "state" | "attention",
	) => invoke<boolean>("window_action", { action }),
	guard: (dirty: boolean) => invoke<void>("guard", { dirty }),
	pick: () => invoke<View | null>("workspace_pick"),
	select: (id: string) => invoke<View>("workspace_select", { id }),
	list: (epoch: number, dir: string) =>
		invoke<Entry[]>("files_list", { epoch, dir }),
	apply: (epoch: number, action: TreeAction) =>
		invoke<void>("tree_apply", { epoch, action }),
	index: (epoch: number) => invoke<string[]>("files_index", { epoch }),
	read: (epoch: number, path: string) =>
		invoke<Doc>("file_read", { epoch, path }),
	save: (epoch: number, path: string, text: string, base: string) =>
		invoke<string>("file_save", { epoch, path, text, base }),
	changes: (epoch: number) => invoke<Changes>("changes_list", { epoch }),
	base: (epoch: number, path: string) =>
		invoke<string>("change_base", { epoch, path }),
	asked: (epoch: number) => invoke<string[]>("thread_asked", { epoch }),
	messages: (epoch: number, thread: string) =>
		invoke<Message[]>("thread_messages", { epoch, thread }),
	remove: (epoch: number, thread: string) =>
		invoke<void>("thread_delete", { epoch, thread }),
	settle: (epoch: number, thread: string, settled: boolean) =>
		invoke<void>("thread_settle", { epoch, thread, settled }),
	models: (provider: string) => invoke<Model[]>("models_list", { provider }),
	tokens: (refresh: boolean) => invoke<UsageRow[]>("usage_tokens", { refresh }),
	quota: (provider: string) =>
		invoke<Quota | null>("usage_quota", { provider }),
	start: (epoch: number, thread: string | null, task: Task) =>
		invoke<string>("turn_start", { epoch, thread, task: forTransport(task) }),
	spent: () => invoke<Spent[]>("usage_spent"),
	graph: (epoch: number) => invoke<Graph>("project_graph", { epoch }),
	replay: (epoch: number, thread: string, turn: string) =>
		invoke<Replay>("replay_list", { epoch, thread, turn }),
	frame: (epoch: number, thread: string, turn: string, step: number) =>
		invoke<Frame>("replay_frame", { epoch, thread, turn, step }),
	rewind: (epoch: number, thread: string, turn: string, count: number) =>
		invoke<string[]>("replay_rewind", { epoch, thread, turn, count }),
	history: (epoch: number, thread: string) =>
		invoke<Turn[]>("history_list", { epoch, thread }),
	preview: (epoch: number, thread: string, turn: string, path: string) =>
		invoke<Preview>("history_preview", { epoch, thread, turn, path }),
	restore: (epoch: number, thread: string, turn: string, paths: string[]) =>
		invoke<void>("history_restore", { epoch, thread, turn, paths }),
	restoreLines: (
		epoch: number,
		thread: string,
		turn: string,
		path: string,
		revision: string,
		lines: number[],
	) =>
		invoke<void>("history_restore_lines", {
			epoch,
			thread,
			turn,
			path,
			revision,
			lines,
		}),
	pending: (epoch: number) =>
		invoke<Permission[]>("permission_pending", { epoch }),
	answer: (
		epoch: number,
		thread: string,
		id: string,
		allow: boolean,
		answers?: string[][],
	) =>
		invoke<void>("permission_answer", {
			epoch,
			thread,
			id,
			allow,
			...(answers && { answers }),
		}),
	stop: (epoch: number, thread: string) =>
		invoke<void>("turn_stop", { epoch, thread }),
};
