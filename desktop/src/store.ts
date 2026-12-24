import { useSyncExternalStore } from "react";
import { alertUser } from "./alerts";
import { heavy, intent, pressure, route, skills } from "./assist/plan";
import { buffers } from "./buffers";
import {
	afterEdits,
	consumeReview,
	editedAgain,
	evidence,
	needsRepair,
} from "./checks";
import type { Issue } from "./diagnostics";
import { locale, tr, trx } from "./i18n";
import {
	type Changes,
	type Elsewhere,
	type Event,
	ipc,
	type Location,
	type Message,
	type Model,
	type Permission,
	type Picture,
	type Provider,
	type Status,
	type Thread,
	type TreeAction,
	type View,
	type Workspace,
} from "./ipc";
import {
	change as changeExtension,
	type Item as Extension,
	type Change as ExtensionChange,
	active as enabledExtension,
	initial,
	type Library,
	manual,
	onWindows,
	persist,
	readLibrary,
	selectedTheme,
} from "./marketplace/catalog";
import { closing, parse, asking as parseQuestions } from "./message";
import type { Category } from "./options";
import {
	applyPrefs,
	defaults,
	loadPrefs,
	type Prefs,
	setPalette,
	starterOf,
} from "./prefs";
import { lowQuota } from "./quota";
import { refs, type Source } from "./refs/ipc";
import { readSession, type Spot, saveSession, type Widths } from "./session";
import { measure } from "./stage";
import { textOnly } from "./workspace/adapters";

export type Tab = {
	issues?: Issue[];
	path: string;
	/** Hash of the version on disk this buffer started from. Null while a new file is being written. */
	hash: string | null;
	readOnly: string | null;
	dirty: boolean;
	/** A different version appeared on disk while there were unsaved edits. */
	conflict: boolean;
	gone: boolean;
	/** Committed text, when the tab is showing its changes. */
	base: string | null;
};
export type Live = {
	thread: string;
	path: string;
	old: string | null;
	text: string;
};
/** The same project seen from the code or from the conversation. */
export type Mode = "ide" | "ade";
/** How much of the code Luma's panel covers in IDE. */
export type Dock = "folded" | "open" | "wide";
/** Code or terminal output that goes along with the next message. */
export type Quote = {
	label: string;
	lang: string;
	text: string;
	/** What to write when the box is empty. */
	hint?: string;
};
export type Toast = {
	thread: string;
	workspace: string | null;
	title: string;
	text: string;
};
/** The conversation it comes from, who will answer and what was already written. */
export type Fork = {
	from: string;
	provider: string;
	text: string;
	weight: ReturnType<typeof pressure> | null;
};
export type State = {
	phase: "loading" | "ready" | "failed";
	version: string;
	extensions: Library;
	providers: Provider[];
	permissions: Permission[];
	questions: string[];
	recent: Workspace[];
	recentFiles: string[];
	widths: Widths;
	view: View | null;
	threads: Thread[];
	others: Elsewhere[];
	thread: string | null;
	/** A branch that was not sent yet. */
	fork: Fork | null;
	/** The image each project uses for itself, by workspace. */
	marks: Record<string, string>;
	/** Just opened: Luma says hello. */
	greeting: boolean;
	/** The drawing of the project, in the place of the code. */
	map: boolean;
	messages: Message[] | null;
	draft: string;
	tabs: Tab[];
	active: string | null;
	live: Live | null;
	/** Streamed files whose result on disk is not known yet. */
	pending: string[];
	autoFold: boolean;
	terminal: "closed" | "hidden" | "open";
	mode: Mode;
	/** In ADE, whether the editor is open beside the conversation. */
	sheet: boolean;
	dock: Dock;
	/** Only the code in sight. It is of the moment: nothing of it is saved. */
	zen: boolean;
	/** Conversations kept as tabs while the list of tasks is closed. */
	chats: string[];
	quote: Quote | null;
	/** The page of the project, in the place of the code. */
	web: "closed" | "hidden" | "open";
	webUrl: string | null;
	/** Waiting for the terminal to be ready. `run` presses Enter too. */
	command: { text: string; run: boolean } | null;
	/** The turn being watched again. */
	replay: { thread: string; turn: string } | null;
	side: "files" | "changes" | "search" | "problems";
	lookup: { query: string; definition: boolean; id: number };
	target: Location | null;
	/** Where the cursor rested last, to go on from there another day. */
	spot: Spot | null;
	/** Someone is writing right now. */
	typing: boolean;
	/** The editor is offering what the person selected. */
	pointing: boolean;
	changes: Changes | null;
	changesError: string | null;
	/** Bumped when folders on disk may have changed. */
	tree: number;
	notice: string | null;
	/** Another task that finished or needs an answer. */
	toasts: Toast[];
	finished: number;
	/** Models by provider, as its CLI reported them in this session. */
	models: Record<string, Model[]>;
	modelsError: string | null;
	prefs: Prefs;
	/** The page of settings on screen. */
	settings: Category | "last" | null;
	/** What the Marketplace starts searching for, after a link. */
	extensionSearch: string;
};

