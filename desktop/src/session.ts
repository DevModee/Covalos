import { localUrl } from "./address";
import { current } from "./prefs";
import type { Dock, Mode, State } from "./store";

export const limits = {
	nav: [200, 420],
	tree: [164, 460],
	chat: [280, 820],
} as const;
export type Panel = keyof typeof limits;
export type Widths = Partial<Record<Panel, number>>;
/** A line of a file. */
export type Spot = { path: string; line: number };
type Session = {
	paths: string[];
	active: string | null;
	thread: string | null;
	mode: Mode;
	sheet: boolean;
	dock: Dock;
	chats: string[];
	side: State["side"];
	web: string | null;
	widths: Widths;
	recentFiles: string[];
	spot: Spot | null;
};
const key = (id: string) => `covalos.project.1.${id}`;
const paths = (list: unknown) =>
	Array.isArray(list)
		? [
				...new Set(
					list.filter((p): p is string => typeof p === "string" && !!p),
				),
			]
		: [];
export function readSession(id: string): Session {
	const prefs = current();
	const base: Session = {
		paths: [],
		active: null,
		thread: null,
		mode: prefs.startMode,
		sheet: false,
		dock: prefs.dock,
		chats: [],
		side: "files",
		web: null,
		widths: {},
		recentFiles: [],
		spot: null,
	};
	try {
		const s = JSON.parse(localStorage.getItem(key(id)) ?? "{}");
		base.paths = paths(s.paths);
		base.active = base.paths.includes(s.active) ? s.active : null;
		base.thread = typeof s.thread === "string" ? s.thread : null;
		// Before 1.2 the window kept one of three panes.
		if (s.mode === "ide" || s.pane === "code") base.mode = "ide";
		else if (s.mode === "ade" || s.pane) base.mode = "ade";
		base.sheet = s.sheet === true || s.pane === "split";
		if (["folded", "open", "wide"].includes(s.dock)) base.dock = s.dock;
		base.chats = paths(s.chats).slice(0, 12);
		if (s.side === "changes" || s.side === "problems") base.side = s.side;
		base.web = typeof s.web === "string" ? localUrl(s.web) : null;
		for (const name of Object.keys(limits) as Panel[]) {
			const n = s.widths?.[name];
			if (Number.isFinite(n))
				base.widths[name] = Math.min(
					limits[name][1],
					Math.max(limits[name][0], n),
				);
		}
		base.recentFiles = paths(s.recentFiles).slice(0, 10);
		if (typeof s.spot?.path === "string" && s.spot.line >= 1)
			base.spot = { path: s.spot.path, line: Math.floor(s.spot.line) };
		if (!prefs.restore) {
			base.paths = base.chats = [];
			base.active = base.thread = null;
		}
	} catch {
		/* Ignore malformed local UI settings. */
	}
	return base;
}
/** Forgets tabs, widths and modes. Projects, files and conversations stay. */
export function forgetSessions() {
	const names = Object.keys(localStorage).filter((k) => k.startsWith(key("")));
	for (const name of names) localStorage.removeItem(name);
	return names.length;
}
export function saveSession(s: State) {
	if (!s.view) return;
	// Persist identifiers and dimensions only. Unsaved content and prompts stay out of localStorage.
	const session: Session = {
		paths: s.tabs.filter((t) => t.hash !== null && !t.gone).map((t) => t.path),
		active: s.active,
		thread: s.thread,
		mode: s.mode,
		sheet: s.sheet,
		dock: s.dock,
		chats: s.chats,
		side: s.side,
		web: s.webUrl,
		widths: s.widths,
		recentFiles: s.recentFiles,
		spot: s.spot,
	};
	try {
		localStorage.setItem(key(s.view.workspace.id), JSON.stringify(session));
	} catch {
		/* A full disk must not block typing. */
	}
}
