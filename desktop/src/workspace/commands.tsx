import {
	ArrowUpRight,
	CircleAlert,
	Minus,
	Check as Passed,
} from "lucide-react";
import { useState } from "react";
import { tr, trx } from "../i18n";
import {
	get,
	navigate,
	say,
	setMode,
	toggleTerminal,
	useStore,
} from "../store";
import { type Check, type Command, type Report, workspace } from "./api";
import "./workspace.css";

export const checkNames: Record<Check, string> = {
	typecheck: tr("Tipos"),
	lint: "Lint",
	test: tr("Pruebas"),
};

export function Findings({ report }: { report: Report }) {
	const { reflinked, copied, overlays } = report.copies;
	return (
		<div className="ws-report">
			{report.findings.map(
				({ check, tool, outcome, output, truncated, elapsedMs }) => {
					const Icon =
						outcome === "passed"
							? Passed
							: outcome === "failed"
								? CircleAlert
								: Minus;
					const label =
						outcome === "passed"
							? tr("Pasó")
							: outcome === "failed"
								? tr("Falló")
								: tr("No disponible");
					return (
						<details
							key={check}
							open={outcome === "failed"}
							data-result={outcome}
						>
							<summary>
								<Icon aria-hidden="true" />
								<strong>{checkNames[check]}</strong>
								<small>{tool}</small>
								<span>{label}</span>
								{tool && <small>{elapsedMs} ms</small>}
							</summary>
							<pre>
								{output || tr("La herramienta terminó sin emitir texto.")}
								{truncated && tr("\n… Salida recortada")}
							</pre>
						</details>
					);
				},
			)}
			<small>
				{reflinked} {tr("por clonación de bloques ·")} {copied}{" "}
				{tr("por copia ·")} {overlays} {tr("en memoria")}
			</small>
		</div>
	);
}

/** Never infer an operation from ordinary prose. A code block explicitly
 * tagged covalos contains exactly one v1 object. Rust checks it on click. */
export function parseCommand(text: string): Command | null {
	if (text.length > 2048) return null;
	try {
		const value = JSON.parse(text);
		if (value?.version !== 1 || Object.keys(value).length !== 2) return null;
		const c = value.command;
		const n = Object.keys(c).length;
		if (c.kind === "mode" && n === 2 && (c.mode === "ide" || c.mode === "ade"))
			return value;
		if (
			c.kind === "open" &&
			n === 2 &&
			typeof c.target === "string" &&
			/^[^:\n\r]+:[1-9]\d*$/.test(c.target)
		)
			return value;
		if (
			c.kind === "verify" &&
			n === 2 &&
			typeof c.check === "string" &&
			Object.hasOwn(checkNames, c.check)
		)
			return value;
		if (c.kind === "terminal" && n === 1) return value;
	} catch {
		return null;
	}
	return null;
}

export async function runCommand(
	epoch: number,
	request: Command,
): Promise<Report | undefined> {
	const api = workspace(epoch);
	const action = await api.resolve(request);
	if (!api.current()) return;
	switch (action.kind) {
		case "open":
			await navigate({
				path: action.path,
				line: action.line,
				column: 1,
				length: 0,
			});
			return;
		case "mode":
			setMode(action.mode);
			return;
		case "terminal": {
			const s = get();
			if (s.terminal !== "open" || (s.mode === "ade" && !s.sheet))
				toggleTerminal();
			return;
		}
		case "verify":
			return api.verify(action.check);
	}
}

function describe({ command }: Command) {
	switch (command.kind) {
		case "open":
			return trx`Abrir ${command.target}`;
		case "mode":
			return trx`Cambiar a ${command.mode.toUpperCase()}`;
		case "terminal":
			return tr("Abrir terminal");
		case "verify":
			return trx`Verificar · ${checkNames[command.check]}`;
	}
}

export function CommandButton({ source }: { source: string }) {
	const epoch = useStore((s) => s.view?.epoch);
	const [running, setRunning] = useState(false);
	const [report, show] = useState<Report>();
	const request = parseCommand(source);
	if (epoch === undefined || !request) return <pre>{source}</pre>;
	return (
		<div className="ws-command">
			<button
				type="button"
				className="button"
				disabled={running}
				onClick={async () => {
					setRunning(true);
					show(undefined);
					try {
						show(await runCommand(epoch, request));
					} catch (e) {
						if (get().view?.epoch === epoch) say(e);
					} finally {
						setRunning(false);
					}
				}}
			>
				<ArrowUpRight />
				<span className="clip">
					{running ? tr("En curso…") : describe(request)}
				</span>
			</button>
			{report && <Findings report={report} />}
		</div>
	);
}
