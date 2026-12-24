import {
	Check,
	ChevronDown,
	History,
	ShieldQuestion,
	Undo2,
	X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { locale, tr, trx } from "./i18n";
import { fromHost } from "./i18n.host";
import { type HistoryFile, ipc, type Preview, type Turn } from "./ipc";
import {
	get,
	here,
	openReplay,
	perform,
	restored,
	say,
	useStore,
} from "./store";

function describeWrite(tool: string, detail: string) {
	if (tool !== "Write" && tool !== "Edit") return null;
	try {
		const input = JSON.parse(detail);
		if (typeof input.file_path !== "string") return null;
		const {
			file_path,
			content,
			old_string,
			new_string,
			replace_all,
			...other
		} = input;
		if (Object.keys(other).length) return null;
		if (
			tool === "Write" &&
			typeof content === "string" &&
			Object.keys(input).length === 2
		)
			return { path: file_path, label: tr("Escribir archivo"), text: content };
		if (
			tool === "Edit" &&
			!("content" in input) &&
			typeof old_string === "string" &&
			typeof new_string === "string" &&
			(replace_all === undefined || typeof replace_all === "boolean")
		)
			return {
				path: file_path,
				label: replace_all
					? tr("Reemplazar todas las coincidencias")
					: tr("Editar archivo"),
				text: trx`Antes\n${old_string}\n\nDespués\n${new_string}`,
			};
	} catch {
		// Unknown tools and unstructured requests stay verbatim.
	}
	return null;
}

/** From the project when the file is inside it. Anything else is shown whole, as it was asked. */
export function within(root: string, path: string) {
	const plain = (p: string) => p.replace(/^\\\\\?\\/, "").replaceAll("\\", "/");
	const [base, full] = [`${plain(root).replace(/\/+$/, "")}/`, plain(path)];
	const inside =
		full.length > base.length &&
		full.toLowerCase().startsWith(base.toLowerCase()) &&
		!full.split("/").includes("..");
	return inside ? full.slice(base.length) : path;
}

export function Permissions() {
	const root = useStore((s) => s.view?.workspace.path ?? "");
	const all = useStore((s) => s.permissions).filter(
		(p) => !p.request.questions,
	);
	const project = useStore((s) => s.view?.workspace.name);
	const current = all[0];
	const title = useStore(
		(s) => s.threads.find((t) => t.id === current?.thread)?.title,
	);
	const [answering, setAnswering] = useState("");
	const [collapsed, fold] = useState("");
	const dirty = useStore((s) =>
		s.tabs.some(
			(t) =>
				t.dirty &&
				current?.request.paths?.some(
					(path) => path.toLowerCase() === t.path.toLowerCase(),
				),
		),
	);
	if (!current) return null;
	const { request: r, thread: id } = current;
	const file = describeWrite(r.tool, r.detail);
	const expanded = collapsed !== r.id;
	async function answer(allow: boolean) {
		if (allow && dirty) return;
		if (
			answering ||
			get().permissions.find((p) => !p.request.questions) !== current
		)
			return;
		setAnswering(r.id);
		try {
			await here((epoch) => ipc.answer(epoch, id, r.id, allow));
		} catch (e) {
			say(e);
		} finally {
			setAnswering("");
		}
	}
	return (
		<section
			key={r.id}
			className="permission surface"
			data-tool={r.tool}
			aria-label={tr("Permiso pendiente")}
		>
			<strong>
				{project} · {title ?? tr("Tarea")}
			</strong>
			<small role="status">
				{tr("Esperando aprobación")}
				{all.length > 1 && trx` · 1 de ${all.length}`}
			</small>
			<button
				type="button"
				className="permission-tool"
				aria-expanded={expanded}
				onMouseDown={(e) => e.preventDefault()}
				onClick={() => fold(expanded ? r.id : "")}
			>
				<ShieldQuestion />
				{file ? file.label : trx`Permiso para ${r.tool}`}
				<ChevronDown />
			</button>
			{file && (
				<bdi dir="ltr" title={file.path}>
					{within(root, file.path)}
				</bdi>
			)}
			{expanded && <pre dir="ltr">{file?.text ?? fromHost(r.detail)}</pre>}
			{expanded && file && (
				<details>
					<summary>
						{tr("Solicitud original ·")} {r.tool}
					</summary>
					<pre dir="ltr">{r.detail}</pre>
				</details>
			)}
			{dirty && (
				<small>{tr("Guardá o descartá tus cambios antes de aprobar.")}</small>
			)}
			<div>
				<button
					type="button"
					className="button"
					disabled={answering === r.id}
					onMouseDown={(e) => e.preventDefault()}
					onClick={() => void answer(false)}
				>
					{tr("Rechazar")}
				</button>
				<button
					disabled={!expanded || dirty || answering === r.id}
					type="button"
					className="button primary"
					onMouseDown={(e) => e.preventDefault()}
					onClick={() => void answer(true)}
				>
					{tr("Permitir una vez")}
				</button>
			</div>
		</section>
	);
}

const statusLabel = {
	conflict: tr("Cambio posterior"),
	restored: tr("Restaurado"),
	unavailable: tr("Sin copia"),
	ready: tr("Disponible"),
};
const kindLabel = {
	modified: tr("Modificado"),
	created: tr("Creado"),
	deleted: tr("Eliminado"),
};
export function Review({ thread }: { thread: string }) {
	const tabs = useStore((s) => s.tabs);
	const [turns, setTurns] = useState<Turn[]>([]),
		[index, setIndex] = useState(0),
		[busy, setBusy] = useState(false);
	const [error, fail] = useState(""),
		[skip, setSkip] = useState<string[]>([]);
	const [peek, inspect] = useState<{ path: string; data: Preview } | null>(
		null,
	);
	const [lines, select] = useState<number[]>([]);
	const box = useRef<HTMLDialogElement>(null);
	// Going back to a step changes what can be undone.
	const watching = useStore((s) => !!s.replay);
	const load = useCallback(async () => {
		const list = await here((epoch) => ipc.history(epoch, thread));
		if (list && get().thread === thread)
			setTurns(list.filter((t) => t.files.length || t.incomplete));
	}, [thread]);
	useEffect(() => {
		if (!watching) void load().catch(say);
	}, [load, watching]);
	const turn = turns[index];
	if (!turn) return null;
	const dirty = (p: string) =>
		tabs.some((t) => t.path === p && (t.dirty || t.conflict));
	const ready = (f: HistoryFile) => f.status === "ready" && !dirty(f.path);
	const selected = turn.files
		.filter((f) => ready(f) && !skip.includes(f.path))
		.map((f) => f.path);
	const partial = lines.length > 0 && !!peek;
	function reset() {
		fail("");
		setSkip([]);
		inspect(null);
		select([]);
	}
	async function preview(path: string) {
		if (peek?.path === path) {
			inspect(null);
			select([]);
			return;
		}
		setBusy(true);
		try {
			const data = await here((e) => ipc.preview(e, thread, turn.id, path));
			if (data) {
				inspect({ path, data });
				select([]);
			}
		} catch (e) {
			fail(String(e));
		} finally {
			setBusy(false);
		}
	}
	async function undo() {
		const paths = partial ? [peek.path] : selected;
		if (!paths.length || paths.some(dirty)) return;
		setBusy(true);
		fail("");
		try {
			const result = await perform((e) =>
				partial
					? ipc.restoreLines(
							e,
							thread,
							turn.id,
							peek.path,
							peek.data.revision,
							lines,
						)
					: ipc.restore(e, thread, turn.id, paths),
			);
			if (result === null) return;
			await restored(paths);
			reset();
			await load();
		} catch (e) {
			fail(String(e));
			await load().catch(say);
		} finally {
			setBusy(false);
		}
	}
	const done =
		!turn.incomplete && turn.files.every((f) => f.status === "restored");
	return (
		<>
			<div className="turn-links">
				<button
					type="button"
					className="review-link"
					onClick={() => {
						reset();
						void load().catch(say);
						box.current?.showModal();
					}}
				>
					{done ? <Check /> : <Undo2 />}
					{done ? tr("Turno restaurado") : tr("Deshacer lo que hizo Luma")}
				</button>
				{!!turns[0].steps && (
					<button
						type="button"
						className="review-link"
						onClick={() => openReplay(thread, turns[0].id)}
					>
						<History />
						{tr("Repetir el turno")}
					</button>
				)}
			</div>
			<dialog
				ref={box}
				aria-label={tr("Revisar turno")}
				className="action-dialog review"
				onCancel={(e) => {
					if (busy) e.preventDefault();
				}}
			>
				<div className="dialog-title">
					<h2>{tr("Revisar turno")}</h2>
					<button
						type="button"
						aria-label={tr("Cerrar revisión")}
						className="icon"
						disabled={busy}
						onClick={() => box.current?.close()}
					>
						<X />
					</button>
				</div>
				<select
					value={index}
					aria-label={tr("Turno")}
					disabled={busy}
					onChange={(e) => {
						setIndex(Number(e.target.value));
						reset();
					}}
				>
					{turns.map((t, i) => (
						<option key={t.id} value={i}>
							{i === 0 ? tr("Último turno") : trx`Turno ${turns.length - i}`} ·{" "}
							{new Date(t.at).toLocaleString(locale)}
						</option>
					))}
				</select>
				{!!turn.steps && (
					<button
						type="button"
						className="review-link"
						disabled={busy}
						onClick={() => {
							box.current?.close();
							openReplay(thread, turn.id);
						}}
					>
						<History />
						{tr("Repetir este turno paso a paso")}
					</button>
				)}
				<p className="meta">
					{tr(
						"Solo se restauran archivos seleccionados que siguen como los dejó Luma. Se conservan tus cambios posteriores.",
					)}
				</p>
				{turn.incomplete && (
					<p className="failure">
						{tr(
							"El punto de restauración es parcial. Puede haber cambios fuera de esta lista.",
						)}
					</p>
				)}
				{turn.files.map((f) => (
					<div key={f.path} className="review-file">
						<label>
							<input
								type="checkbox"
								checked={selected.includes(f.path)}
								disabled={!ready(f) || busy || partial}
								onChange={() =>
									setSkip(
										skip.includes(f.path)
											? skip.filter((p) => p !== f.path)
											: [...skip, f.path],
									)
								}
							/>
							<span>
								{f.path}
								<small>
									{kindLabel[f.kind]} ·{" "}
									{dirty(f.path)
										? tr("Edición pendiente")
										: (f.reason ?? statusLabel[f.status])}
								</small>
							</span>
						</label>
						{f.status !== "unavailable" && (
							<button
								type="button"
								aria-expanded={peek?.path === f.path}
								disabled={busy}
								onClick={() => void preview(f.path)}
							>
								{tr("Comparar")}
								<ChevronDown />
							</button>
						)}
						{peek?.path === f.path && (
							<Lines
								data={peek.data}
								canEdit={ready(f) && !busy}
								lines={lines}
								select={select}
							/>
						)}
					</div>
				))}
				{error && (
					<p className="failure" role="alert">
						{error}
					</p>
				)}
				<div className="dialog-buttons">
					<button
						type="button"
						className="button"
						disabled={busy}
						onClick={() => box.current?.close()}
					>
						{tr("Cerrar")}
					</button>
					<button
						type="button"
						className="button primary"
						disabled={
							busy ||
							(!partial && !selected.length) ||
							!!(partial && dirty(peek.path))
						}
						onClick={() => void undo()}
					>
						{partial
							? trx`Deshacer líneas (${lines.length})`
							: done
								? tr("Restaurado")
								: trx`Deshacer cambios (${selected.length})`}
					</button>
				</div>
			</dialog>
		</>
	);
}
function Lines({
	data,
	canEdit,
	lines,
	select,
}: {
	data: Preview;
	canEdit: boolean;
	lines: number[];
	select: (lines: number[]) => void;
}) {
	const old = data.before?.split("\n"),
		next = data.after?.split("\n");
	return (
		<div className="restore-lines">
			{data.lines.length ? (
				data.lines.map((l) => (
					<label key={l.id}>
						<input
							type="checkbox"
							aria-label={trx`Cambio ${l.id}`}
							disabled={!canEdit}
							checked={lines.includes(l.id)}
							onChange={() =>
								select(
									lines.includes(l.id)
										? lines.filter((n) => n !== l.id)
										: [...lines, l.id],
								)
							}
						/>
						<span>
							{l.beforeLine !== null && (
								<code className="minus">
									− {l.beforeLine} {old?.[l.beforeLine - 1]}
								</code>
							)}
							{l.afterLine !== null && (
								<code className="plus">
									+ {l.afterLine} {next?.[l.afterLine - 1]}
								</code>
							)}
						</span>
					</label>
				))
			) : (
				<>
					<small>{tr("Antes")}</small>
					<pre>{data.before ?? tr("No existía")}</pre>
					<small>{tr("Al finalizar")}</small>
					<pre>{data.originalAfter ?? tr("Eliminado")}</pre>
				</>
			)}
		</div>
	);
}
