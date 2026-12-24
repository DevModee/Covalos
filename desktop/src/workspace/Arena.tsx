import { ArrowUpRight, Columns2, FileCode2, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { tr } from "../i18n";
import { useStore } from "../store";
import { type ArenaRun, ArenaTree } from "./ArenaTree";
import { type Cli, type Comparison, providers, type WorkspaceApi } from "./api";
import { enterTask, freeze } from "./editor";

export function Arena({
	api,
	available,
}: {
	api: WorkspaceApi;
	available: Cli[];
}) {
	const active = useStore((s) => s.active);
	const turnMinutes = useStore((s) => Number(s.prefs.turnMinutes));
	const inputLimit = useStore((s) => Number(s.prefs.inputLimit));
	const budget = useStore((s) => Number(s.prefs.budget) || null);
	const [first, selectA] = useState(available[0]);
	const [second, selectB] = useState(available[1]);
	const [goal, setGoal] = useState("");
	const [run, update] = useState<ArenaRun>();
	const result = run?.result;
	const busy = !!run && !result;
	async function cancel() {
		update((r) => r && { ...r, stopping: true });
		try {
			await api.cancel();
		} catch (e) {
			update((r) => r && { ...r, stopping: false });
			fail(String(e));
		}
	}
	const [error, fail] = useState("");
	async function compare() {
		if (
			!active ||
			!first ||
			!second ||
			first === second ||
			busy ||
			!goal.trim()
		)
			return;
		fail("");
		update({
			goal: goal.trim(),
			path: active,
			pair: [first, second],
			events: [],
		});
		try {
			// Send only the explicit arena goal and file, never ambient terminal
			// diagnostics, edit history or text from other tabs.
			const handoff = {
				...freeze(api.epoch, goal),
				recent: [],
				terminalError: null,
			};
			const comparison: Comparison = await api.arena(
				{
					path: active,
					handoff,
					providers: [first, second],
					inputLimit,
					turnMinutes,
					budget: [first, second].includes("claude-code") ? budget : null,
				},
				(event) => {
					const at = performance.now();
					update((r) => r && { ...r, events: [...r.events, { ...event, at }] });
				},
			);
			const end = performance.now();
			update((r) => r && { ...r, result: comparison, end });
		} catch (e) {
			update(undefined);
			if (api.current()) fail(String(e));
		}
	}
	return (
		<>
			<div>
				<h2>{tr("Arena local")}</h2>
				<p>
					{tr(
						"Compará dos propuestas sobre el mismo archivo del último commit.",
					)}
				</p>
			</div>
			{run ? (
				<ArenaTree
					run={run}
					onStop={() => void cancel()}
					onReset={() => {
						update(undefined);
						fail("");
					}}
				/>
			) : !active ? (
				<p>{tr("Abrí un archivo de texto versionado en el editor.")}</p>
			) : available.length < 2 ? (
				<p>
					{tr(
						"Para comparar se necesitan dos CLI instalados. Disponibles en este equipo:",
					)}{" "}
					{available.map((p) => providers[p]).join(", ") || "ninguno"}.
				</p>
			) : (
				<form
					className="ws-form ws-arena"
					onSubmit={(e) => {
						e.preventDefault();
						void compare();
					}}
				>
					<strong className="ws-target">
						<FileCode2 />
						{active}
					</strong>
					<label>
						{tr("Objetivo común")}
						<textarea
							required
							rows={2}
							maxLength={4096}
							value={goal}
							onChange={(e) => setGoal(e.target.value)}
							disabled={busy}
						/>
					</label>
					<div className="ws-pair">
						{(
							[
								["A", first, selectA],
								["B", second, selectB],
							] as const
						).map(([side, chosen, onChange]) => (
							<label key={side}>
								{tr("Propuesta")} {side}
								<select
									value={chosen}
									onChange={(e) => onChange(e.target.value as Cli)}
									disabled={busy}
								>
									{available.map((p) => (
										<option key={p} value={p}>
											{providers[p]}
										</option>
									))}
								</select>
							</label>
						))}
					</div>
					{first === second && (
						<p role="alert">{tr("Elegí dos CLI distintos.")}</p>
					)}
					<div className="ws-policy">
						<ShieldCheck />
						<div>
							<strong>{tr("Contrato por rama")}</strong>
							<p>
								{tr(
									"Un archivo de hasta 128 KB, una ejecución y cinco minutos.",
								)}
							</p>
						</div>
					</div>
					<small>
						{tr(
							"Cada CLI recibe el archivo de HEAD, el cursor, el objetivo y el Graveyard. Puede consumir saldo. Revisá el código antes de ejecutarlo.",
						)}
					</small>

					<button
						type="submit"
						disabled={!goal.trim() || first === second}
						className="button primary"
					>
						<Columns2 />
						{tr("Comparar propuestas")}
					</button>
				</form>
			)}

			{error && (
				<p role="alert" className="ws-error">
					{error}
				</p>
			)}
			{result && (
				<section className="ws-comparison">
					<div className="ws-pair">
						{result.candidates.map((c, i) => (
							<article key={c.task}>
								<strong>
									{i === 0 ? "A" : "B"} · {providers[c.provider]}
								</strong>
								<small>
									{c.elapsedMs} ms · {c.usage.bytes} {tr("B escritos")}
								</small>
								{c.outcome.kind === "failed" ? (
									<p className="ws-error">{c.outcome.reason}</p>
								) : (
									<>
										{c.outcome.kind === "changed" ? (
											<pre>{c.outcome.diff}</pre>
										) : (
											<p>{tr("Sin cambios.")}</p>
										)}
										<button
											type="button"
											className="ws-link"
											onClick={() =>
												void enterTask(api, c.task, {
													path: result.path,
													line: 1,
													column: 1,
												}).catch((e) => fail(String(e)))
											}
										>
											<ArrowUpRight />
											{tr("Revisar en el editor")}
										</button>
									</>
								)}
							</article>
						))}
					</div>
				</section>
			)}
		</>
	);
}