let state: State = {
	phase: "loading",
	version: "",
	extensions: initial(),
	providers: [],
	permissions: [],
	questions: readQuestions(),
	recent: [],
	recentFiles: [],
	widths: {},
	view: null,
	threads: [],
	others: [],
	thread: null,
	messages: null,
	draft: "",
	tabs: [],
	active: null,
	live: null,
	pending: [],
	autoFold: false,
	terminal: "closed",
	mode: "ade",
	sheet: false,
	dock: "folded",
	chats: [],
	quote: null,
	replay: null,
	fork: null,
	marks: {},
	greeting: false,
	map: false,
	web: "closed",
	webUrl: null,
	command: null,
	side: "files",
	lookup: { query: "", definition: false, id: 0 },
	target: null,
	spot: null,
	typing: false,
	pointing: false,
	changes: null,
	changesError: null,
	tree: 0,
	notice: null,
	toasts: [],
	finished: 0,
	models: {},
	modelsError: null,
	prefs: loadPrefs(),
	settings: null,
	extensionSearch: "",
	zen: false,
};
applyPrefs(state.prefs);
const listeners = new Set<() => void>();
export const get = () => state;
let restoring = 0;
function set(patch: Partial<State>) {
	state = { ...state, ...patch };
	if (
		patch.active &&
		state.view &&
		state.recentFiles[0] !== patch.active &&
		state.tabs.some(
			(t) => t.path === patch.active && !t.gone && t.hash !== null,
		)
	) {
		const recentFiles = [
			patch.active,
			...state.recentFiles.filter((p) => p !== patch.active),
		].slice(0, 10);
		state.recentFiles = recentFiles;
	}
	if (
		!restoring &&
		(patch.tabs ||
			"active" in patch ||
			"thread" in patch ||
			patch.mode ||
			"sheet" in patch ||
			patch.dock ||
			patch.chats ||
			patch.side ||
			"webUrl" in patch ||
			patch.spot ||
			patch.widths ||
			patch.recentFiles)
	)
		saveSession(state);
	for (const l of listeners) l();
}
export function useStore<T>(pick: (s: State) => T): T {
	return useSyncExternalStore(
		(l) => {
			listeners.add(l);
			return () => listeners.delete(l);
		},
		() => pick(state),
	);
}

const reason = (e: unknown) => (typeof e === "string" ? e : String(e));
/** Runs a call for the open project. Answers that arrive after switching projects are dropped. */
export async function here<T>(
	call: (epoch: number) => Promise<T>,
): Promise<T | null> {
	const epoch = state.view?.epoch;
	if (epoch === undefined) return null;
	try {
		const value = await call(epoch);
		return state.view?.epoch === epoch ? value : null;
	} catch (e) {
		if (state.view?.epoch !== epoch || e === "stale") return null;
		throw e;
	}
}
// A successful Rust Result<(), _> also arrives as null over Tauri IPC.
// Return a separate success marker to distinguish it from a stale view.
export const perform = (call: (epoch: number) => Promise<void>) =>
	here(async (epoch) => {
		await call(epoch);
		return true;
	});
export const say = (e: unknown) => set({ notice: reason(e) });

let subscribed = false;
export async function start() {
	set({ phase: "loading", notice: null });
	try {
		if (!subscribed) {
			await ipc.subscribe(receive);
			subscribed = true;
		}
		const boot = await ipc.boot();
		const extensions = readLibrary(boot.version);
		setPalette(selectedTheme(extensions)?.colors);
		set({
			phase: "ready",
			version: boot.version,
			extensions,
			providers: boot.providers,
			recent: boot.recent,
		});
		if (boot.view) enter(boot.view, state.prefs.welcome === "luma");
	} catch (e) {
		set({ phase: "failed", notice: reason(e) });
	}
}
export const setWidths = (widths: Widths) => set({ widths });
function enter(view: View, greeting = false) {
	if (frame) cancelAnimationFrame(frame);
	frame = 0;
	pendingText = "";
	pendingWrite = "";
	ending = false;
	landed = false;
	early.clear();
	clearTimeout(later);
	buffers.clear();
	const session = readSession(view.workspace.id);
	// The files wait behind. The conversation starts clean.
	if (greeting)
		Object.assign(session, { mode: "ade", sheet: false, thread: null });
	restoring = view.epoch;
	set({
		view,
		toasts: [],
		permissions: [],
		recentFiles: session.recentFiles,
		widths: session.widths,
		mode: session.mode,
		sheet: session.sheet,
		dock: session.dock,
		chats: session.chats.filter((id) => view.threads.some((t) => t.id === id)),
		quote: null,
		replay: null,
		fork: null,
		greeting,
		map: false,
		web: "closed",
		webUrl: session.web,
		command: null,
		side: session.side,
		lookup: { query: "", definition: false, id: 0 },
		target: null,
		spot: session.spot,
		threads: view.threads,
		others: view.others,
		thread: null,
		messages: null,
		draft: "",
		tabs: [],
		active: null,
		live: null,
		pending: [],
		autoFold: false,
		terminal: "closed",
		changes: null,
		changesError: null,
		notice: null,
		tree: state.tree + 1,
		recent: [
			view.workspace,
			...state.recent.filter((w) => w.id !== view.workspace.id),
		],
	});
	guard();
	const known = [
		...state.recent.map((w) => w.id),
		...view.others.map((t) => t.workspace),
	];
	refs.marks([...new Set(known)]).then(
		(marks) => marks && set({ marks }),
		() => {},
	);
	void loadChanges();
	void resume(view, session);
	const initial = state.permissions;
	void here(ipc.pending)
		.then((p) => {
			if (p && state.permissions === initial) {
				set({ permissions: p });
				for (const item of p)
					if (item.request.questions)
						announce(item.thread, tr("Esperando respuesta"));
			}
		})
		.catch(say);
}
async function resume(view: View, session: ReturnType<typeof readSession>) {
	const thread = view.threads.find((t) => t.id === session.thread);
	if (thread) void openThread(thread.id, true);
	const restored: Tab[] = [];
	// Bound concurrent reads and drop results after a project switch.
	for (let i = 0; i < session.paths.length; i += 5) {
		const docs = await Promise.all(
			session.paths
				.slice(i, i + 5)
				.map((p) => ipc.read(view.epoch, p).catch(() => null)),
		);
		if (state.view?.epoch !== view.epoch) return;
		for (const d of docs) {
			if (!d || state.tabs.some((t) => t.path === d.path)) continue;
			buffers.open(d.path, d.text);
			restored.push({
				path: d.path,
				hash: d.hash,
				readOnly: d.readOnly,
				dirty: false,
				conflict: false,
				gone: false,
				base: null,
			});
		}
	}
	const tabs = [
		...restored.filter((t) => !state.tabs.some((o) => o.path === t.path)),
		...state.tabs,
	];
	restoring = 0;
	const { spot } = session;
	const back = spot && restored.some((t) => t.path === spot.path);
	set({
		...(back &&
			!state.target && {
				target: { ...spot, column: 1, length: 0, quiet: true },
			}),
		tabs,
		active:
			state.active ??
			tabs.find((t) => t.path === session.active)?.path ??
			tabs[0]?.path ??
			null,
	});
}
const leave = () =>
	!state.tabs.some((t) => t.dirty) ||
	confirm(
		tr("Hay archivos sin guardar. ¿Cambiar de proyecto y perder esos cambios?"),
	);

