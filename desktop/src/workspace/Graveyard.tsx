import { Plus, RefreshCw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { tr, trx } from "../i18n";
import type { Decision, Graveyard as Document, WorkspaceApi } from "./api";

export function Graveyard({ api }: { api: WorkspaceApi }) {
	const [doc, setDoc] = useState<Document>();
	const [avoid, setAvoid] = useState("");
	const [reason, setReason] = useState("");
	const [busy, working] = useState(false);
	const [error, setError] = useState("");
	const refresh = useCallback(async () => {
		setError("");
		working(true);
		try {
			setDoc(await api.graveyard());
		} catch (e) {
			if (api.current()) setError(String(e));
		} finally {
			working(false);
		}
	}, [api]);
	useEffect(() => {
		void refresh();
	}, [refresh]);
	async function save(decisions: Decision[], adding = false) {
		if (!doc || busy) return;
		working(true);
		setError("");
		try {
			setDoc(await api.save(doc.revision, decisions));
			if (adding) {
				setAvoid("");
				setReason("");
			}
		} catch (e) {
			if (api.current())
				setError(
					String(e) === "conflict"
						? tr(
								"El archivo cambió en disco. Recargalo para conservar ambas ediciones.",
							)
						: String(e),
				);
		} finally {
			working(false);
		}
	}
	return (
		<>
			<div className="ws-line">
				<div>
					<h2>{tr("Decisiones descartadas")}</h2>
					<p>
						Graveyard · <code>.covalos/graveyard.json</code>
					</p>
				</div>
				<button
					type="button"
					className="icon"
					aria-label={tr("Recargar decisiones")}
					disabled={busy}
					onClick={refresh}
				>
					<RefreshCw />
				</button>
			</div>
			<p>
				{tr(
					"Quedan en el proyecto y se consultan antes de cada turno. Evitá incluir datos privados.",
				)}
			</p>
			{doc?.inherited && (
				<p role="status">
					{tr(
						"Esta tarea heredó las decisiones del proyecto al crearse. Al guardar, se crea un archivo propio en esta rama.",
					)}
				</p>
			)}
			{doc && (
				<form
					className="ws-form"
					onSubmit={(e) => {
						e.preventDefault();
						if (avoid.trim() && reason.trim())
							void save(
								[
									...doc.decisions,
									{ avoid: avoid.trim(), reason: reason.trim() },
								],
								true,
							);
					}}
				>
					<label>
						{tr("Qué descartaste")}
						<input
							required
							maxLength={512}
							value={avoid}
							onChange={(e) => setAvoid(e.target.value)}
						/>
					</label>
					<label>
						{tr("Por qué")}
						<textarea
							required
							maxLength={1024}
							rows={2}
							value={reason}
							onChange={(e) => setReason(e.target.value)}
						/>
					</label>
					<button
						type="submit"
						className="button primary"
						disabled={busy || !avoid.trim() || !reason.trim()}
					>
						<Plus />
						{tr("Guardar decisión")}
					</button>
				</form>
			)}
			{error && (
				<p className="ws-error" role="alert">
					{error}
				</p>
			)}
			{doc?.decisions.length === 0 && (
				<p>{tr("No hay decisiones guardadas.")}</p>
			)}
			{doc?.decisions.map((d, i) => (
				<article className="ws-line ws-decision" key={`${i}-${d.avoid}`}>
					<div>
						<strong>{d.avoid}</strong>
						<p>{d.reason}</p>
					</div>
					<button
						className="icon"
						type="button"
						aria-label={trx`Quitar ${d.avoid}`}
						disabled={busy}
						onClick={() => {
							if (
								confirm(tr("¿Quitar esta decisión del archivo del proyecto?"))
							)
								void save(doc.decisions.filter((_, n) => n !== i));
						}}
					>
						<Trash2 />
					</button>
				</article>
			))}
		</>
	);
}
