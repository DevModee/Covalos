import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { titles, useBoard } from "./checks";
import { tr, trx } from "./i18n";
import { ipc } from "./ipc";
import { parse } from "./message";
import { get, navigate, openFile, showProblems, useStore } from "./store";

// What Luma notices by herself. Everything comes from what the window already knows: nothing is
// sent anywhere and nothing is spent.

/** Luma leaves the conversation while writing in the editor, and comes back after. */
export const useAway = () =>
	useStore(
		(s) =>
			!!s.replay ||
			(!!s.active &&
				(s.mode === "ide" || s.sheet) &&
				(s.live?.path === s.active || s.pending.includes(s.active)) &&
				!s.tabs.find((t) => t.path === s.active)?.dirty),
	);

/** A small store of this module: what was put aside and the preferences of each project. */
const listeners = new Set<() => void>();
let version = 0;
const changed = () => {
	version++;
	for (const l of listeners) l();
};
const useVersion = () =>
	useSyncExternalStore(
		(l) => {
			listeners.add(l);
			return () => listeners.delete(l);
		},
		() => version,
	);
const aside = new Set<string>();
const file = (path: string) => path.split("/").pop() ?? path;

export type Finding = {
	id: string;
	text: string;
	/** What to do about it, on its button. */
	action: string;
	run: () => void;
	/** Where Luma looks while she says it. */
	at?: string;
	kind: "conflict" | "check" | "issue" | "habit";
};
/** What needs attention in the project, the most urgent first. */
export function useFindings(): Finding[] {
	const tabs = useStore((s) => s.tabs);
	const active = useStore((s) => s.active);
	const { overview, results } = useBoard();
	return useMemo(() => {
		const found: Finding[] = [];
		for (const t of tabs)
			if (t.conflict)
				found.push({
					kind: "conflict",
					id: `conflict:${t.path}`,
					text: trx`${file(t.path)} cambió en el disco mientras lo editabas`,
					action: tr("Resolver"),
					run: () => void openFile(t.path),
					at: '.tab[data-active="true"]',
				});
		for (const c of overview?.checks ?? []) {
			const result = results[c.id];
			const report = result?.report;
			if (!report || report.ok || result.stale) continue;
			const n = report.issues.length;
			found.push({
				kind: "check",
				id: `check:${c.id}:${report.millis}:${n}`,
				text: `${titles[c.kind]}: ${n ? `${n}${report.truncated ? "+" : ""} ${n === 1 ? "problema" : "problemas"}` : tr("falló")}${c.folder ? trx` en ${c.folder}` : ""}`,
				action: tr("Ver"),
				run: showProblems,
				at: '[role="tab"][aria-label^="Problemas"]',
			});
		}
		for (const t of tabs) {
			const first = t.issues?.[0];
			if (!first) continue;
			const n = t.issues?.length ?? 0;
			const issue: Finding = {
				kind: "issue",
				id: `issue:${t.path}:${n}`,
				text: trx`${file(t.path)}:${first.line} tiene ${n === 1 ? tr("un error") : `${n} errores`} de sintaxis`,
				action: tr("Ir"),
				run: () =>
					void navigate({
						path: t.path,
						line: first.line,
						column: first.column,
						length: 0,
					}),
				at: ".cm-diagnostic-error",
			};
			if (t.path === active) {
				const at = found.findIndex((f) => f.kind === "issue");
				found.splice(at < 0 ? found.length : at, 0, issue);
			} else found.push(issue);
		}
		return found;
	}, [tabs, active, overview, results]);
}

/** The one thing Luma says now. She keeps quiet while the person writes or she works. */
export function useNudge(): Finding | null {
	useVersion();
	const on = useStore((s) => s.prefs.presence);
	const typing = useStore((s) => s.typing);
	const busy = useStore(
		(s) => s.threads.find((t) => t.id === s.thread)?.status === "running",
	);
	const side = useStore((s) => s.side);
	const active = useStore((s) => s.active);
	const workspace = useStore((s) => s.view?.workspace.id);
	const findings = useFindings();
	// What was put aside and then solved is new if it happens again.
	useEffect(() => {
		if (typing) return;
		for (const id of aside)
			if (!id.startsWith("habit:") && !findings.some((f) => f.id === id))
				aside.delete(id);
	}, [findings, typing]);
	if (!on || typing || busy) return null;
	const seen = (f: Finding) =>
		aside.has(f.id) ||
		// Already in front of the person.
		(f.kind === "check" && side === "problems") ||
		(f.kind === "conflict" && f.id === `conflict:${active}`);
	const found = findings.find((f) => !seen(f));
	if (found) return found;
	const habit = workspace && habits.get(workspace);
	return habit
		? {
				kind: "habit",
				id: `habit:${habit}`,
				text: trx`Lo pediste más de una vez: «${habit}»`,
				action: tr("Recordar"),
				run: () => {
					habits.delete(workspace);
					saveRules(workspace, [...rulesOf(workspace), habit]);
				},
			}
		: null;
}
export function putAside(f: Finding) {
	const workspace = get().view?.workspace.id;
	if (f.kind === "habit" && workspace) {
		const habit = habits.get(workspace);
		habits.delete(workspace);
		if (habit) {
			const kept = load(workspace);
			store(workspace, { ...kept, no: [...kept.no, habit].slice(-40) });
		}
	}
	aside.add(f.id);
	changed();
}
/** Where Luma looks: what she is saying, or else what the person selected. */
export const useAim = (nudge: Finding | null) => {
	const pointing = useStore((s) => s.prefs.presence && s.pointing);
	return nudge?.at ?? (pointing ? ".ask-luma" : null);
};