export async function pickWorkspace() {
	if (!leave()) return;
	try {
		const view = await ipc.pick();
		if (view) enter(view);
	} catch (e) {
		say(e);
	}
}
/** Opens the chosen folder, or a clone inside it. Returns the project's id. */
export async function createProject(source: Source, name: string) {
	if (!leave()) return null;
	const view = await refs.create(source, name);
	enter(view);
	return view.workspace.id;
}
export async function selectWorkspace(id: string) {
	if (id === state.view?.workspace.id || !leave()) return;
	try {
		enter(await ipc.select(id));
	} catch (e) {
		say(e);
	}
}

export const openSettings = (settings: State["settings"]) =>
	set({ settings, extensionSearch: "" });
function showExtension(id: string) {
	set({ settings: "marketplace", extensionSearch: id });
}
export function manageExtension(item: Extension, change: ExtensionChange) {
	const extensions = changeExtension(
		state.extensions,
		item,
		change,
		state.version,
		onWindows(),
	);
	persist(extensions);
	setPalette(selectedTheme(extensions)?.colors);
	set({ extensions });
}
export function setPrefs(patch: Partial<Prefs>) {
	if ("theme" in patch || "accent" in patch) {
		const custom = selectedTheme(state.extensions);
		if (custom) manageExtension(custom, "disable");
	}
	const prefs = { ...state.prefs, ...patch };
	applyPrefs(prefs);
	set({ prefs, ...("tree" in patch && { autoFold: false }) });
}
/** Same decision in the composer preview and in the actual request. */
export function selection(
	s: State,
	provider: string,
	text: string,
	extra: boolean,
	fresh: boolean,
	compact: boolean,
	ask: boolean,
) {
	const thread = !fresh && s.threads.find((t) => t.id === s.thread);
	const retry =
		!!thread && (thread.status === "failed" || needsRepair(thread.id));
	const prefs = s.prefs;
	const requested = prefs.guideSkills ? manual(s.extensions, text) : undefined;
	const task = intent(
		requested
			? text
					.trimStart()
					.slice(requested.id.length + 1)
					.trim()
			: text,
		retry,
		extra,
	);
	const plain = textOnly(provider);
	const edits =
		prefs.edits &&
		!requested &&
		!readsOnly(s) &&
		(!plain || prefs.approve) &&
		!task.explicitRead &&
		!(fresh && task.read);
	const map = prefs.projectHints && (!plain || prefs.textHints);
	return {
		edits,
		approve: edits && prefs.approve,
		guide: {
			profile: prefs.profile,
			skills: skills(
				prefs.guideSkills,
				task,
				ask,
				edits,
				compact || !!s.fork,
			).filter((id) => enabledExtension(s.extensions, `covalos.${id}`)),
			...(requested && {
				manual: { id: requested.id, instructions: requested.instructions },
			}),
			map,
			facts: map && thread ? evidence(thread.id) : [],
			inputLimit: Number(prefs.inputLimit),
			turnMinutes: Number(prefs.turnMinutes),
			...(edits &&
				!prefs.approve &&
				prefs.tidyAgent &&
				(prefs.trim || prefs.finalLine) && {
					tidy: { trim: prefs.trim, finalLine: prefs.finalLine },
				}),
		},
		...route(s.prefs, provider, s.models[provider], task, lowQuota(provider)),
	};
}
const asking = new Set<string>();
export async function loadModels(provider: string) {
	if (state.models[provider] || asking.has(provider)) return;
	asking.add(provider);
	set({ modelsError: null });
	try {
		const list = await ipc.models(provider);
		set({ models: { ...state.models, [provider]: list } });
	} catch (e) {
		set({ modelsError: reason(e) });
	} finally {
		asking.delete(provider);
	}
}
/** Only the layout changes: the editor, the terminal and the draft stay mounted. */
const move = (patch: Partial<State>) => {
	measure();
	set({ zen: false, ...patch });
};
let around: Pick<State, "mode" | "dock"> | null = null;
/** Leaves the open file alone on screen, and later puts back what was around it. */
export const setZen = (zen: boolean) => {
	if (zen === state.zen || (zen && !state.active)) return;
	if (zen) {
		around = { mode: state.mode, dock: state.dock };
		move({ zen, mode: "ide", dock: "folded" });
	} else move({ ...around });
};
export const setMode = (mode: Mode) => {
	if (mode === state.mode) return;
	// Coming back from the code, what was open stays in view as a sheet.
	const sheet =
		state.sheet ||
		(mode === "ade" && (!!state.active || state.terminal === "open"));
	move({ mode, sheet });
};
export const setSheet = (sheet: boolean) => {
	if (sheet !== state.sheet) move({ sheet });
};
export const setDock = (dock: Dock) => {
	if (dock !== state.dock) move({ dock });
};
export function toggleNav() {
	if (state.zen) return setZen(false);
	measure();
	setPrefs(
		state.mode === "ide"
			? { tree: !state.prefs.tree }
			: { nav: !state.prefs.nav },
	);
}
const narrow = () => innerWidth < 1100;
/** Makes room for the code in either mode. */
const reveal = () => {
	if (state.mode === "ade") setSheet(true);
};
/** Brings the conversation back when the code covers it. */
const converse = () => {
	if (state.mode === "ide") {
		if (state.dock === "folded") setDock("open");
	} else if (narrow()) setSheet(false);
};
const QUOTE = 12000;
/** Takes a piece of code or output to the message box. Nothing is sent. */
export function ask(quote: Quote) {
	if (quote.text.length > QUOTE)
		return say(
			trx`El fragmento supera los ${QUOTE.toLocaleString(locale)} caracteres. Elegí una parte más chica.`,
		);
	set({ quote });
	converse();
}
export const openReplay = (thread: string, turn: string) =>
	set({ replay: { thread, turn } });
