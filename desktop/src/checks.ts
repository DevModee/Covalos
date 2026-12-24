import { useSyncExternalStore } from "react";
import { tr, trx } from "./i18n";
import {
	type Check,
	ipc,
	type Overview,
	type Problem,
	type Report,
} from "./ipc";
import { ask, get } from "./store";

// Results live here and not in the panel: a check goes on while the person looks at other things.
export type Result = {
	report?: Report;
	error?: string;
	/** The project changed after this ran. */
	stale: boolean;
};
type Review = {
	thread: string;
	paths: string[];
	ids: string[];
	/** Only these queued jobs belong to this review. Manual jobs keep their place. */
	automatic: string[];
	permission: string | undefined;
	stale: boolean;
	pending: boolean;
	stopped: boolean;
};
type Board = {
	review: Review | null;
	epoch: number;
	overview: Overview | null;
	error: string;
	results: Record<string, Result>;
	running: string | null;
	began: number;
	queue: string[];
	/** What the terminal printed with a location. */
	run: Problem[];
};
const blank = (epoch: number): Board => ({
	epoch,
	review: null,
	overview: null,
	error: "",
	results: {},
	running: null,
	began: 0,
	queue: [],
	run: [],
});
let board = blank(0);
const listeners = new Set<() => void>();
const set = (patch: Partial<Board>) => {
	board = { ...board, ...patch };
	for (const l of listeners) l();
};
/** The board of the open project. Another project starts clean. */
const mine = () => {
	const epoch = get().view?.epoch ?? 0;
	if (board.epoch !== epoch) board = blank(epoch);
	return board;
};
export const useBoard = () =>
	useSyncExternalStore((l) => {
		listeners.add(l);
		return () => listeners.delete(l);
	}, mine);

export const titles: Record<Problem["kind"], string> = {
	conflict: tr("Conflictos"),
	deps: tr("Dependencias"),
	syntax: tr("Sintaxis"),
	run: tr("Ejecución"),
	types: tr("Tipos"),
	lint: tr("Estilo"),
	tests: tr("Pruebas"),
	build: tr("Compilación"),
};

export async function survey() {
	const { epoch } = mine();
	if (!epoch) return;
	try {
		const overview = await ipc.checks(epoch);
		if (mine().epoch === epoch) set({ overview, error: "" });
	} catch (e) {
		if (mine().epoch === epoch && e !== "stale") set({ error: String(e) });
	}
}

/** Set by the terminal while it is open. */
export const printed: { read: (() => string) | null } = { read: null };
let last = "";
export async function listen() {
	const { epoch, run } = mine();
	const text = printed.read?.() ?? "";
	const key = `${epoch}:${text}`;
	if (key === last) return;
	last = key;
	if (!text) {
		if (run.length) set({ run: [] });
		return;
	}
	const found = await ipc.runIssues(epoch, text).catch(() => null);
	if (found && mine().epoch === epoch && last === key) set({ run: found });
}

let ended = 0;
/** Files changed: what was found before may no longer be true. */
export function age() {
	const { results } = mine();
	// What a check itself writes arrives a moment after it ends.
	if (Date.now() - ended < 1500) return;
	if (board.review && !board.review.stale)
		set({ review: { ...board.review, stale: true } });
	if (!Object.values(results).some((r) => !r.stale)) return;
	set({
		results: Object.fromEntries(
			Object.entries(results).map(([id, r]) => [id, { ...r, stale: true }]),
		),
	});
}

