import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { tr } from "./i18n";
import { ipc } from "./ipc";
import { say } from "./store";
import { WorkspaceTools } from "./workspace/WorkspaceTools";

function dragWindow(e: MouseEvent) {
	if (
		e.button !== 0 ||
		!(e.target instanceof Element && e.target.closest("header,.brand")) ||
		(e.target as Element).closest("button,input,fieldset,a,[role=menu]")
	)
		return;
	e.preventDefault();
	void ipc.window(e.detail === 2 ? "toggle" : "drag").catch(say);
}

export function WindowControls() {
	return (
		<>
			<WorkspaceTools />
			<Caption />
		</>
	);
}

function Caption() {
	const [max, setMax] = useState(false);
	useEffect(() => {
		let timer = 0;
		const resize = () => {
			clearTimeout(timer);
			timer = window.setTimeout(
				() => void ipc.window("state").then(setMax).catch(say),
				80,
			);
		};
		resize();
		addEventListener("resize", resize);
		addEventListener("mousedown", dragWindow);
		return () => {
			removeEventListener("resize", resize);
			removeEventListener("mousedown", dragWindow);
			clearTimeout(timer);
		};
	}, []);
	return (
		<div className="caption">
			{(
				[
					["minimize", tr("Minimizar"), Minus],
					[
						"toggle",
						max ? tr("Restaurar ventana") : tr("Maximizar"),
						max ? Copy : Square,
					],
					["close", tr("Cerrar Covalos"), X],
				] as const
			).map(([action, label, Icon]) => (
				<button
					type="button"
					key={action}
					title={label}
					aria-label={label}
					onClick={() => void ipc.window(action).then(setMax).catch(say)}
				>
					<Icon />
				</button>
			))}
		</div>
	);
}