export const closeReplay = () => set({ replay: null });
export const dropQuote = () => set({ quote: null });
export const showChanges = () => {
	setZen(false);
	setPrefs({ tree: true });
	setSide("changes");
	reveal();
};
export const showProblems = () => {
	setZen(false);
	setPrefs({ tree: true });
	setSide("problems");
	reveal();
};
export function closeChat(id: string) {
	const at = state.chats.indexOf(id);
	const chats = state.chats.filter((c) => c !== id);
	set({ chats });
	if (state.thread === id)
		void openThread(chats[Math.min(at, chats.length - 1)] ?? null);
}
export function projectSearch(query = "", definition = false) {
	setZen(false);
	setPrefs({ tree: true });
	set({
		side: "search",
		lookup: { query, definition, id: state.lookup.id + 1 },
	});
	reveal();
}
export async function navigate(target: Location) {
	const epoch = state.view?.epoch;
	await openFile(target.path);
	if (state.view?.epoch === epoch && state.active === target.path)
		set({ target });
}
export const navigated = (target: Location) => {
	if (state.target === target) set({ target: null });
};
export function toggleTerminal(close = false) {
	if (close) {
		if (
			state.prefs.confirmTerminal &&
			!confirm(tr("¿Cerrar la terminal? Termina lo que esté corriendo."))
		)
			return;
		set({ terminal: "closed" });
		return;
	}
	if (state.terminal === "open" && (state.mode === "ide" || state.sheet)) {
		set({ terminal: "hidden" });
		return;
	}
	set({ terminal: "open" });
	reveal();
}
export function toggleMap() {
	const shown = state.map && (state.mode === "ide" || state.sheet);
	set({ map: !shown, ...(state.web === "open" && { web: "hidden" }) });
	if (shown) return;
	setZen(false);
	reveal();
}
export function setWeb(web: State["web"]) {
	set({ web, ...(web === "open" && { map: false }) });
	if (web === "open") {
		setZen(false);
		reveal();
	}
}
export const toggleWeb = () =>
	setWeb(
		state.web === "open" && (state.mode === "ide" || state.sheet)
			? "hidden"
			: "open",
	);
export const setWebUrl = (webUrl: string | null) => set({ webUrl });
/** Takes a command to the terminal. In one already in use it stays written, to be read first. */
export function typeCommand(text: string) {
	const run = state.terminal === "closed";
	set({ terminal: "open", command: { text, run } });
	reveal();
	return true;
}
export const typedCommand = () => set({ command: null });
export const setSide = (side: State["side"]) => set({ side, autoFold: false });
export const dismiss = () => set({ notice: null });

// Conversation

/** Opens a task of another project, and that project with it. */
export async function openElsewhere(workspace: string, id: string) {
	await selectWorkspace(workspace);
	if (state.view?.workspace.id === workspace) await openThread(id);
}
export async function openThread(id: string | null, restoringThread = false) {
	measure();
	set({
		thread: id,
		fork: null,
		greeting: false,
		messages: id ? null : [],
		draft: "",
		...(id &&
			!state.chats.includes(id) && { chats: [...state.chats, id].slice(-12) }),
	});
	if (!restoringThread) converse();
	if (id) dismissThreadNotice(id);
	if (!id) return;
	try {
		const messages = await here((e) => ipc.messages(e, id));
		if (!messages || state.thread !== id) return;
		// Anything received while loading is already in the list or newer than it.
		const last = messages.at(-1)?.seq ?? 0;
		const newer = (state.messages ?? []).filter((m) => m.seq > last);
		const loaded = [...messages, ...newer];
		set({ messages: loaded });
		const lastReply = loaded.findLast(
			(m) => m.role === "agent" || m.role === "user" || m.role === "error",
		);
		question(id, !!lastReply && asks(lastReply));
	} catch (e) {
		if (state.thread === id) set({ messages: [], notice: reason(e) });
	}
}
/** Opens a new conversation that knows what this one knows. The original goes on by itself. */
export function branch(id: string, text = "") {
	const from = state.threads.find((t) => t.id === id);
	if (!from) return;
	const weight =
		state.thread === id && state.messages ? pressure(state.messages) : null;
	void openThread(null);
	set({ fork: { from: id, provider: from.provider, text, weight } });
}
export const forkWith = (provider: string) =>
	state.fork && set({ fork: { ...state.fork, provider } });
/** Another conversation of the project is working right now. */
export const besides = (s: State) =>
	s.threads.some((t) => t.id !== s.thread && t.status === "running");
