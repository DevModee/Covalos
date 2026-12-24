import { Plus, Split } from "lucide-react";
import { useMemo } from "react";
import { tr, trx } from "./i18n";
import type { Thread } from "./ipc";
import { comboOf, readable } from "./keys";
import { branch, openThread, useStore } from "./store";

/** The conversation everything started from. A lost origin leaves the branch on its own. */
function rootOf(threads: Thread[], id: string) {
	let at = threads.find((t) => t.id === id);
	for (let n = 0; at?.parent && n < 20; n++) {
		const up = threads.find((t) => t.id === at?.parent);
		if (!up) break;
		at = up;
	}
	return at;
}
/** The main conversation and its branches, one click apart. */
export function Family() {
	const threads = useStore((s) => s.threads);
	const thread = useStore((s) => s.thread);
	const fork = useStore((s) => s.fork);
	const near = fork?.from ?? thread;
	const list = useMemo(() => {
		const root = near && rootOf(threads, near);
		if (!root) return [];
		return [
			root,
			...threads
				.filter((t) => t !== root && rootOf(threads, t.id) === root)
				.reverse(),
		];
	}, [threads, near]);
	if (!near || (list.length < 2 && !fork)) return null;
	return (
		<div
			className="family"
			role="tablist"
			aria-label={tr("Ramas de la conversación")}
		>
			{list.map((t, i) => (
				<button
					type="button"
					role="tab"
					key={t.id}
					aria-selected={t.id === thread}
					title={t.title}
					onClick={() => void openThread(t.id)}
				>
					{t.status === "running" ? (
						<i className="ring" />
					) : (
						<i className="dot" data-status={t.status} />
					)}
					<span className="clip">{i ? t.title : tr("Principal")}</span>
				</button>
			))}
			{fork ? (
				<button type="button" role="tab" aria-selected="true">
					<Split />
					<span className="clip">{tr("Rama nueva")}</span>
				</button>
			) : (
				<button
					type="button"
					className="icon"
					aria-label={tr("Otra rama")}
					title={trx`Otra rama desde acá (${readable(comboOf("branch"))})`}
					onClick={() => branch(near)}
				>
					<Plus />
				</button>
			)}
		</div>
	);
}
