import {
	CheckCircle2,
	ChevronDown,
	CircleAlert,
	CircleDashed,
	GitFork,
	RotateCcw,
	Square,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
	type ArenaProgress,
	type Cli,
	type Comparison,
	providers,
} from "./api";
import "./arena.css";

export type ArenaRun = {
	goal: string;
	path: string;
	pair: [Cli, Cli];
	events: (ArenaProgress & { at: number })[];
	result?: Comparison;
	end?: number;
	stopping?: boolean;
};
const labels = {
	generating: "Generando propuesta",
	validating: "Validando archivo",
	changed: "Propuesta lista",
	unchanged: "Sin cambios",
	failed: "Falló",
	waiting: "En espera",
};
const seconds = (ms: number) =>
	`${(Math.max(0, ms) / 1000).toFixed(1).replace(".", ",")} s`;

export function ArenaTree({
	run,
	onStop,
	onReset,
}: {
	run: ArenaRun;
	onStop: () => void;
	onReset: () => void;
}) {
	const { events, result, pair } = run;
	const [now, tick] = useState(() => performance.now());
	const live = !result && !!events.length;
	useEffect(() => {
		if (!live) return;
		const timer = setInterval(() => tick(performance.now()), 250);
		return () => clearInterval(timer);
	}, [live]);
	const rows = pair.map((provider) => {
		const steps = events.filter((e) => e.provider === provider);
		const last = steps.at(-1);
		const candidate = result?.candidates.find((c) => c.provider === provider);
		const stage = candidate?.outcome.kind ?? last?.stage ?? "waiting";
		const running = stage === "generating" || stage === "validating";
		const elapsed =
			candidate?.elapsedMs ??
			(last && last.elapsedMs + (running ? Math.max(0, now - last.at) : 0));
		return { provider, steps, stage, elapsed, running } as const;
	});
	const count = rows.filter((r) => r.running).length;
	const started = events[0];
	const total = Math.max(
		...rows.map((r) => r.elapsed ?? 0),
		started ? (run.end ?? now) - started.at + started.elapsedMs : 0,
	);
	const failed = rows.filter((r) => r.stage === "failed").length;
	const status = result
		? failed
			? `${failed} con error`
			: "Finalizada"
		: run.stopping
			? "Deteniendo…"
			: !started
				? "Preparando…"
				: count
					? `${count} en curso`
					: "Finalizando…";
	return (
		<section className="arena-tree" aria-label="Progreso de Arena">
			<div className="ws-line">
				<strong>
					<GitFork />
					Comparación
				</strong>
				<span role="status" className={failed ? "ws-error" : ""}>
					{status}
				</span>
			</div>
			<div className="arena-branches">
				<strong>{run.goal}</strong>
				<small>
					{run.path}
					{result && ` · ${result.base.slice(0, 8)}`}
				</small>
				{rows.map(({ provider, steps, stage, elapsed, running }) => {
					const Icon =
						running || stage === "waiting"
							? CircleDashed
							: stage === "failed"
								? CircleAlert
								: CheckCircle2;
					return (
						<details key={provider} data-stage={stage} open={running}>
							<summary>
								<Icon />
								<b>{providers[provider]}</b>
								<span>{labels[stage]}</span>
								<time>{elapsed !== undefined ? seconds(elapsed) : "—"}</time>
								<ChevronDown />
							</summary>
							<div>
								{steps
									.filter(
										(s) => s.stage === "generating" || s.stage === "validating",
									)
									.map((s) => (
										<small key={s.stage}>
											{labels[s.stage]} · {seconds(s.elapsedMs)}
										</small>
									))}
								{!steps.length && !result && (
									<small>Esperando el inicio del proveedor.</small>
								)}
								{!running && stage !== "waiting" && (
									<small>
										{labels[stage]} · {seconds(elapsed ?? 0)}
									</small>
								)}
							</div>
						</details>
					);
				})}
			</div>
			<div className="ws-line">
				<small>
					Tiempo total · <b>{started || result ? seconds(total) : "—"}</b>
				</small>
				{result ? (
					<button type="button" className="button" onClick={onReset}>
						<RotateCcw />
						Nueva comparación
					</button>
				) : (
					<button
						type="button"
						className="button"
						onClick={onStop}
						disabled={run.stopping}
					>
						<Square />
						Detener comparación
					</button>
				)}
			</div>
		</section>
	);
}