/** A branch does not edit while the rest works: two writers in one folder would clash. */
export const readsOnly = (s: State) => {
	const parent = s.threads.find((t) => t.id === s.thread)?.parent;
	return !!(s.fork || parent) && besides(s);
};
/** What the message is about, without the words every conversation starts with. */
function subject(prompt: string) {
	const { text } = parse(prompt);
	const starter = starterOf(state.prefs, state.view?.workspace.id);
	const rest =
		starter && text.startsWith(starter)
			? text.slice(starter.length).trim()
			: text;
	return titled(rest || text || prompt);
}
/** The same name the conversation gets when it is saved. */
function titled(prompt: string) {
	const line = prompt.split("\n")[0].trim();
	const short = [...line].slice(0, 64).join("");
	return short.length < line.length
		? `${short.replace(/[\s.,;:]+$/, "")}…`
		: short;
}
export async function send(
	prompt: string,
	images: Picture[] = [],
	compact?: boolean,
	ask = false,
	fresh = false,
): Promise<boolean> {
	const { thread, prefs, threads, fork } = state;
	try {
		const current = threads.find((t) => t.id === thread);
		const provider = current?.provider ?? fork?.provider ?? prefs.provider;
		const starter = starterOf(prefs, state.view?.workspace.id);
		// One that only had the starting message takes its name from what is asked next.
		const unnamed = !!starter && current?.title === titled(starter);
		const title = fresh || !current || unnamed ? subject(prompt) : null;
		const parsed = parse(prompt);
		const text =
			starter && parsed.text.startsWith(starter)
				? parsed.text.slice(starter.length).trim()
				: parsed.text;
		const need =
			!fresh &&
			!!(current || fork) &&
			(compact ??
				(prefs.compact === "auto" &&
					heavy(
						pressure(state.messages ?? []),
						prefs.profile,
						current?.updatedAt ?? Date.now(),
					)));
		const {
			id: model,
			effort,
			edits,
			approve,
			guide,
		} = selection(
			state,
			provider,
			text,
			!!images.length || !!parsed.blocks.length,
			fresh,
			need,
			ask,
		);
		const id = await here((e) =>
			ipc.start(e, fresh ? null : thread, {
				provider,
				prompt,
				edits,
				...(approve && { approve }),
				model,
				effort,
				guide,
				budget:
					provider === "claude-code" ? Number(prefs.budget) || null : null,
				images,
				title,
				fork: fork?.from ?? null,
				brief: prefs.brief,
				hints: prefs.hints,
				compact: need,
				ask,
			}),
		);
		if (!id) return false;
		consumeReview(id);
		if (!early.has(id)) question(id, false);
		const now = Date.now();
		const old = threads.find((t) => t.id === id);
		const row: Thread = old
			? {
					...old,
					title: title ?? old.title,
					status: "running",
					updatedAt: now,
					settled: false,
					last: prompt.slice(0, 160),
				}
			: {
					id,
					title: title ?? titled(prompt),
					provider,
					parent: fork?.from ?? null,
					last: prompt.slice(0, 160),
					status: "running",
					updatedAt: now,
					settled: false,
				};
		// A very short turn can end before this answer arrives.
		if (early.has(id)) row.status = early.get(id) as Status;
		early.delete(id);
		set({ threads: [row, ...state.threads.filter((t) => t.id !== id)] });
		if (state.thread === thread && state.fork === fork) await openThread(id);
		return true;
	} catch (e) {
		say(e);
		return false;
	}
}
export async function settleThread(id: string, settled: boolean) {
	try {
		if (!(await perform((e) => ipc.settle(e, id, settled)))) return;
		if (settled) dismissThreadNotice(id);
		set({
			threads: state.threads.map((t) => (t.id === id ? { ...t, settled } : t)),
		});
	} catch (e) {
		say(e);
	}
}
// Only opaque thread IDs survive a restart. Never save prompts or permission grants.
function readQuestions(): string[] {
	try {
		const ids: unknown = JSON.parse(
			localStorage.getItem("covalos.questions.1") ?? "[]",
		);
		return Array.isArray(ids)
			? ids.filter((id) => typeof id === "string").slice(-240)
			: [];
	} catch {
		return [];
	}
}
function question(thread: string, pending: boolean) {
	if (state.questions.includes(thread) === pending) return;
	const questions = pending
		? [...state.questions, thread].slice(-240)
		: state.questions.filter((id) => id !== thread);
	set({
		questions,
		...(!pending && {
			toasts: state.toasts.filter((t) => t.thread !== thread),
		}),
	});
	try {
		localStorage.setItem("covalos.questions.1", JSON.stringify(questions));
	} catch {
		/* Session only. */
	}
}
function asks(m: Message) {
	return (
		m.role === "agent" && parseQuestions(closing(m.body).text).list.length > 0
	);
}
const early = new Map<string, Status>();
export async function stop(thread: string) {
	await here((e) => ipc.stop(e, thread)).catch(say);
}
export async function removeThread(id: string) {
	const title = state.threads.find((t) => t.id === id)?.title;
	if (
		state.prefs.confirmRemove &&
		!confirm(
			trx`¿Borrar «${title}»? Se elimina la conversación. Los archivos del proyecto no cambian.`,
		)
	)
		return;
	try {
		if (!(await perform((e) => ipc.remove(e, id)))) return;
		question(id, false);
		dismissThreadNotice(id);
		set({
			threads: state.threads.filter((t) => t.id !== id),
			chats: state.chats.filter((c) => c !== id),
		});
		if (state.thread === id) void openThread(null);
	} catch (e) {
		say(e);
	}
}

