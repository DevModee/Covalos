// Continuous layout changes. The panels jump to their new place in one step and travel there
// with transform and opacity only, so nothing is created again and the code never stops.
type Spot = { x: number; y: number; w: number; h: number };
const moving = "[data-stage]";
let before = new Map<string, Spot>();
let at = 0;

/** Several figures of Luma can exist, but a single one is on screen. */
function spots() {
	const found = new Map<string, [HTMLElement, Spot]>();
	for (const el of document.querySelectorAll<HTMLElement>(moving)) {
		const r = el.getBoundingClientRect();
		if (r.width && r.height)
			found.set(el.dataset.stage as string, [
				el,
				{ x: r.left, y: r.top, w: r.width, h: r.height },
			]);
	}
	return found;
}
const still = matchMedia("(prefers-reduced-motion: reduce)");

/** Call before changing the layout. Changes in the same step share the first measure. */
export function measure() {
	if (performance.now() - at < 30) return;
	at = performance.now();
	before = new Map([...spots()].map(([k, [, spot]]) => [k, spot]));
}
/** Call once the new layout is in the page. */
export function play() {
	const old = before;
	before = new Map();
	at = 0;
	const { motion } = document.documentElement.dataset;
	if (!old.size || still.matches || motion === "off") return;
	const timing = {
		duration: motion === "quick" ? 170 : 340,
		easing: "cubic-bezier(0.2, 0.8, 0.24, 1)",
	};
	for (const [key, [el, now]] of spots()) {
		const was = old.get(key);
		const luma = key === "luma";
		let from: Keyframe;
		if (!was)
			from = {
				opacity: 0,
				transform: key === "bench" ? "translateX(36px)" : "translateY(14px)",
			};
		else {
			// Luma travels by its centre and changes size. A panel follows its nearest corner.
			const x = luma
				? was.x + was.w / 2 - now.x - now.w / 2
				: key === "chat"
					? was.x + was.w - now.x - now.w
					: was.x - now.x;
			const y = luma
				? was.y + was.h / 2 - now.y - now.h / 2
				: key === "chat"
					? was.y + was.h - now.y - now.h
					: was.y - now.y;
			const resized = Math.abs(was.w - now.w) + Math.abs(was.h - now.h) > 2;
			if (Math.abs(x) + Math.abs(y) < 1 && !(resized && luma)) continue;
			from = {
				transform: `translate(${x}px, ${y}px)${luma ? ` scale(${was.w / now.w})` : ""}`,
				...(key === "chat" && resized && { opacity: 0.35 }),
			};
		}
		el.animate([from, { opacity: 1, transform: "none" }], timing);
	}
}