export function consumeReview(thread: string) {
	const { review, queue } = mine();
	if (review?.thread === thread)
		set({
			review: null,
			queue: queue.filter((id) => !review.automatic.includes(id)),
		});
}
export function editedAgain(paths: string[]) {
	const { review } = mine();
	if (review && !review.stale && paths.some((p) => review.paths.includes(p)))
		set({ review: { ...review, stale: true } });
}
function idle(paths: string[]) {
	const s = get();
	return (
		!s.threads.some((t) => t.status === "running") &&
		!s.tabs.some((t) => paths.includes(t.path) && (t.dirty || t.conflict))
	);
}
export function run(ids: string[]) {
	const { queue, running } = mine();
	const fresh = ids.filter((id) => id !== running && !queue.includes(id));
	// Explicit clicks take precedence over automatic scheduling.
	const review = board.review;
	set({
		queue: [...queue, ...fresh],
		...(review?.automatic.some((id) => ids.includes(id)) && {
			review: {
				...review,
				automatic: review.automatic.filter((id) => !ids.includes(id)),
			},
		}),
	});
	if (!running) void next();
}
async function next() {
	const { epoch, queue } = mine();
	const [id, ...rest] = queue;
	if (!id) return;
	const review = board.review;
	if (review?.automatic.includes(id)) {
		const project = get().view?.workspace.id;
		if (
			!project ||
			review.stale ||
			review.stopped ||
			!idle(review.paths) ||
			get().prefs.verifyProjects[project] !== review.permission
		) {
			set({
				queue: rest.filter((job) => !review.automatic.includes(job)),
				review: { ...review, stopped: true, automatic: [] },
			});
			return void next();
		}
		set({
			review: {
				...review,
				automatic: review.automatic.filter((job) => job !== id),
			},
		});
	}
	set({ running: id, began: Date.now(), queue: rest });
	let result: Result;
	try {
		result = { report: await ipc.check(epoch, id), stale: false };
	} catch (e) {
		result = { error: String(e), stale: false };
	}
	if (mine().epoch !== epoch) return;
	ended = Date.now();
	const results = { ...board.results };
	// Stopping gives no answer: what was known before stays.
	if (!result.report?.stopped) results[id] = result;
	else if (board.review?.ids.includes(id))
		set({ review: { ...board.review, stopped: true } });
	set({ running: null, results });
	void next();
}
export function halt() {
	const { epoch } = mine();
	const review = board.review;
	set({
		queue: [],
		...(review &&
			[board.running, ...board.queue].some(
				(id) => id && review.ids.includes(id),
			) && { review: { ...review, stopped: true } }),
	});
	void ipc.stopCheck(epoch).catch(() => {});
}

/** A completed turn carries only paths whose on-disk changes were verified by the checkpoint. */
export async function afterEdits(
	epoch: number,
	thread: string,
	paths: string[],
) {
	const state = get();
	if (state.view?.epoch !== epoch) return;
	const workspace = state.view.workspace.id;
	// Watcher events for the edits may arrive a little after completion.
	await new Promise((resolve) => setTimeout(resolve, 250));
	if (
		mine().epoch !== epoch ||
		!get().threads.some((t) => t.id === thread && t.status === "done") ||
		!idle(paths)
	)
		return;
	if (board.review) consumeReview(board.review.thread);
	const verify = state.prefs.verifyProjects[workspace];
	const review: Review = {
		thread,
		paths,
		ids: [],
		automatic: [],
		permission: verify,
		stale: false,
		pending: true,
		stopped: false,
	};
	set({ review });
	try {
		const overview = await ipc.checks(epoch);
		if (mine().epoch !== epoch || board.review !== review) return;
		// Nothing runs without a specific opt-in for this workspace. A changed permission wins.
		const allow =
			idle(paths) &&
			get().prefs.verifyProjects[workspace] === verify &&
			(verify === "fast" || verify === "full");
		const ids = allow
			? overview.checks
					.filter(
						(c) =>
							(c.kind === "types" ||
								c.kind === "lint" ||
								(verify === "full" && c.kind === "tests")) &&
							(!c.folder || paths.some((p) => p.startsWith(`${c.folder}/`))),
					)
					.map((c) => c.id)
			: [];
		// A job already running began before these edits were verified.
		if (board.running && ids.includes(board.running)) {
			set({ overview, review: { ...review, pending: false, stopped: true } });
			return;
		}
		const automatic = ids.filter((id) => !board.queue.includes(id));
		const results = { ...board.results };
		for (const id of ids) delete results[id];
		set({
			overview,
			results,
			queue: [...board.queue, ...automatic],
			review: { ...review, ids, automatic, pending: false },
			error: "",
		});
		if (ids.length && !board.running) void next();
	} catch (e) {
		if (mine().epoch === epoch && board.review === review)
			set({
				error: String(e),
				review: { ...review, pending: false, stopped: true },
			});
	}
}