let pendingText = "";
let pendingWrite = "";
let frame = 0;
let painted = 0;
/** The agent finished this file, but some of its text is still being written on screen. */
let ending = false;
/** The disk already has the result of the file being written. */
let landed = false;
const still = matchMedia("(prefers-reduced-motion: reduce)");
/**
 * Deltas arrive in bursts. They are painted once per frame, and code flows in at a pace that
 * follows the backlog: it reads as writing and stays a fraction of a second behind the agent.
 */
function paint(now = 0) {
	frame = 0;
	const patch: Partial<State> = {};
	if (pendingText) patch.draft = state.draft + pendingText;
	pendingText = "";
	if (pendingWrite && state.live) {
		const step = Math.min(50, now - painted);
		const all =
			!now ||
			still.matches ||
			state.prefs.motion === "off" ||
			state.prefs.pace === "instant";
		const size = all
			? pendingWrite.length
			: Math.ceil(
					Math.max(
						step * 0.12,
						pendingWrite.length * (step / (ending ? 90 : 180)),
					),
				);
		patch.live = {
			...state.live,
			text: state.live.text + pendingWrite.slice(0, size),
		};
		pendingWrite = pendingWrite.slice(size);
	}
	painted = now;
	set(patch);
	if (pendingWrite && state.live) soon();
	else if (ending) endLive();
}
const soon = () => {
	if (frame) return;
	// The first frame after a pause must not count the pause as writing time.
	if (performance.now() - painted > 50) painted = performance.now() - 16;
	frame = requestAnimationFrame(paint);
};
const settle = () => {
	if (frame) {
		cancelAnimationFrame(frame);
		paint();
	}
	if (ending) endLive();
};

function receive(e: Event) {
	// A link from the website does not belong to any project.
	if (e.type === "install") return showExtension(e.extension);
	if (e.epoch !== state.view?.epoch) return;
	if (e.type === "files") return void changedOnDisk(e.paths);
	const current = e.thread === state.thread;
	switch (e.type) {
		case "permission":
			set({
				permissions: [
					...state.permissions.filter(
						(p) => p.thread !== e.thread || p.request.id !== e.request.id,
					),
					{ thread: e.thread, request: e.request },
				],
			});
			if (e.request.questions) announce(e.thread, tr("Esperando respuesta"));
			else alertUser();
			break;
		case "permissionEnd": {
			const wasQuestion = state.permissions.some(
				(p) =>
					p.thread === e.thread && p.request.id === e.id && p.request.questions,
			);
			set({
				permissions: state.permissions.filter(
					(p) => p.thread !== e.thread || p.request.id !== e.id,
				),
			});
			if (
				wasQuestion &&
				!state.permissions.some(
					(p) => p.thread === e.thread && p.request.questions,
				)
			)
				dismissThreadNotice(e.thread);
			break;
		}
		case "text":
			if (ending) settle();
			settlePending();
			if (current) {
				pendingText += e.text;
				soon();
			}
			break;
		case "message":
			if (e.message.role === "agent") question(e.thread, asks(e.message));
			if (e.message.role === "user") question(e.thread, false);
			if (current) {
				// The message carries the whole text, so what was left of the draft is not needed.
				pendingText = "";
				set({
					messages: [...(state.messages ?? []), e.message],
					draft: "",
				});
			}
			if (e.message.role === "tool" && e.message.path && !state.live)
				follow(e.message);
			break;
		case "write":
			settle();
			endLive();
			set({
				live: { thread: e.thread, path: e.path, old: e.old, text: "" },
				pending: state.pending.filter((p) => p !== e.path),
			});
			if (state.prefs.follow && idleTyping()) void openFile(e.path, true);
			break;
		case "writeText":
			if (state.live?.thread === e.thread) {
				pendingWrite += e.text;
				soon();
			}
			break;
		case "writeEnd":
			if (state.live?.thread !== e.thread) break;
			ending = true;
			soon();
			break;
		case "status": {
			if (e.status !== "done") question(e.thread, false);
			if (e.status === "done" && e.edited?.length)
				void afterEdits(e.epoch, e.thread, e.edited);
			if (e.status !== "running") {
				dismissThreadNotice(e.thread);
				set({
					permissions: state.permissions.filter((p) => p.thread !== e.thread),
				});
			}
			settle();
			if (state.live?.thread === e.thread) endLive();
			settlePending();
			if (!state.threads.some((t) => t.id === e.thread))
				early.set(e.thread, e.status);
			set({
				threads: state.threads.map((t) =>
					t.id === e.thread
						? { ...t, status: e.status, updatedAt: Date.now() }
						: t,
				),
				others: state.others.map((t) =>
					t.id === e.thread
						? { ...t, status: e.status, updatedAt: Date.now() }
						: t,
				),
				...(current && { draft: "" }),
				...(e.status === "done" && { finished: Date.now() }),
			});
			if (e.status === "done" || e.status === "failed")
				announce(
					e.thread,
					e.status === "failed"
						? tr("Tuvo un error")
						: state.questions.includes(e.thread)
							? tr("Esperando respuesta")
							: tr("Terminó"),
				);
			void loadChanges();
		}
	}
}
function follow(m: Message) {
	const writes = /^(edit|write|multiedit|notebookedit)\n/i.test(m.body);
	if (writes && m.path && state.prefs.follow && idleTyping())
		void openFile(m.path, true);
}
let typed = 0;
export const markTyping = () => {
	typed = performance.now();
	stir();
};
let pause = 0;
/** Luma keeps quiet until the keys rest. */
export function stir() {
	clearTimeout(pause);
	pause = window.setTimeout(() => set({ typing: false }), 1800);
	if (!state.typing) set({ typing: true });
}
let resting = 0;
/** The cursor moved. Its place is kept once it stays still. */
export function rest(path: string, line: number) {
	clearTimeout(resting);
	const epoch = state.view?.epoch;
	resting = window.setTimeout(() => {
		const same = state.spot?.path === path && state.spot.line === line;
		if (state.view?.epoch === epoch && state.active === path && !same)
			set({ spot: { path, line } });
	}, 500);
}
export const point = (pointing: boolean) => {
	if (state.pointing !== pointing) set({ pointing });
};
/** Following a file must never pull the page away from someone who is typing. */
const idleTyping = () => performance.now() - typed > 4000 || typed === 0;

