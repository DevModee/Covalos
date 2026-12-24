import {
	ChevronRight,
	Play,
	RefreshCw,
	Sparkles,
	Square,
	Check as Tick,
	X,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { halt, hand, listen, run, survey, titles, useBoard } from "./checks";
import { FileIcon } from "./FileIcon";
import { locale, tr, trx } from "./i18n";
import type { Check, Problem } from "./ipc";
import { navigate, type Tab, useStore } from "./store";
import "./styles/problems.css";

const name = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const folder = (path: string) =>
	path.slice(0, Math.max(0, path.lastIndexOf("/")));
const count = (n: number, one: string, more: string) =>
	`${n} ${n === 1 ? one : more}`;

/** What the open files already know: syntax, and versions that clash with the disk. */
export const fromTabs = (tabs: Tab[]): Problem[] =>
	tabs.flatMap((t) => [
		...(t.conflict
			? [
					{
						kind: "conflict" as const,
						path: t.path,
						line: 1,
						column: 1,
						warning: false,
						message: tr("Cambió en el disco mientras lo editabas."),
					},
				]
			: []),
		...(t.issues ?? []).map((i) => ({
			kind: "syntax" as const,
			path: t.path,
			line: i.line,
			column: i.column,
			warning: false,
			message: i.message,
		})),
	]);

const time = (ms: number) =>
	ms < 1000
		? `${Math.max(1, Math.round(ms))} ms`
		: ms < 60_000
			? `${(ms / 1000).toLocaleString(locale, { maximumFractionDigits: 1 })} s`
			: `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`;

export default function Problems() {
	const board = useBoard();
	const tabs = useStore((s) => s.tabs);
	const tree = useStore((s) => s.tree);
	const changes = useStore((s) => s.changes);
	// Several files may change at once. One look is enough.
	useEffect(() => {
		const timer = setTimeout(survey, board.overview ? 400 : 0);
		return () => clearTimeout(timer);
	}, [tree, changes, board.epoch]);
	useEffect(() => {
		void listen();
		const timer = setInterval(listen, 1500);
		return () => clearInterval(timer);
	}, []);
	const now = useMemo(
		() => [...fromTabs(tabs), ...(board.overview?.issues ?? []), ...board.run],
		[tabs, board.overview, board.run],
	);
	const checks = board.overview?.checks ?? [];
	const found = [
		...now,
		...checks.flatMap((c) => board.results[c.id]?.report?.issues ?? []),
	];
	const errors = found.filter((p) => !p.warning).length;
	const warnings = found.length - errors;
	const broken = checks.filter((c) => {
		const r = board.results[c.id];
		return r?.error || (r?.report && !r.report.ok && !r.report.issues.length);
	}).length;
	const checked = checks.some((c) => board.results[c.id]);
	const busy = !!board.running;
	return (
		<section className="problems" aria-label={tr("Problemas del proyecto")}>
			<header>
				<p role="status">
					{board.error ||
						(!board.overview
							? tr("Revisando el proyecto…")
							: found.length
								? [
										errors && count(errors, "error", "errores"),
										warnings && count(warnings, "advertencia", "advertencias"),
									]
										.filter(Boolean)
										.join(" · ")
								: broken
									? count(
											broken,
											tr("comprobación falló"),
											"comprobaciones fallaron",
										)
									: checked
										? tr("Sin problemas en lo comprobado")
										: tr("Nada a la vista"))}
				</p>
				{board.error ? (
					<button
						type="button"
						className="icon"
						aria-label={tr("Reintentar")}
						title={tr("Reintentar")}
						onClick={() => void survey()}
					>
						<RefreshCw />
					</button>
				) : (
					checks.length > 1 && (
						<button
							type="button"
							className="button"
							aria-label={busy ? tr("Detener") : tr("Comprobar todo")}
							title={busy ? tr("Detener") : tr("Comprobar todo")}
							onClick={() => (busy ? halt() : run(checks.map((c) => c.id)))}
						>
							{busy ? <Square /> : <Play />}
							<span>{busy ? tr("Detener") : tr("Comprobar todo")}</span>
						</button>
					)
				)}
			</header>
			<div className="problems-body">
				{(["conflict", "deps", "syntax", "run"] as const).map((kind) => {
					const list = now.filter((p) => p.kind === kind);
					return (
						!!list.length && (
							<Group
								key={kind}
								title={titles[kind]}
								list={list}
								onHand={() => hand(kind, list)}
							/>
						)
					);
				})}
				{!!checks.length && <h3>{tr("Comprobaciones")}</h3>}
				{checks.map((c) => (
					<Row key={c.id} check={c} />
				))}
				{board.overview && !checks.length && (
					<p className="meta empty">
						{tr(
							"No encontré tipos, pruebas ni compilación para correr. Salen de package.json, Cargo.toml, go.mod o pyproject.toml.",
						)}
					</p>
				)}
			</div>
		</section>
	);
}

function Group({
	title,
	list,
	onHand,
}: {
	title: string;
	list: Problem[];
	onHand: () => void;
}) {
	return (
		<details className="problem-group" open>
			<summary>
				<ChevronRight />
				<b>{title}</b>
				<small className="tally">{list.length}</small>
				<Hand label={trx`Pedir a Luma: ${title}`} onClick={onHand} />
			</summary>
			<Places list={list} />
		</details>
	);
}

function Hand({ label, onClick }: { label: string; onClick: () => void }) {
	return (
		<button
			type="button"
			className="icon hand"
			aria-label={label}
			title={tr("Llevar a Luma")}
			onClick={(e) => {
				e.preventDefault();
				e.stopPropagation();
				onClick();
			}}
		>
			<Sparkles />
		</button>
	);
}

function Row({ check }: { check: Check }) {
	const board = useBoard();
	const result = board.results[check.id];
	const { report, error } = result ?? {};
	const running = board.running === check.id;
	const waiting = board.queue.includes(check.id);
	const [open, setOpen] = useState<boolean | null>(null);
	const bad = !!error || (report && !report.ok);
	const list = report?.issues ?? [];
	const more = !!error || !!list.length || (bad && !!report?.output);
	const shown = more && (open ?? true);
	const title = titles[check.kind];
	const state = running
		? "running"
		: waiting
			? "waiting"
			: !result
				? "idle"
				: bad
					? "bad"
					: "good";
	return (
		<div className="check" data-state={state} data-stale={result?.stale}>
			<div className="check-row">
				<button
					type="button"
					className="check-main"
					aria-expanded={more ? shown : undefined}
					onClick={() => (more ? setOpen(!shown) : run([check.id]))}
				>
					<i className="check-mark" aria-hidden="true">
						{state === "good" ? <Tick /> : state === "bad" ? <X /> : null}
					</i>
					<span className="check-name">
						<b>{title}</b>
						<code className="clip" title={check.command}>
							{check.folder && `${check.folder} · `}
							{check.command}
						</code>
					</span>
					<small className="check-state">
						{running ? (
							<Clock from={board.began} />
						) : waiting ? (
							tr("En espera")
						) : !result ? (
							""
						) : result.stale ? (
							<span
								className="old"
								title={tr("El proyecto cambió después de esta comprobación.")}
							>
								{tr("Anterior")}
							</span>
						) : list.length ? (
							`${list.length}${report?.truncated ? "+" : ""}`
						) : bad ? (
							<span className="sr">{tr("Falló")}</span>
						) : (
							time(report?.millis ?? 0)
						)}
					</small>
				</button>
				{bad && !running && (
					<Hand
						label={trx`Pedir a Luma: ${title}`}
						onClick={() => hand(check.kind, list, check)}
					/>
				)}
				<button
					type="button"
					className="icon"
					aria-label={`${running ? tr("Detener") : tr("Comprobar")}: ${title}${check.folder ? trx` en ${check.folder}` : ""}`}
					title={
						running ? tr("Detener") : result ? tr("Repetir") : tr("Comprobar")
					}
					disabled={waiting}
					onClick={() => (running ? halt() : run([check.id]))}
				>
					{running ? <Square /> : result ? <RefreshCw /> : <Play />}
				</button>
			</div>
			{shown &&
				(list.length ? (
					<Places list={list} check={check} />
				) : (
					<pre className="check-output">
						{error || report?.output.split("\n").slice(-24).join("\n")}
					</pre>
				))}
		</div>
	);
}

function Clock({ from }: { from: number }) {
	const [at, tick] = useState(Date.now());
	useEffect(() => {
		const timer = setInterval(() => tick(Date.now()), 1000);
		return () => clearInterval(timer);
	}, []);
	return `${Math.max(0, Math.floor((at - from) / 1000))} s`;
}

function Places({ list, check }: { list: Problem[]; check?: Check }) {
	const groups = new Map<string, Problem[]>();
	for (const p of list) groups.set(p.path, [...(groups.get(p.path) ?? []), p]);
	return [...groups].map(([path, items]) => (
		<div className="place" key={path}>
			<p title={path}>
				<FileIcon name={name(path)} />
				<span className="clip">{name(path)}</span>
				<small className="clip">{folder(path)}</small>
			</p>
			{items.map((p) => (
				<div className="problem" key={`${p.line}:${p.column}:${p.message}`}>
					<button
						type="button"
						data-warning={p.warning}
						title={p.message}
						onClick={() => void navigate({ ...p, length: 0 })}
					>
						<small>{p.line}</small>
						<span>{p.message}</span>
					</button>
					<Hand
						label={trx`Pedir a Luma: línea ${p.line} de ${name(path)}`}
						onClick={() => hand(p.kind, [p], check)}
					/>
				</div>
			))}
		</div>
	));
}
