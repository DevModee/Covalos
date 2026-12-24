import { Play, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { tr } from "../i18n";
import type { Check, Report, WorkspaceApi } from "./api";
import { checkNames, Findings } from "./commands";
import { overlays } from "./editor";
import { shadowQueue } from "./shadow";
import { signals } from "./signals";

export function Verification({
	api,
	automatic,
	enabled,
	onToggle,
}: {
	api: WorkspaceApi;
	automatic: boolean;
	enabled: boolean;
	onToggle: (on: boolean) => void;
}) {
	const [report, show] = useState<Report>();
	const [error, fail] = useState("");
	const [busy, working] = useState<Check | "shadow" | "permission" | null>(
		null,
	);
	const [pending, waiting] = useState(false);
	useEffect(() => {
		if (!enabled || !automatic) return;
		const queue = shadowQueue({
			buffer(paths) {
				const batch = overlays(paths);
				if (!batch.length) waiting(false);
				return batch;
			},
			async check(batch) {
				working("shadow");
				try {
					return await api.shadow(batch);
				} finally {
					working(null);
				}
			},
			publish(value) {
				show(value);
				waiting(false);
				fail("");
			},
			error(e) {
				if (api.current()) {
					fail(String(e));
					waiting(false);
				}
			},
		});
		const unsubscribe = signals.subscribe((epoch, path) => {
			if (epoch !== api.epoch) return;
			waiting(true);
			show(undefined);
			queue.changed(path);
		});
		return () => {
			unsubscribe();
			queue.stop();
		};
	}, [api, enabled, automatic]);
	async function toggle() {
		try {
			fail("");
			if (enabled) {
				await api.stopShadow();
				waiting(false);
			} else {
				working("permission");
				await api.startShadow();
			}
			onToggle(!enabled);
		} catch (e) {
			if (api.current()) fail(String(e));
		} finally {
			working(null);
		}
	}
	async function verify(check: Check) {
		if (busy) return;
		fail("");
		show(undefined);
		working(check);
		try {
			show(await api.verify(check));
		} catch (e) {
			if (api.current()) fail(String(e));
		} finally {
			working(null);
		}
	}
	return (
		<>
			<div>
				<h2>{tr("Verificación")}</h2>
				<p>
					{tr(
						"Ejecutá las herramientas instaladas en una copia de los archivos guardados.",
					)}
				</p>
			</div>
			<div className="ws-checks">
				{(["typecheck", "lint", "test"] as const).map((check) => (
					<button
						type="button"
						className="button"
						key={check}
						disabled={!!busy || pending}
						onClick={() => void verify(check)}
					>
						<Play />
						{busy === check ? tr("Ejecutando…") : checkNames[check]}
					</button>
				))}
			</div>
			{automatic && (
				<div className="ws-line ws-shadow">
					<div>
						<strong>Shadow Spec Runner</strong>
						<p>
							{tr(
								"Verificá también los cambios sin guardar al hacer una pausa. Se detiene al cambiar de proyecto.",
							)}
						</p>
					</div>
					<button
						type="button"
						className="button"
						aria-pressed={enabled}
						disabled={!!busy && busy !== "shadow"}
						onClick={toggle}
					>
						{enabled ? (
							<>
								<Square />
								{tr("Detener")}
							</>
						) : (
							tr("Activar")
						)}
					</button>
				</div>
			)}
			{pending && (
				<p role="status">
					{busy === "shadow"
						? tr("Verificando la última edición…")
						: tr("Esperando una pausa de escritura…")}
				</p>
			)}
			{enabled && !pending && !report && !error && (
				<p role="status">
					{tr(
						"Shadow está activo. Los resultados aparecerán después de editar.",
					)}
				</p>
			)}
			{busy && busy !== "shadow" && busy !== "permission" && (
				<button
					type="button"
					className="ws-link"
					onClick={() => void api.cancel().catch((e) => fail(String(e)))}
				>
					<Square />
					{tr("Cancelar ejecución")}
				</button>
			)}
			{error && (
				<p role="alert" className="ws-error">
					{error}
				</p>
			)}
			{report && <Findings report={report} />}
		</>
	);
}
