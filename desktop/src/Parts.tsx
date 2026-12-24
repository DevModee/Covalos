import {
	AppWindow,
	BookOpen,
	Calculator,
	Database,
	FlaskConical,
	Palette,
	Puzzle,
	Server,
	Settings2,
} from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { tr, trx } from "./i18n";
import type { Graph } from "./ipc";
import {
	columns,
	listed,
	type Part,
	type PartKey,
	partOf,
	parts,
	sortParts,
} from "./kinds";
import { openFile } from "./store";

export const icons = {
	screens: AppWindow,
	pieces: Puzzle,
	styles: Palette,
	logic: Calculator,
	server: Server,
	data: Database,
	tests: FlaskConical,
	docs: BookOpen,
	setup: Settings2,
};
const base = (path: string) => path.slice(path.lastIndexOf("/") + 1);
type Line = { from: PartKey; to: PartKey; d: string; weight: number };

/** The project as the parts of an app, what each one is for and what Luma is doing in it. */
export function Parts({
	graph,
	touched,
	writing,
}: {
	graph: Graph;
	/** What this task used, and whether it changed it. */
	touched: Map<string, boolean>;
	writing: string | null;
}) {
	const list = useMemo(() => sortParts(graph), [graph]);
	const [chosen, choose] = useState<PartKey | null>(null);
	const box = useRef<HTMLDivElement>(null);
	const [lines, setLines] = useState<Line[]>([]);
	const recent = [...touched.keys()].at(-1);
	const busy = writing ? partOf(writing) : null;
	useLayoutEffect(() => {
		const el = box.current;
		if (!el) return;
		const measure = () => {
			const o = el.getBoundingClientRect();
			const at = new Map(
				[...el.querySelectorAll<HTMLElement>("[data-part]")].map((c) => {
					const r = c.getBoundingClientRect();
					return [
						c.dataset.part as PartKey,
						{
							x: r.left - o.left + r.width / 2,
							y: r.top - o.top + r.height / 2,
						},
					];
				}),
			);
			setLines(
				list.flatMap((p) =>
					[...p.uses].flatMap(([to, n]) => {
						const [a, b] = [at.get(p.key), at.get(to)];
						if (!a || !b) return [];
						const flat = Math.abs(a.x - b.x) > Math.abs(a.y - b.y);
						const d = flat
							? `M${a.x} ${a.y}C${(a.x + b.x) / 2} ${a.y} ${(a.x + b.x) / 2} ${b.y} ${b.x} ${b.y}`
							: `M${a.x} ${a.y}C${a.x} ${(a.y + b.y) / 2} ${b.x} ${(a.y + b.y) / 2} ${b.x} ${b.y}`;
						return [
							{
								from: p.key,
								to,
								d,
								weight: 1.4 + Math.min(4, Math.log2(n + 1) * 0.7),
							},
						];
					}),
				),
			);
		};
		const watcher = new ResizeObserver(measure);
		watcher.observe(el);
		return () => watcher.disconnect();
	}, [list]);
	const top = useMemo(
		() =>
			list
				.flatMap((p) => p.files)
				.filter((f) => f.used)
				.sort((a, b) => b.used - a.used)
				.slice(0, 6),
		[list],
	);
	const part = list.find((p) => p.key === chosen);
	const users = list.filter((p) => chosen && p.uses.has(chosen));
	const near = new Set([
		...(part?.uses.keys() ?? []),
		...users.map((p) => p.key),
	]);
	return (
		<div className="parts">
			<div className="parts-field" ref={box}>
				<svg aria-hidden="true">
					{lines.map((l) => {
						const own = l.from === chosen || l.to === chosen;
						const quiet =
							parts[l.from][2] === "help" || parts[l.to][2] === "help";
						if (quiet && !own) return null;
						return (
							<path
								key={`${l.from}-${l.to}`}
								d={l.d}
								strokeWidth={l.weight}
								data-own={own}
								data-dim={!!chosen && !own}
								data-live={!!busy && (l.from === busy || l.to === busy)}
							/>
						);
					})}
				</svg>
				{columns.map(([id, title]) => {
					const own = list.filter((p) => parts[p.key][2] === id);
					if (!own.length) return null;
					return (
						<section key={id} data-column={id} aria-label={title}>
							<h4>{title}</h4>
							{own.map((p) => {
								const Icon = icons[p.key];
								const [name, about] = parts[p.key];
								const mine = [...touched].filter(([f]) => partOf(f) === p.key);
								const changed = mine.filter(([, wrote]) => wrote).length;
								const doing =
									busy === p.key && writing
										? trx`Luma escribe ${base(writing)}`
										: changed
											? `${changed} ${changed === 1 ? tr("cambio") : tr("cambios")}`
											: recent && partOf(recent) === p.key
												? trx`Luma miró ${base(recent)}`
												: "";
								return (
									<button
										type="button"
										key={p.key}
										className="part"
										data-part={p.key}
										data-busy={busy === p.key}
										data-changed={changed > 0}
										data-dim={!!chosen && chosen !== p.key && !near.has(p.key)}
										aria-pressed={chosen === p.key}
										onClick={() => choose(chosen === p.key ? null : p.key)}
									>
										<i>
											<Icon aria-hidden="true" />
										</i>
										<span>
											<strong>{name}</strong>
											<small>{about}</small>
											{doing && <em className="clip">{doing}</em>}
										</span>
										<b title={trx`${p.files.length} archivos`}>
											{p.files.length}
										</b>
									</button>
								);
							})}
						</section>
					);
				})}
			</div>
			<div className="parts-about" aria-live="polite">
				{part ? (
					<>
						<p>
							<strong>{parts[part.key][0]}</strong>
							{part.uses.size
								? trx` usa ${listed([...part.uses.keys()])}. `
								: tr(" no depende de otras partes. ")}
							{users.length
								? trx`Si la cambiás, revisá ${listed(users.map((p) => p.key))}.`
								: tr("Podés cambiarla sin afectar al resto.")}
						</p>
						<Files list={part.files} touched={touched} />
					</>
				) : (
					<>
						<p>
							{tr(
								"Las líneas unen las partes que trabajan juntas. Tocá una para ver qué revisar si la cambiás. Los archivos más importantes:",
							)}
						</p>
						<Files list={top} touched={touched} />
					</>
				)}
			</div>
		</div>
	);
}

function Files({
	list,
	touched,
}: {
	list: Part["files"];
	touched: Map<string, boolean>;
}) {
	return (
		<ul>
			{list.slice(0, 8).map((f) => (
				<li key={f.path}>
					<button
						type="button"
						title={
							f.used
								? `${f.path} · ${f.used === 1 ? tr("lo usa 1 archivo") : trx`lo usan ${f.used} archivos`}`
								: f.path
						}
						data-changed={touched.get(f.path)}
						onClick={() => void openFile(f.path)}
					>
						<span className="clip">{base(f.path)}</span>
					</button>
				</li>
			))}
			{list.length > 8 && (
				<li>
					<small>
						{tr("y")} {list.length - 8} {tr("más")}
					</small>
				</li>
			)}
		</ul>
	);
}