/**
 * The provider saves the file after streaming it, sometimes seconds later when it runs hooks.
 * The proposal stays on screen until the disk changes or the agent moves on.
 */
function endLive() {
	const live = state.live;
	const done = landed;
	pendingWrite = "";
	ending = false;
	landed = false;
	if (!live) return;
	const others = state.pending.filter((p) => p !== live.path);
	set({ live: null, pending: done ? others : [...others, live.path] });
	if (done) void refresh(live.path);
}
function settlePending() {
	const paths = state.pending;
	if (!paths.length) return;
	set({ pending: [] });
	for (const path of paths) void refresh(path);
}

// Files

function patchTab(path: string, patch: Partial<Tab>) {
	set({
		tabs: state.tabs.map((t) => (t.path === path ? { ...t, ...patch } : t)),
	});
	guard();
}
export function reportIssues(path: string, issues: Issue[]) {
	const tab = state.tabs.find((t) => t.path === path);
	if (tab && (tab.issues?.length || issues.length)) patchTab(path, { issues });
}
let guarded = false;
function guard() {
	const dirty = state.tabs.some((t) => t.dirty);
	if (dirty !== guarded) {
		guarded = dirty;
		void ipc.guard(dirty).catch(() => {});
	}
}
export async function openFile(
	path: string,
	quiet = false,
	base?: string,
	fromChat = quiet,
) {
	if (!state.tabs.length && fromChat && state.side === "files")
		set({ autoFold: true });
	// Asking for a file shows the code. Luma opening one does not take the page away.
	if (!quiet && state.web === "open") set({ web: "hidden" });
	if (!quiet && state.map) set({ map: false });
	const known = state.tabs.find((t) => t.path === path);
	if (known) {
		set({ active: path });
		if (base !== undefined) patchTab(path, { base });
		reveal();
		return;
	}
	const blank: Tab = {
		path,
		hash: null,
		readOnly: null,
		dirty: false,
		conflict: false,
		gone: false,
		base: base ?? null,
	};
	const add = (tab: Tab, text: string) => {
		if (state.tabs.some((t) => t.path === path)) return;
		buffers.open(path, text);
		set({ tabs: [...state.tabs, tab], active: path });
		reveal();
	};
	try {
		const doc = await here((e) => ipc.read(e, path));
		if (doc)
			add({ ...blank, hash: doc.hash, readOnly: doc.readOnly }, doc.text);
	} catch (e) {
		// A file the agent is creating does not exist yet.
		if (state.live?.path === path || state.pending.includes(path))
			add(blank, "");
		else if (base !== undefined)
			add({ ...blank, gone: true, readOnly: tr("Este archivo se borró.") }, "");
		else if (!quiet) say(e);
	}
}
export async function changeTree(action: TreeAction) {
	const { path, kind, to } = action;
	const affected = (p: string) => p === path || p.startsWith(`${path}/`);
	const moving = kind === "move" || kind === "trash";
	if (
		moving &&
		(state.tabs.some((t) => affected(t.path) && (t.dirty || t.conflict)) ||
			state.pending.some(affected) ||
			(state.live && affected(state.live.path)))
	)
		throw Error(
			tr("Guardá o resolvé las ediciones pendientes antes de continuar."),
		);
	if (
		to &&
		state.tabs.some((t) => t.path === to || t.path.startsWith(`${to}/`))
	)
		throw Error(tr("El destino ya está abierto."));
	if (!(await perform((e) => ipc.apply(e, action)))) return;
	if (moving) {
		const rename = (p: string) => (to ? to + p.slice(path.length) : null);
		const next = (p: string) => (affected(p) ? rename(p) : p);
		const tabs = state.tabs.flatMap((t) => {
			if (!affected(t.path)) return [t];
			const n = rename(t.path);
			if (n) {
				buffers.move(t.path, n);
				return [{ ...t, path: n, base: null }];
			}
			if (t.dirty) return [{ ...t, gone: true, conflict: true }];
			buffers.close(t.path);
			return [];
		});
		const recentFiles = state.recentFiles
			.map(next)
			.filter((p): p is string => !!p);
		set({
			tabs,
			recentFiles,
			active: (state.active && next(state.active)) ?? tabs[0]?.path ?? null,
		});
	}
	set({ tree: state.tree + 1 });
	void loadChanges();
	if (kind === "file") await openFile(path);
}
/** Back to the original values. The chosen models and provider are not settings of a screen. */
export const resetPrefs = (keys: (keyof Prefs)[]) =>
	setPrefs(Object.fromEntries(keys.map((k) => [k, defaults[k]])));