/** Never feed terminal logs or raw command output into a subsequent turn. */
export function verification(thread: string) {
	const { review, overview, results, running, queue } = mine();
	if (!review || review.thread !== thread) return null;
	const { ids, paths } = review;
	const checks = ids.map((id) => results[id]);
	const reports = checks.flatMap((r) => (r?.report ? [r.report] : []));
	const failed = checks.filter(
		(r) => r?.error || r?.report?.ok === false,
	).length;
	const pending =
		review.pending || ids.some((id) => id === running || queue.includes(id));
	const stale =
		review.stale ||
		checks.some((r) => r?.stale) ||
		get().tabs.some((t) => paths.includes(t.path) && (t.dirty || t.conflict));
	const issues = [
		...(overview?.issues ?? []).filter(
			(p) => paths.includes(p.path) || p.kind === "deps",
		),
		...reports.flatMap((r) => r.issues),
		...get()
			.tabs.filter((t) => paths.includes(t.path))
			.flatMap((t) => [
				...(t.issues ?? []).map((i) => ({
					path: t.path,
					line: i.line,
					column: i.column,
					message: i.message,
					warning: false,
				})),
				...(t.conflict
					? [
							{
								path: t.path,
								line: 1,
								column: 1,
								message: tr("Conflicto con el disco"),
								warning: false,
							},
						]
					: []),
			]),
	].filter((p) => !p.warning);
	return {
		pending,
		stale,
		failed,
		issues,
		passed: reports.filter((r) => r.ok).length,
		total: ids.length,
		files: paths.length,
		stopped: review.stopped,
	};
}
export const needsRepair = (thread: string) => {
	const r = verification(thread);
	return (
		!!r &&
		!r.pending &&
		!r.stale &&
		!r.stopped &&
		!!(r.failed || r.issues.length)
	);
};
export function evidence(thread: string): string[] {
	const r = verification(thread);
	if (!r || r.stale || r.pending || r.stopped) return [];
	return [
		...(r.total
			? [
					trx`Comprobaciones locales: ${r.passed} correctas, ${r.failed} fallidas.`,
				]
			: []),
		...r.issues
			.slice(0, 5)
			.map((p) => `${p.path}:${p.line}:${p.column} ${p.message.slice(0, 180)}`),
	];
}

export const place = (p: Problem) => `${p.path}:${p.line}:${p.column}`;
const lines = (list: Problem[]) =>
	list
		.slice(0, 40)
		.map((p) => `${place(p)} ${p.message}`)
		.join("\n") + (list.length > 40 ? trx`\n… y ${list.length - 40} más` : "");
const many = (n: number) => `${n} ${n === 1 ? "problema" : "problemas"}`;

/** Takes the problem to the message box with everything needed to act on it. Nothing is sent. */
export function hand(kind: Problem["kind"], list: Problem[], check?: Check) {
	const report = check && board.results[check.id]?.report;
	const parts = [
		check &&
			`$ ${check.command}${check.folder ? trx`  (en ${check.folder})` : ""}`,
		list.length && lines(list),
		// One problem speaks for itself. A whole check also needs what the tool said.
		report && list.length !== 1 && report.output.slice(-5000),
	].filter(Boolean);
	const one = list.length === 1 ? list[0] : null;
	ask({
		label: one
			? `${titles[kind]} · ${one.path.split("/").pop()}:${one.line}`
			: `${titles[kind]} · ${list.length ? many(list.length) : tr("salida")}`,
		lang: "",
		text: parts.join("\n\n").slice(0, 11_500),
		hint: one ? tr("Arreglá este problema.") : tr("Arreglá estos problemas."),
	});
}
