import { useEffect, useState } from "react";
import { short } from "./format";
import { locale, tr } from "./i18n";
import { ipc, type Spent } from "./ipc";

const money = (micros: number) =>
	`US$ ${(micros / 1e6).toLocaleString(locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
/** What Covalos itself spent, project by project. `from` is the first day in view. */
export function Spending({ range, turn }: { range: number; turn: number }) {
	const [rows, set] = useState<Spent[] | null>(null);
	const [open, toggle] = useState<string | null>(null);
	const [error, fail] = useState("");
	useEffect(() => {
		let live = true;
		if (turn >= 0)
			ipc.spent().then(
				(r) => live && set(r),
				(e) => live && fail(String(e)),
			);
		return () => {
			live = false;
		};
	}, [turn]);
	const from = new Date().setHours(0, 0, 0, 0) - (range - 1) * 86_400_000;
	const shown = (rows ?? []).filter((r) => !range || r.at >= from);
	const gather = (of: (r: Spent) => string, list: Spent[]) => {
		const found = new Map<string, Spent[]>();
		for (const r of list) found.set(of(r), [...(found.get(of(r)) ?? []), r]);
		return [...found]
			.map(([id, all]) => ({
				id,
				all,
				turns: all.length,
				tokens: all.reduce((n, r) => n + r.input + r.output, 0),
				cost: all.reduce((n, r) => n + (r.cost ?? 0), 0),
				// Codex reports tokens and no money. Leaving it out silently would mislead.
				silent: all.filter((r) => r.cost === null).length,
			}))
			.sort((a, b) => b.cost - a.cost || b.tokens - a.tokens);
	};
	const projects = gather((r) => r.workspace, shown);
	const top = Math.max(1, ...projects.map((p) => p.cost));
	const all = projects.reduce((n, p) => n + p.cost, 0);
	return (
		<section>
			<div className="usage-head">
				<h3>{tr("Gasto por proyecto")}</h3>
				{!!projects.length && (
					<small>
						{money(all)} {tr("en total")}
					</small>
				)}
			</div>
			{error ? (
				<p className="usage-error" role="alert">
					{error}
				</p>
			) : !rows ? null : !projects.length ? (
				<p className="settings-note">
					{tr(
						"Sin tareas de Covalos en este período. Cada turno que termine aparece acá con lo que informó el proveedor.",
					)}
				</p>
			) : (
				<ul className="usage-card spending">
					{projects.map((p) => (
						<li key={p.id}>
							<button
								type="button"
								aria-expanded={open === p.id}
								onClick={() => toggle(open === p.id ? null : p.id)}
							>
								<strong className="clip">{p.all[0].project}</strong>
								<small>
									{p.turns} {p.turns === 1 ? "turno" : "turnos"} ·{" "}
									{short(p.tokens)} tokens
								</small>
								<i style={{ width: `${(p.cost / top) * 100}%` }} />
								<b>{p.silent === p.turns ? tr("Sin costo") : money(p.cost)}</b>
							</button>
							{open === p.id && (
								<ul>
									{gather((r) => r.thread, p.all)
										.slice(0, 8)
										.map((t) => (
											<li key={t.id}>
												<span className="clip">{t.all[0].title}</span>
												<small>
													{t.turns} {t.turns === 1 ? "turno" : "turnos"}
												</small>
												<b>
													{t.silent === t.turns
														? tr("Sin costo")
														: money(t.cost)}
												</b>
											</li>
										))}
								</ul>
							)}
						</li>
					))}
				</ul>
			)}
			{!!projects.length && (
				<p className="settings-note">
					{tr(
						"Sale de las conversaciones guardadas en Covalos: borrar una borra su gasto. Es el costo equivalente que informa Claude; Codex informa tokens y no dinero.",
					)}
				</p>
			)}
		</section>
	);
}
