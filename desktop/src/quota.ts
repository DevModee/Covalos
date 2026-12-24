import { useSyncExternalStore } from "react";
import { ipc, type Quota } from "./ipc";

/** The ones whose own program answers how much is left. */
export const asked = ["claude-code", "codex", "antigravity"];
/** `silent`: that program is not here or does not say. */
export type Answer = Quota | "silent" | { error: string };

// Kept while the window is open: every place shows the same number, and asking starts a program.
let quotas: Record<string, Answer> = {};
const times: Record<string, number> = {};
const running = new Map<string, Promise<void>>();
const listeners = new Set<() => void>();

export const lowQuota = (provider: string) => !!tight(quotas[provider]);
export const useQuotas = () =>
	useSyncExternalStore(
		(f) => {
			listeners.add(f);
			return () => listeners.delete(f);
		},
		() => quotas,
	);
/** Asks again when the last answer is older than `age`. */
export function refreshQuota(provider: string, age = 60_000) {
	const now = running.get(provider);
	if (now) return now;
	if (
		!asked.includes(provider) ||
		Date.now() - (times[provider] ?? 0) < Math.max(age, 1)
	)
		return Promise.resolve();
	const job = ipc
		.quota(provider)
		.then(
			(q): Answer => q ?? "silent",
			(e): Answer => ({ error: String(e) }),
		)
		.then((answer) => {
			times[provider] = Date.now();
			quotas = { ...quotas, [provider]: answer };
			running.delete(provider);
			for (const f of listeners) f();
		});
	running.set(provider, job);
	return job;
}
export const answered = (a?: Answer): Quota | null =>
	a && a !== "silent" && !("error" in a) ? a : null;
/** The limit closest to its end, once it is worth a warning. */
export function tight(a?: Answer) {
	const now = Date.now() / 1000;
	return answered(a)
		?.limits.filter((l) => l.used >= 90 && (!l.resetsAt || l.resetsAt > now))
		.sort((x, y) => y.used - x.used)[0];
}