function dismissThreadNotice(id: string) {
	if (state.toasts.some((t) => t.thread === id))
		set({ toasts: state.toasts.filter((t) => t.thread !== id) });
}
export function closeToast() {
	const first = state.toasts[0];
	if (first) dismissThreadNotice(first.thread);
}
/** Signals a task that ended or asks for something. On screen only when it is out of sight. */
function announce(id: string, text: string) {
	alertUser();
	const mine = state.threads.find((t) => t.id === id);
	const other = state.others.find((t) => t.id === id);
	const visible =
		state.thread === id &&
		document.hasFocus() &&
		!(state.mode === "ide" && state.dock === "folded") &&
		!(state.mode === "ade" && state.sheet && narrow()) &&
		!document.querySelector("dialog[open]");
	if (state.prefs.toast && !visible && (mine || other)) {
		// Keep unanswered questions ahead of transient completion messages.
		const waiting = state.toasts.filter(
			(t) => t.thread !== id && t.text === tr("Esperando respuesta"),
		);
		const toast = {
			thread: id,
			workspace: other?.workspace ?? null,
			title: (mine ?? other)?.title ?? "",
			text,
		};
		set({ toasts: [...waiting, toast] });
	}
}
export function closeFile(path: string) {
	const i = state.tabs.findIndex((t) => t.path === path);
	const tab = state.tabs[i];
	if (
		!tab ||
		(tab.dirty &&
			!confirm(trx`¿Cerrar ${path} y perder los cambios sin guardar?`))
	)
		return;
	const tabs = state.tabs.filter((t) => t.path !== path);
	buffers.close(path);
	set({
		tabs,
		active:
			state.active === path
				? (tabs[Math.min(i, tabs.length - 1)]?.path ?? null)
				: state.active,
	});
	guard();
}
export const edited = (path: string) => {
	const tab = state.tabs.find((t) => t.path === path);
	if (!tab) return;
	const dirty = buffers.dirty(path);
	if (tab.dirty !== dirty) patchTab(path, { dirty });
	clearTimeout(saving);
	if (dirty && state.prefs.autosave === "delay")
		saving = window.setTimeout(() => autosave(path), 1200);
};
let saving = 0;
/** Never while the agent proposes changes for the same file. */
export function autosave(path: string) {
	if (
		state.prefs.autosave !== "off" &&
		state.live?.path !== path &&
		!state.pending.includes(path)
	)
		void saveFile(path, true);
}
export async function saveFile(path: string, alone = false) {
	const tab = state.tabs.find((t) => t.path === path);
	if (!tab?.dirty || tab.hash === null || tab.conflict) return;
	// Cleaning while someone is still typing would move the text under the caret.
	if (!alone)
		buffers.tidy(
			path,
			state.prefs.trim && !/\.mdx?$/i.test(path),
			state.prefs.finalLine,
		);
	const text = buffers.text(path);
	try {
		const hash = await here((e) => ipc.save(e, path, text, tab.hash as string));
		if (hash === null) return;
		buffers.saved(path, text);
		patchTab(path, { hash, dirty: buffers.dirty(path) });
		void loadChanges();
	} catch (e) {
		if (e === "conflict") patchTab(path, { conflict: true });
		else say(e);
	}
}
/** Brings a tab up to date with the disk without touching unsaved edits. */
async function refresh(path: string) {
	if (!state.tabs.some((t) => t.path === path)) return;
	try {
		const doc = await here((e) => ipc.read(e, path));
		const tab = state.tabs.find((t) => t.path === path);
		if (!doc || !tab) return;
		if (tab.dirty) {
			if (doc.hash !== tab.hash) patchTab(path, { conflict: true });
			return;
		}
		if (state.live?.path === path) return;
		buffers.replace(path, doc.text);
		patchTab(path, { hash: doc.hash, readOnly: doc.readOnly, gone: false });
	} catch {
		const tab = state.tabs.find((t) => t.path === path);
		// A proposed file that was never written leaves no trace.
		const waiting = state.live?.path === path || state.pending.includes(path);
		if (waiting) return;
		if (tab?.hash === null) {
			patchTab(path, { dirty: false });
			closeFile(path);
		} else if (tab) patchTab(path, { gone: true });
	}
}
export async function resolveConflict(path: string, keep: "mine" | "disk") {
	try {
		const doc = await here((e) => ipc.read(e, path));
		if (!doc) return;
		if (keep === "disk") {
			buffers.replace(path, doc.text);
			patchTab(path, { hash: doc.hash, dirty: false, conflict: false });
		} else {
			buffers.saved(path, doc.text);
			patchTab(path, { hash: doc.hash, conflict: false, dirty: true });
		}
	} catch (e) {
		say(e);
	}
}
let later = 0;
function changedOnDisk(paths: string[]) {
	editedAgain(paths);
	if (ending && state.live && paths.includes(state.live.path)) landed = true;
	if (state.pending.some((p) => paths.includes(p)))
		set({ pending: state.pending.filter((p) => !paths.includes(p)) });
	for (const tab of state.tabs)
		if (paths.includes(tab.path)) void refresh(tab.path);
	if (paths.some((p) => !p.startsWith(".git/"))) set({ tree: state.tree + 1 });
	clearTimeout(later);
	later = window.setTimeout(() => void loadChanges(), 250);
}
export async function loadChanges() {
	try {
		const changes = await here(ipc.changes);
		if (changes) set({ changes, changesError: null });
	} catch (e) {
		set({ changesError: reason(e) });
	}
}
export async function showChange(path: string) {
	try {
		const base = await here((e) => ipc.base(e, path));
		if (base !== null) await openFile(path, false, base);
	} catch (e) {
		say(e);
	}
}
export async function restored(paths: string[]) {
	editedAgain(paths);
	for (const path of paths) {
		if (state.tabs.some((t) => t.path === path)) {
			await refresh(path);
			const tab = state.tabs.find((t) => t.path === path);
			if (tab?.gone && !tab.dirty) closeFile(path);
			else if (tab?.base !== null) hideChange(path);
		}
	}
	set({ tree: state.tree + 1 });
	void loadChanges();
}
export const hideChange = (path: string) => patchTab(path, { base: null });
export const searchFiles = () => here(ipc.index);
