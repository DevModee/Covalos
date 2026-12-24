import {
	Archive,
	ArrowUpRight,
	FileCode2,
	FolderGit2,
	Plus,
	RotateCcw,
	Inbox as Tray,
	X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { tr } from "../i18n";
import type { Handoff, Task, TaskState, WorkspaceApi } from "./api";
import { enterTask, freeze } from "./editor";

const labels: Record<TaskState, string> = {
	preparing: tr("Preparando"),
	open: tr("Abierta"),
	review: tr("Para revisar"),
	interrupted: tr("Interrumpida"),
	archived: tr("Archivada"),
};
export function Intent({ intent }: { intent: Handoff }) {
	const { cursor, recent, terminalError } = intent;
	if (!cursor && !recent.length && !terminalError) return null;
	return (
		<div className="ws-intent">
			{cursor && (
				<span>
					<FileCode2 /> {cursor.path}:{cursor.line}:{cursor.column}
				</span>
			)}
			{recent.length > 0 && (
				<details>
					<summary>
						{tr("Ediciones recientes (")}
						{recent.length})
					</summary>
					{recent.map((edit, index) => (
						<code key={`${index}-${edit.path}`}>
							{edit.path} · L{edit.firstLine}–{edit.lastLine}
						</code>
					))}
				</details>
			)}
			{terminalError && <code className="ws-error">{terminalError}</code>}
		</div>
	);
}

export function Inbox({ api }: { api: WorkspaceApi }) {
	const [archived, setArchived] = useState(false);
	const [tasks, setTasks] = useState<Task[] | null>(null);
	const [error, setError] = useState("");
	const [busy, working] = useState(false);
	const [version, refresh] = useState(0);
	const [draft, setDraft] = useState<Handoff | null>(null);
	useEffect(() => {
		let live = true;
		setError("");
		api.inbox(archived).then(
			(rows) => {
				if (live) setTasks(rows);
			},
			(e) => {
				if (live) setError(String(e));
			},
		);
		return () => {
			live = false;
		};
	}, [api, archived, version]);
	async function submit(run: () => Promise<unknown>) {
		working(true);
		setError("");
		try {
			await run();
			if (!api.current()) return;
			refresh((v) => v + 1);
		} catch (e) {
			if (api.current()) setError(String(e));
		} finally {
			working(false);
		}
	}
	return (
		<>
			<div className="ws-line">
				<div>
					<h2>{tr("Bandeja de tareas")}</h2>
					<p>{tr("Una rama y una carpeta de Git por tarea.")}</p>
				</div>
				{!draft && (
					<button
						type="button"
						className="button primary"
						disabled={busy}
						onClick={() => setDraft(freeze(api.epoch, ""))}
					>
						<Plus />
						{tr("Nueva tarea")}
					</button>
				)}
			</div>
			{draft && (
				<form
					className="ws-form"
					onSubmit={(e) => {
						e.preventDefault();
						if (busy || !draft.intention.trim()) return;
						void submit(async () => {
							await api.create({ ...draft, intention: draft.intention.trim() });
							setDraft(null);
							setArchived(false);
						});
					}}
				>
					<div className="ws-line">
						<strong>{tr("Relevo")}</strong>
						<button
							type="button"
							className="icon"
							disabled={busy}
							aria-label={tr("Cancelar tarea")}
							onClick={() => setDraft(null)}
						>
							<X />
						</button>
					</div>
					<label>
						{tr("Intención")}
						<textarea
							required
							maxLength={4096}
							rows={2}
							placeholder={tr("Qué querés resolver y qué conviene preservar")}
							value={draft.intention}
							onChange={(e) =>
								setDraft({ ...draft, intention: e.target.value })
							}
						/>
					</label>
					<Intent intent={draft} />
					{draft.terminalError && (
						<button
							type="button"
							className="ws-link"
							onClick={() => setDraft({ ...draft, terminalError: null })}
						>
							{tr("Omitir error de terminal")}
						</button>
					)}
					<small>
						{tr(
							"Parte del último commit. Tus cambios locales se quedan acá. El relevo acompaña los turnos que inicies dentro de la tarea.",
						)}
					</small>
					<button
						type="submit"
						className="button primary"
						disabled={busy || !draft.intention.trim()}
					>
						<FolderGit2 />
						{busy ? tr("Creando…") : tr("Crear tarea aislada")}
					</button>
				</form>
			)}
			<fieldset className="ws-filter" aria-label={tr("Estado de tareas")}>
				{[false, true].map((key) => (
					<button
						key={String(key)}
						type="button"
						aria-pressed={key === archived}
						disabled={busy}
						onClick={() => {
							if (archived !== key) {
								setTasks(null);
								setArchived(key);
							}
						}}
					>
						{key ? tr("Archivadas") : tr("Activas")}
					</button>
				))}
			</fieldset>
			{error && (
				<p className="ws-error" role="alert">
					{error}
				</p>
			)}
			{!tasks && !error && <p role="status">{tr("Leyendo tareas…")}</p>}
			{tasks?.length === 0 && (
				<div className="ws-empty">
					<Tray />
					<strong>
						{archived
							? tr("No hay tareas archivadas")
							: tr("No hay tareas activas")}
					</strong>
					<p>
						{archived
							? tr("Archivar conserva la rama y sus archivos.")
							: tr("Podés crear una tarea y editarla por tu cuenta.")}
					</p>
				</div>
			)}
			{tasks?.map((task) => (
				<article key={task.id} className="ws-task">
					<div className="ws-line">
						<strong>{task.handoff.intention}</strong>
						<small>{labels[task.state]}</small>
					</div>
					<small title={task.branch}>
						{tr("Rama")} {task.branch.slice(0, 21)}… · Base{" "}
						{task.base.slice(0, 8)}
					</small>
					<Intent intent={task.handoff} />
					<div className="ws-actions">
						{!archived && task.state !== "preparing" && (
							<button
								type="button"
								className="ws-link"
								disabled={busy}
								onClick={() =>
									void submit(() =>
										enterTask(api, task.id, task.handoff.cursor),
									)
								}
							>
								<ArrowUpRight />
								{tr("Abrir en el editor")}
							</button>
						)}
						{(task.state === "open" || task.state === "review") && (
							<button
								type="button"
								disabled={busy}
								onClick={() =>
									void submit(() =>
										api.change(task, task.state === "open" ? "review" : "open"),
									)
								}
							>
								{task.state === "open"
									? tr("Pasar a revisión")
									: tr("Volver a editar")}
							</button>
						)}
						<button
							type="button"
							disabled={busy}
							onClick={() =>
								void submit(() =>
									api.change(task, archived ? "open" : "archived"),
								)
							}
						>
							{archived ? (
								<>
									<RotateCcw />
									{tr("Reabrir")}
								</>
							) : (
								<>
									<Archive />
									{tr("Archivar")}
								</>
							)}
						</button>
					</div>
				</article>
			))}
		</>
	);
}