// Preferences of the project

type Kept = { rules: string[]; no: string[] };
export const RULES = 12;
export const RULE = 200;
const key = (id: string) => `covalos.rules.1.${id}`;
const cache = new Map<string, Kept>();
function load(id: string): Kept {
	const known = cache.get(id);
	if (known) return known;
	const kept: Kept = { rules: [], no: [] };
	try {
		const s = JSON.parse(localStorage.getItem(key(id)) ?? "{}");
		const texts = (list: unknown) =>
			Array.isArray(list)
				? list
						.filter((r): r is string => typeof r === "string" && !!r.trim())
						.map((r) => r.replace(/\s+/g, " ").trim().slice(0, RULE))
				: [];
		kept.rules = texts(s.rules).slice(0, RULES);
		kept.no = texts(s.no);
	} catch {
		/* Ignore malformed local settings. */
	}
	cache.set(id, kept);
	return kept;
}
function store(id: string, kept: Kept) {
	cache.set(id, kept);
	try {
		localStorage.setItem(key(id), JSON.stringify(kept));
	} catch {
		/* They stay for this session. */
	}
	changed();
}
export const rulesOf = (id: string) => load(id).rules;
export const saveRules = (id: string, rules: string[]) =>
	store(id, {
		...load(id),
		rules: [
			...new Set(
				rules
					.map((r) => r.replace(/\s+/g, " ").trim().slice(0, RULE))
					.filter(Boolean),
			),
		].slice(0, RULES),
	});
const none: string[] = [];
export function useRules() {
	useVersion();
	const id = useStore((s) => s.view?.workspace.id);
	return id ? rulesOf(id) : none;
}

/** Proposed by project, until it is answered. */
const habits = new Map<string, string>();
const CUE =
	/(?<!\p{L})(siempre|nunca|jamás|no (?:uses|usar|pongas|agregues|toques|hagas|cambies|borres|escribas)|sin (?!embargo)\p{L}+|en (?:español|castellano|inglés)|prefer[ií]|always|never|don'?t)(?!\p{L})/iu;
const NEGATIVE = /(?<!\p{L})(nunca|jamás|no|sin|never|don'?t)(?!\p{L})/iu;
const FILLER = new Set(
	"que los las una uno unos unas por para con del favor esto esta este eso como pero mas muy todo todos toda todas siempre nunca jamas hace hacelo usa usar uses the and please always never".split(
		" ",
	),
);
const words = (text: string) =>
	new Set(
		text
			.normalize("NFD")
			.replace(/\p{M}/gu, "")
			.toLowerCase()
			.split(/[^\p{L}\p{N}]+/u)
			.filter((w) => w.length > 2 && !FILLER.has(w)),
	);
function same(a: string, b: string) {
	if (NEGATIVE.test(a) !== NEGATIVE.test(b)) return false;
	const [x, y] = [words(a), words(b)];
	const least = Math.min(x.size, y.size);
	if (!least) return false;
	let both = 0;
	for (const w of x) if (y.has(w)) both++;
	return both / least >= 0.75;
}
/** Requests about how to work, not about what to do. */
function manners(body: string) {
	return parse(body)
		.text.replace(/`{3,}[\s\S]*$/, "")
		.split(/[\n;!?]+|[.,:](?=\s|$)/)
		.map((p) =>
			p
				.replace(/\s+/g, " ")
				.trim()
				.replace(
					/^(?:(?:y|e|pero|también|además|por favor|please|and)\s+)+/iu,
					"",
				),
		)
		.filter((p) => p.length > 5 && p.length <= 120 && CUE.test(p));
}
/** The newest request that was already made in another message. `asked` goes from new to old. */
export function habit(asked: string[], known: string[]): string | null {
	const [now = [], ...before] = asked.map(manners);
	for (const phrase of now) {
		if (known.some((k) => same(k, phrase))) continue;
		if (before.some((list) => list.some((p) => same(p, phrase))))
			return phrase[0].toUpperCase() + phrase.slice(1);
	}
	return null;
}
/** After sending. Reads the messages of this project, which are on this computer. */
export async function reflect(sent: string) {
	const view = get().view;
	if (!view || !get().prefs.presence || !manners(sent).length) return;
	const asked = await ipc.asked(view.epoch).catch(() => null);
	if (!asked) return;
	const { id } = view.workspace;
	const { rules, no } = load(id);
	const found =
		rules.length < RULES
			? habit([sent, ...asked.slice(1)], [...rules, ...no])
			: null;
	if (!found) return;
	habits.set(id, found);
	changed();
}

/** True once the nudge has been there a moment, so it does not flicker between two states. */
export function useSettled(id: string | undefined) {
	const [settled, setSettled] = useState<string>();
	useEffect(() => {
		const t = setTimeout(() => setSettled(id), 350);
		return () => clearTimeout(t);
	}, [id]);
	return !!id && settled === id;
}
