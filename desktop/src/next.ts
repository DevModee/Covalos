// What could follow in a conversation. All of it comes from what is already on screen.
import { useEffect, useMemo, useState } from "react";
import { heavy, pressure, recentCache } from "./assist/plan";
import type { verification } from "./checks";
import { tr, trx } from "./i18n";
import type { Message, Thread } from "./ipc";
import { asking, closing, parse } from "./message";
import { useStore } from "./store";

const ASKS =
	/^\s*[¿?]|\?\s*$|^(qu[eé]|c[oó]mo|por qu[eé]|cu[aá]l|d[oó]nde|explic)/i;
const WRITES = /^(write|edit|multiedit|patch)/i;

const RUNS = /^(bash|shell|powershell|command|exec)/i;
const CHECKS =
	/\b(test|tests|check|lint|build|tsc|pytest|clippy|vitest|jest)\b/i;
const plain = (text: string) =>
	text
		.toLowerCase()
		.replace(/[^\p{L}\p{N}]+/gu, " ")
		.trim();

/**
 * The best next step for what the person is after. First what went wrong, then what the agent
 * proposed knowing the goal, then what this turn left undone. Never what was just asked.
 */
export function bestNext(messages: Message[], status?: string) {
	const from = messages.findLastIndex((m) => m.role === "user");
	const asked = from >= 0 ? parse(messages[from].body).text : "";
	if (status === "failed") return tr("Probá de nuevo y decime qué falló");
	if (status === "stopped") return tr("Seguí donde quedaste");
	const turn = messages.slice(from + 1);
	const answer = turn.findLast((m) => m.role === "agent");
	if (!answer) return "";
	// It is waiting for answers: they come first.
	if (asking(answer.body).list.length) return "";
	const proposed = closing(answer.body).next;
	if (proposed && plain(proposed) !== plain(asked)) return proposed;
	const tools = turn.filter((m) => m.role === "tool");
	const wrote = tools.findLastIndex((m) => WRITES.test(m.body));
	if (wrote >= 0) {
		const path = tools[wrote].body.split("\n")[1]?.trim() ?? "";
		const name = path.slice(
			Math.max(...["/", "\\"].map((c) => path.lastIndexOf(c))) + 1,
		);
		const checked = tools
			.slice(wrote + 1)
			.some((m) => RUNS.test(m.body) && CHECKS.test(m.body));
		if (checked) return "";
		return name && name.length < 40
			? trx`Comprobá que ${name} funcione y corregí lo que falle`
			: tr("Comprobá que funcione y corregí lo que falle");
	}
	return ASKS.test(asked)
		? tr("Mostrámelo con un ejemplo de este proyecto")
		: "";
}
export function useNext(on: boolean, review?: ReturnType<typeof verification>) {
	const wanted = useStore((s) => s.prefs.hints);
	const messages = useStore((s) => s.messages);
	const status = useStore(
		(s) => s.threads.find((t) => t.id === s.thread)?.status,
	);
	const tip = useMemo(
		() => (on && wanted && messages?.length ? bestNext(messages, status) : ""),
		[on, wanted, messages, status],
	);
	if (
		!review ||
		review.stale ||
		review.stopped ||
		!tip.startsWith(tr("Comprobá que "))
	)
		return tip;
	if (review.pending) return "";
	if (review.failed || review.issues.length)
		return tr("Revisá los problemas detectados y corregí los que correspondan");
	return review.total ? "" : tip;
}

/** Recheck a long pause even when nothing in the conversation changed. */
export function useWeight(thread: Thread | undefined) {
	const messages = useStore((s) => s.messages);
	const fork = useStore((s) => s.fork);
	const origin = useStore((s) => s.threads.find((t) => t.id === s.fork?.from));
	const { compact, profile } = useStore((s) => s.prefs);
	const [now, tick] = useState(Date.now);
	useEffect(() => {
		const source = thread ?? origin;
		if (!source || compact === "off") return;
		const elapsed = Date.now() - source.updatedAt;
		const timers = [recentCache, 3600001]
			.filter((t) => t > elapsed)
			.map((t) => setTimeout(() => tick(Date.now()), t - elapsed));
		return () => {
			for (const timer of timers) clearTimeout(timer);
		};
	}, [thread, origin, compact]);
	return useMemo(() => {
		const source = thread ?? origin;
		if (!source || compact === "off") return null;
		const p = fork?.weight ?? pressure(messages ?? []);
		return heavy(p, profile, source.updatedAt, Math.max(now, Date.now()))
			? { ...p, auto: compact === "auto" }
			: null;
	}, [thread, messages, compact, profile, now, fork, origin]);
}
