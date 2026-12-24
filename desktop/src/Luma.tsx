import { type CSSProperties, memo, useEffect, useId, useRef } from "react";
import { tr } from "./i18n";

import { current } from "./prefs";

export type Mood =
	"idle" | "thinking" | "working" | "waiting" | "done" | "offline";

const labels: Record<Mood, string> = {
	idle: tr("Luma está lista"),
	thinking: tr("Luma está pensando"),
	working: tr("Luma está trabajando"),
	waiting: tr("Luma necesita tu atención"),
	done: tr("Luma terminó"),
	offline: tr("Luma no tiene un proveedor conectado"),
};
// Same cubic outline as the mobile app, cropped to its 5:4 box.
export const BODY =
	"M100 22C149 22 172 37 172 80C172 123 149 138 100 138C51 138 28 123 28 80C28 37 51 22 100 22Z";

/** `watch` makes the eyes follow the pointer. `down` keeps them on the text being typed. */
export const Luma = memo(function Luma({
	mood,
	size,
	watch = false,
	down = false,
	aim = null,
}: {
	mood: Mood;
	size: number;
	watch?: boolean;
	down?: boolean;
	/** Something on screen she looks at instead of the pointer. */
	aim?: string | null;
}) {
	const id = useId().replace(/\W/g, "");
	const ref = useRef<HTMLSpanElement>(null);
	useEffect(() => {
		const el = ref.current;
		if (!el || !watch || down) return;
		let frame = 0;
		const turn = (to: { x: number; y: number }) => {
			const r = el.getBoundingClientRect();
			const x = to.x - r.left - r.width / 2;
			const y = to.y - r.top - r.height / 2;
			const reach = Math.max(180, Math.hypot(x, y));
			el.style.setProperty("--look-x", ((x / reach) * 11).toFixed(1));
			el.style.setProperty("--look-y", ((y / reach) * 9).toFixed(1));
		};
		const target = aim ? document.querySelector(aim) : null;
		if (target && current().gaze) {
			const r = target.getBoundingClientRect();
			turn({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
		}
		const move = (e: PointerEvent) => {
			if (target?.isConnected) return;
			if (!current().gaze) {
				el.style.removeProperty("--look-x");
				el.style.removeProperty("--look-y");
				return;
			}
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(() => turn({ x: e.clientX, y: e.clientY }));
		};
		addEventListener("pointermove", move, { passive: true });
		return () => {
			cancelAnimationFrame(frame);
			removeEventListener("pointermove", move);
			el.style.removeProperty("--look-x");
			el.style.removeProperty("--look-y");
		};
	}, [watch, down, aim]);
	const eye = (
		<span className="luma-eye">
			<i />
			<svg viewBox="0 0 20 14" aria-hidden="true">
				<path
					d="M3 11Q10 0 17 11"
					fill="none"
					stroke="#101116"
					strokeWidth="4.4"
					strokeLinecap="round"
				/>
			</svg>
		</span>
	);
	return (
		<span
			ref={ref}
			className="luma"
			role="img"
			aria-label={labels[mood]}
			data-mood={mood}
			style={
				{
					"--size": `${size}px`,
					"--u": size / 200,
					...(down && { "--look-x": 0, "--look-y": 9 }),
				} as CSSProperties
			}
		>
			<span className="luma-shadow" />
			<span className="luma-float">
				<span className="luma-sway">
					<span className="luma-body">
						<svg viewBox="22 16 156 125" aria-hidden="true">
							<defs>
								<linearGradient id={`b${id}`} x1=".12" y1="0" x2=".74" y2="1">
									<stop offset="0" stopColor="#fff" />
									<stop offset=".55" stopColor="#f5f5f9" />
									<stop offset="1" stopColor="#d3d4e3" />
								</linearGradient>
								<radialGradient id={`h${id}`} cx=".33" cy=".17" r=".42">
									<stop offset="0" stopColor="#fff" />
									<stop offset="1" stopColor="#fff" stopOpacity="0" />
								</radialGradient>
							</defs>
							<path d={BODY} fill={`url(#b${id})`} />
							<path className="luma-edge" d={BODY} fill={`url(#h${id})`} />
						</svg>
						<span className="luma-gaze">
							<span className="luma-look">
								<span className="luma-face">
									{eye}
									{eye}
								</span>
							</span>
						</span>
					</span>
				</span>
			</span>
		</span>
	);
});
