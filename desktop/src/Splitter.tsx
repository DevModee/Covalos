import { useRef } from "react";
import { tr, trx } from "./i18n";
import { limits, type Panel } from "./session";
import { get, setWidths, useStore } from "./store";

const labels = {
	nav: tr("Ancho de tareas"),
	tree: tr("Ancho de archivos"),
	chat: tr("Ancho de conversación"),
};
export function Splitter({ panel }: { panel: Panel }) {
	const width = useStore((s) => s.widths[panel]);
	const [min, max] = limits[panel];
	const drag = useRef({ x: 0, size: 0 });
	function change(n: number | undefined) {
		const widths = { ...get().widths };
		if (n === undefined) delete widths[panel];
		else widths[panel] = Math.max(min, Math.min(max, Math.round(n)));
		setWidths(widths);
	}
	const size = (el: Element) =>
		el.previousElementSibling?.getBoundingClientRect().width ?? min;
	return (
		<hr
			className={`splitter split-${panel}`}
			tabIndex={0}
			aria-orientation="vertical"
			aria-label={labels[panel]}
			aria-valuenow={width ?? { nav: 238, tree: 190, chat: 360 }[panel]}
			aria-valuemin={min}
			aria-valuemax={max}
			title={trx`${labels[panel]} · Doble clic para restablecer`}
			onDoubleClick={() => change(undefined)}
			onPointerDown={(e) => {
				if (e.button !== 0) return;
				e.currentTarget.setPointerCapture(e.pointerId);
				drag.current = { x: e.clientX, size: size(e.currentTarget) };
			}}
			onPointerMove={(e) => {
				if (e.currentTarget.hasPointerCapture(e.pointerId))
					change(drag.current.size + e.clientX - drag.current.x);
			}}
			onKeyDown={(e) => {
				const step = e.shiftKey ? 40 : 10;
				switch (e.key) {
					case "ArrowLeft":
						change(size(e.currentTarget) - step);
						break;
					case "ArrowRight":
						change(size(e.currentTarget) + step);
						break;
					case "Home":
						change(min);
						break;
					case "End":
						change(max);
						break;
					case "Enter":
						change(undefined);
						break;
					default:
						return;
				}
				e.preventDefault();
			}}
		/>
	);
}
