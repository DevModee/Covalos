import { CircleArrowUp, X } from "lucide-react";
import { useEffect, useState } from "react";
import { tr, trx } from "../i18n";
import { Brand } from "../Models";
import { say, useStore } from "../store";
import { refs, type Tool, type Update } from "./ipc";
import { dismissed } from "./store";

const names: Record<Tool, string> = {
	"claude-code": "Claude Code",
	codex: "Codex",
	opencode: "OpenCode",
};

// The button moves between the list of tasks and the window: what was found goes with it.
let known: Update[] | null = null;

/** A button of the window when an installed CLI has a newer version. It covers nothing until it is
    opened, and it never updates on its own. */
export function Updates() {
	const enabled = useStore((s) => s.prefs.cliUpdates);
	const hidden = dismissed.use();
	const [found, setFound] = useState<Update[]>(known ?? []);
	const [busy, setBusy] = useState<Tool | null>(null);
	const [done, setDone] = useState("");
	useEffect(() => {
		if (!enabled) {
			setFound([]);
			return;
		}
		if (known) return;
		let alive = true;
		// After the window settles: it starts other programs and asks the network.
		const later = setTimeout(() => {
			refs.updates().then(
				(list) => {
					if (!Array.isArray(list)) return;
					known = list;
					if (alive) setFound(list);
				},
				() => {},
			);
		}, 6000);
		return () => {
			alive = false;
			clearTimeout(later);
		};
	}, [enabled]);
	// The good news leaves by itself.
	useEffect(() => {
		if (!done) return;
		const timer = setTimeout(() => setDone(""), 6000);
		return () => clearTimeout(timer);
	}, [done]);
	const shown = found.filter((u) => hidden[u.tool] !== u.latest);
	if (!shown.length && !done) return null;
	async function update(tool: Tool) {
		setBusy(tool);
		try {
			const now = await refs.update(tool);
			known = (known ?? []).filter((u) => u.tool !== tool);
			setFound(known);
			setDone(trx`${names[tool]} quedó en la versión ${now}`);
		} catch (e) {
			say(e);
		} finally {
			setBusy(null);
		}
	}
	const about =
		done ||
		trx`Actualizar ${shown.length === 1 ? names[shown[0].tool] : `${shown.length} proveedores`}`;
	return (
		<>
			<button
				type="button"
				className="icon updates-button"
				popoverTarget="updates"
				aria-label={about}
				title={about}
			>
				<CircleArrowUp />
			</button>
			<div
				className="updates glass"
				id="updates"
				role="dialog"
				aria-label={tr("Versiones nuevas")}
				popover="auto"
			>
				<div className="updates-title">
					<strong role="status">{done || tr("Versiones nuevas")}</strong>
					<button
						type="button"
						className="icon"
						aria-label={tr("Descartar")}
						title={tr("No avisar de estas versiones")}
						disabled={!!busy}
						onClick={() => {
							setDone("");
							dismissed.set({
								...hidden,
								...Object.fromEntries(shown.map((u) => [u.tool, u.latest])),
							});
						}}
					>
						<X />
					</button>
				</div>
				<ul>
					{shown.map((u) => (
						<li key={u.tool}>
							<Brand provider={u.tool} />
							<span>{names[u.tool]}</span>
							<code>
								{u.current} → {u.latest}
							</code>
							<button
								type="button"
								className="button"
								aria-label={trx`Actualizar ${names[u.tool]}`}
								disabled={!!busy}
								onClick={() => void update(u.tool)}
							>
								{busy === u.tool ? tr("Actualizando…") : tr("Actualizar")}
							</button>
						</li>
					))}
				</ul>
			</div>
		</>
	);
}
