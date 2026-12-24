import {
	ArrowLeft,
	ArrowRight,
	Compass,
	Maximize,
	Minus,
	Plus,
	Search,
	X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
	type Group,
	middle,
	type Node,
	reach,
	type Scene,
	type Stop,
	settle,
	tour,
} from "./cluster";
import { tr, trx } from "./i18n";
import { parts } from "./kinds";
import { ask, navigate, openFile, useStore } from "./store";

const TURN = Math.PI * 2;
/** How much the threads curve. */
const BEND = 0.09;
/** How long a file stays lit after the agent touches it. */
const GLOW = 3200;
const tone = (hue: number | null, light: boolean, alpha = 1) =>
	hue === null
		? `oklch(${light ? 0.55 : 0.72} 0.01 260 / ${alpha})`
		: `oklch(${light ? 0.58 : 0.8} ${light ? 0.15 : 0.13} ${hue} / ${alpha})`;
const themeNow = () => document.documentElement.dataset.theme;
const isLight = () => themeNow() === "light";
const many = (n: number, one: string, more: string) =>
	`${n} ${n === 1 ? one : more}`;

/** Where to look from, so a file and most of those that work with it are in sight. */
function frame(node: Node, el: HTMLCanvasElement | null) {
	const far = [...node.uses, ...node.users]
		.map((n) => [Math.abs(n.x - node.x), Math.abs(n.y - node.y)])
		.sort((a, b) => a[0] + a[1] - b[0] - b[1]);
	// The ones furthest away would make everything else too small.
	const near = far.slice(0, Math.max(3, Math.ceil(far.length * 0.8)));
	const [w, h] = [0, 1].map((i) => Math.max(40, ...near.map((d) => d[i])));
	const { clientWidth = 600, clientHeight = 600 } = el ?? {};
	const k = Math.min(
		(clientWidth / 2 - 46) / w,
		(clientHeight / 2 - 46) / h,
		1.7,
	);
	return { x: node.x, y: node.y, k: Math.max(0.55, k) };
}

/** The web of files: who works with whom, in groups, with what the agent touches lighting up. */
export function GraphView({
	scene,
	touched,
	writing,
}: {
	scene: Scene;
	/** What this task used, and whether it changed it. */
	touched: Map<string, boolean>;
	writing: string | null;
}) {
	const canvas = useRef<HTMLCanvasElement>(null);
	const [over, setOver] = useState<Node | null>(null);
	const [path, setPath] = useState<string | null>(null);
	const [aimed, aim] = useState<Group | null>(null);
	const [hidden, hide] = useState<Set<string>>(new Set());
	const [mine, setMine] = useState(false);
	const [query, setQuery] = useState("");
	const [step, setStep] = useState(-1);
	const messages = useStore((s) => s.messages);
	const changes = useStore((s) => s.changes);
	const active = useStore((s) => s.active);
	const motion = useStore((s) => s.prefs.motion);
	const accent = useStore((s) => s.prefs.accent);
	const [theme, setTheme] = useState(themeNow);
	useEffect(() => {
		// The system can change it too, without going through the settings.
		const watcher = new MutationObserver(() => setTheme(themeNow()));
		watcher.observe(document.documentElement, {
			attributeFilter: ["data-theme"],
		});
		return () => watcher.disconnect();
	}, []);

	const picked = useMemo(
		() => scene.nodes.find((n) => n.path === path) ?? null,
		[scene, path],
	);
	const stops = useMemo(() => tour(scene), [scene]);
	const stop: Stop | undefined = stops[step];
	const reached = useMemo(
		() => (picked ? reach(picked, "users") : new Set<Node>()),
		[picked],
	);
	const camera = useRef({ x: 0, y: 0, k: 1, own: false });
	const goal = useRef<{ x: number; y: number; k: number } | null>(null);
	const wake = useRef(() => {});
	const zoom = useRef((_: number) => {});
	const fit = useRef(() => {});
	/** Selects a file and brings it to the middle. */
	function go(node: Node | null, move = true) {
		setPath(node?.path ?? null);
		setQuery("");
		if (!node) return;
		if (hidden.has(node.group.name))
			hide(new Set([...hidden].filter((h) => h !== node.group.name)));
		if (move) {
			camera.current.own = true;
			goal.current = frame(node, canvas.current);
		}
	}
	function walk(to: number) {
		setStep(to);
		if (stops[to]) go(stops[to].node);
		else {
			setPath(null);
			fit.current();
		}
	}

	const glow = useRef(new Map<string, { at: number; write: boolean }>());
	const seen = useRef(0);
	useEffect(() => {
		// Opening a conversation is not work happening now.
		if (seen.current)
			for (const m of messages ?? [])
				if (m.role === "tool" && m.path && m.seq > seen.current)
					glow.current.set(m.path, {
						at: performance.now(),
						write: !!touched.get(m.path),
					});
		seen.current = messages?.at(-1)?.seq ?? 0;
		wake.current();
	}, [messages, touched]);

	const now = {
		over,
		picked,
		aimed,
		hidden,
		mine,
		touched,
		writing,
		active,
		changes,
		reached,
		step,
	};
	const state = useRef(now);
	state.current = now;
	useEffect(() => wake.current(), Object.values(now));

	const born = useRef(false);
	useEffect(() => {
		const el = canvas.current;
		const pen = el?.getContext("2d");
		if (!el || !pen) return;
		const { nodes, links, groups } = scene;
		const css = getComputedStyle(el);
		const [heading, muted, accent, uses, users, ground] = [
			"--heading",
			"--muted",
			"--accent",
			"--focus",
			"--warning",
			"--surface",
		].map((name) => css.getPropertyValue(name).trim());
		const light = isLight();
		const font = css.fontFamily;
		const calm =
			motion === "off" ||
			matchMedia("(prefers-reduced-motion: reduce)").matches;
		const hubs = [...nodes].sort((a, b) => b.users.length - a.users.length);
		const cam = camera.current;
		// Most of the work is done before the first frame: it opens in shape and only breathes out.
		let heat = born.current ? 0.35 : 1;
		const until = performance.now() + (calm ? 400 : 130);
		while (heat > (calm ? 0.02 : 0.14) && performance.now() < until) {
			settle(scene, heat, el.clientWidth / (el.clientHeight || 1));
			heat *= 0.975;
		}
		if (calm) heat = 0;
		born.current = true;
		let pending = 0;
		let later = 0;
		let fade = 0;
		let last: Node | null = null;
		let held: {
			node: Node | null;
			x: number;
			y: number;
			moved: boolean;
		} | null = null;

		const seenNode = (n: Node) =>
			!state.current.hidden.has(n.group.name) &&
			(!state.current.mine ||
				state.current.touched.has(n.path) ||
				[...n.uses, ...n.users].some((o) => state.current.touched.has(o.path)));
		const whole = () => {
			let [l, t, r, b] = [1e9, 1e9, -1e9, -1e9];
			for (const n of nodes) {
				if (!seenNode(n)) continue;
				l = Math.min(l, n.x - n.r);
				r = Math.max(r, n.x + n.r);
				t = Math.min(t, n.y - n.r);
				b = Math.max(b, n.y + n.r);
			}
			if (l > r) return { x: 0, y: 0, k: 1 };
			const [w, h] = [el.clientWidth, el.clientHeight];
			return {
				x: (l + r) / 2,
				y: (t + b) / 2,
				k: Math.max(
					0.12,
					Math.min(1.7, (w - 70) / (r - l + 1), (h - 74) / (b - t + 1)),
				),
			};
		};
		function draw() {
			pending = 0;
			if (!el || !pen) return;
			const time = performance.now();
			const s = state.current;
			const [w, h] = [el.clientWidth, el.clientHeight];
			if (!w || !h) return;
			const ratio = devicePixelRatio;
			if (el.width !== Math.round(w * ratio)) el.width = Math.round(w * ratio);
			if (el.height !== Math.round(h * ratio))
				el.height = Math.round(h * ratio);
			if (heat > 0.012) {
				settle(scene, heat, el.clientWidth / (el.clientHeight || 1));
				heat *= 0.972;
			} else heat = 0;

			// The camera shows everything until someone moves it.
			const to = goal.current ?? (cam.own ? null : whole());
			let moving = false;
			if (to) {
				const ease = calm || !cam.k ? 1 : goal.current ? 0.17 : 0.3;
				cam.x += (to.x - cam.x) * ease;
				cam.y += (to.y - cam.y) * ease;
				cam.k += (to.k - cam.k) * ease;
				moving =
					Math.hypot(to.x - cam.x, to.y - cam.y) * cam.k > 0.4 ||
					Math.abs(to.k / cam.k - 1) > 0.003;
				if (!moving) goal.current = null;
			}
			const k = cam.k;
			const sx = (x: number) => (x - cam.x) * k + w / 2;
			const sy = (y: number) => (y - cam.y) * k + h / 2;
			const size = (n: Node) => n.r * Math.max(0.62, Math.min(1.7, k ** 0.6));

			const focus = s.over ?? s.picked;
			if (focus) last = focus;
			const want = focus || s.aimed ? 1 : 0;
			fade += (want - fade) * (calm ? 1 : 0.24);
			if (Math.abs(want - fade) < 0.01) fade = want;
			const main = focus ?? (s.aimed ? null : last);
			const close = new Set(main ? [main, ...main.uses, ...main.users] : []);
			// What a change would reach, once a file is chosen.
			const wave = s.picked && !s.over ? s.reached : null;
			const lit = (n: Node) =>
				s.aimed ? n.group === s.aimed : close.has(n) || !!wave?.has(n);
			const level = (n: Node) =>
				lit(n)
					? close.has(n) || s.aimed
						? 1
						: 1 - 0.35 * fade
					: 1 - 0.86 * fade;
			const flame = (n: Node) => {
				if (n.path === s.writing) return 1;
				const mark = glow.current.get(n.path);
				return mark ? Math.max(0, 1 - (time - mark.at) / GLOW) : 0;
			};
			const fire = (n: Node) =>
				n.path === s.writing || glow.current.get(n.path)?.write ? accent : uses;
			const shown = nodes.filter(seenNode);
			const on = new Set(shown);

			pen.setTransform(ratio, 0, 0, ratio, 0, 0);
			pen.clearRect(0, 0, w, h);
			pen.lineCap = "round";

			// Each group stands on its own light.
			const places = groups.flatMap((g) => {
				const own = g.nodes.filter((n) => on.has(n));
				return g.hue === null || own.length < 3
					? []
					: [
							{
								g,
								top: Math.min(...own.map((n) => n.y - n.r)),
								...middle(own),
							},
						];
			});
			for (const { g, x, y, r } of places) {
				const far = (r * 1.75 + 26) * k;
				const dim = s.aimed && s.aimed !== g ? 1 - 0.8 * fade : 1;
				const cloud = pen.createRadialGradient(
					sx(x),
					sy(y),
					0,
					sx(x),
					sy(y),
					far,
				);
				const top = (light ? 0.13 : 0.12) * dim * (main ? 1 - 0.5 * fade : 1);
				cloud.addColorStop(0, tone(g.hue, light, top));
				cloud.addColorStop(0.6, tone(g.hue, light, top * 0.45));
				cloud.addColorStop(1, tone(g.hue, light, 0));
				pen.fillStyle = cloud;
				pen.beginPath();
				pen.arc(sx(x), sy(y), far, 0, TURN);
				pen.fill();
			}

			// The threads. Those of one group go in one stroke, so hundreds cost the same as a few.
			const thread = (a: Node, b: Node) => {
				const [ax, ay, bx, by] = [sx(a.x), sy(a.y), sx(b.x), sy(b.y)];
				pen.moveTo(ax, ay);
				pen.quadraticCurveTo(
					(ax + bx) / 2 + (by - ay) * BEND,
					(ay + by) / 2 - (bx - ax) * BEND,
					bx,
					by,
				);
			};
			const strong: [Node, Node][] = [];
			const plain = new Map<Group | null, [Node, Node][]>();
			for (const link of links) {
				const [a, b] = link;
				if (!on.has(a) || !on.has(b)) continue;
				if (
					(main && fade > 0 && (a === main || b === main)) ||
					flame(a) > 0 ||
					flame(b) > 0
				) {
					strong.push(link);
					continue;
				}
				const key = a.group === b.group ? a.group : null;
				const list = plain.get(key);
				if (list) list.push(link);
				else plain.set(key, [link]);
			}
			const thin = Math.max(
				0.35,
				Math.min(1, 19 / Math.sqrt(links.length + 1)),
			);
			for (const [g, list] of plain) {
				const base = (g ? (light ? 0.62 : 0.6) : light ? 0.4 : 0.34) * thin;
				const dim =
					s.aimed && g === s.aimed ? 1.5 : 1 - (main ? 0.84 : 0.88) * fade;
				pen.strokeStyle = tone(g?.hue ?? null, light, base * dim);
				pen.lineWidth = Math.max(0.7, Math.min(1.5, k));
				pen.beginPath();
				for (const [a, b] of list) thread(a, b);
				pen.stroke();
			}
			let burning = false;
			for (const [a, b] of strong) {
				const hot = Math.max(flame(a), flame(b));
				const own = main && (a === main || b === main);
				const ink = own
					? a === main
						? uses
						: users
					: fire(flame(a) >= flame(b) ? a : b);
				pen.strokeStyle = ink;
				pen.globalAlpha = own ? Math.max(0.2, 0.85 * fade) : 0.18 + hot * 0.5;
				pen.lineWidth = own ? 1.7 : 1.1 + hot * 0.5;
				pen.beginPath();
				thread(a, b);
				pen.stroke();
				if (hot > 0 && !calm) {
					// Light leaves what is written and reaches what is read.
					const from = flame(a) >= flame(b) ? a : b;
					const p = (time / 1300 + a.r) % 1;
					const out = fire(from) === accent ? p : 1 - p;
					// Along the same curve as the thread, that always goes from `a` to `b`.
					const t = from === a ? out : 1 - out;
					const u = 1 - t;
					const [dx, dy] = [b.x - a.x, b.y - a.y];
					const cx = (a.x + b.x) / 2 + dy * BEND;
					const cy = (a.y + b.y) / 2 - dx * BEND;
					pen.globalAlpha = hot * Math.sin(p * Math.PI);
					pen.fillStyle = fire(from);
					pen.beginPath();
					pen.arc(
						sx(u * u * a.x + 2 * u * t * cx + t * t * b.x),
						sy(u * u * a.y + 2 * u * t * cy + t * t * b.y),
						2.2,
						0,
						TURN,
					);
					pen.fill();
				}
				pen.globalAlpha = 1;
			}

			// The files. The more it is used, the bigger it is.
			const edited = new Set(s.changes?.items.map((c) => c.path));
			for (const n of shown) {
				const [x, y] = [sx(n.x), sy(n.y)];
				if (x < -60 || y < -60 || x > w + 60 || y > h + 60) continue;
				const hot = flame(n);
				if (hot > 0) burning = true;
				const beat =
					n.path === s.writing && !calm
						? 0.75 + Math.sin(time / 240) * 0.25
						: hot;
				const alpha = Math.max(level(n), hot);
				const r = size(n) * (n === focus ? 1.18 : 1);
				if (hot > 0 || n === focus || n.users.length > 7) {
					const wide = r * (hot > 0 ? 3 + beat : 2.5);
					const halo = pen.createRadialGradient(x, y, r * 0.5, x, y, wide);
					const ink = hot > 0 ? fire(n) : tone(n.group.hue, light);
					halo.addColorStop(
						0,
						`color-mix(in srgb, ${ink} ${hot > 0 ? 60 * beat : 34}%, transparent)`,
					);
					halo.addColorStop(1, `color-mix(in srgb, ${ink} 0%, transparent)`);
					pen.globalAlpha = alpha;
					pen.fillStyle = halo;
					pen.beginPath();
					pen.arc(x, y, wide, 0, TURN);
					pen.fill();
				}
				pen.globalAlpha = 1;
				pen.fillStyle = ground;
				pen.beginPath();
				pen.arc(x, y, r + 1.4, 0, TURN);
				pen.fill();
				pen.globalAlpha = alpha;
				pen.fillStyle = hot > 0 ? fire(n) : tone(n.group.hue, light);
				pen.beginPath();
				pen.arc(x, y, r, 0, TURN);
				pen.fill();
				const ring = s.touched.has(n.path)
					? s.touched.get(n.path)
						? accent
						: uses
					: wave?.has(n) || (wave && n === s.picked)
						? users
						: edited.has(n.path)
							? users
							: n.path === s.active
								? heading
								: "";
				if (ring) {
					pen.strokeStyle = ring;
					pen.lineWidth = 1.6;
					pen.beginPath();
					pen.arc(x, y, r + 3.6, 0, TURN);
					pen.stroke();
				}
				// From close, what each file has inside turns around it.
				if (k > 1.45 && n.names.length && alpha > 0.5) {
					const few = n.names.slice(0, 12);
					pen.globalAlpha = Math.min(1, (k - 1.45) * 2.2) * 0.8 * alpha;
					few.forEach((_, i) => {
						const turn = (i / few.length) * TURN - Math.PI / 2;
						pen.beginPath();
						pen.arc(
							x + Math.cos(turn) * (r + 9),
							y + Math.sin(turn) * (r + 9),
							1.7,
							0,
							TURN,
						);
						pen.fill();
					});
				}
				pen.globalAlpha = 1;
			}

			// Names: first what matters now, and none on top of another.
			const boxes: [number, number, number, number][] = [];
			const free = (l: number, t: number, r: number, b: number) => {
				if (l < 4 || r > w - 4 || t < 2 || b > h - 2) return false;
				if (boxes.some((o) => l < o[2] && r > o[0] && t < o[3] && b > o[1]))
					return false;
				boxes.push([l, t, r, b]);
				return true;
			};
			pen.lineJoin = "round";
			pen.textBaseline = "middle";
			pen.textAlign = "center";
			const write = (text: string, x: number, y: number, ink: string) => {
				pen.strokeStyle = ground;
				pen.lineWidth = 3.5;
				pen.strokeText(text, x, y);
				pen.fillStyle = ink;
				pen.fillText(text, x, y);
			};
			const label = (n: Node, strongly: boolean, must = false) => {
				const [x, y] = [sx(n.x), sy(n.y) + size(n) + 11];
				pen.font = `${strongly ? 620 : 500} ${strongly ? 12.5 : 11.5}px ${font}`;
				const text = n.name.length > 26 ? `${n.name.slice(0, 25)}…` : n.name;
				const half = pen.measureText(text).width / 2 + 3;
				if (!free(x - half, y - 8, x + half, y + 8) && !must) return;
				pen.globalAlpha = Math.max(level(n), flame(n));
				write(text, x, y, strongly ? heading : muted);
				pen.globalAlpha = 1;
			};
			if (focus && on.has(focus)) label(focus, true, true);
			for (const n of shown) if (flame(n) > 0 && n !== focus) label(n, true);
			// The names of the groups are read from far, those of the files from near.
			const big =
				Math.max(0, Math.min(1, (1.9 - k) * 1.6)) * (main ? 1 - fade : 1);
			if (big > 0.02)
				for (const { g, x, y, top: edge } of places) {
					pen.font = `640 14.5px ${font}`;
					const half = pen.measureText(g.name).width / 2 + 8;
					const px = Math.max(half, Math.min(w - half, sx(x)));
					const top = Math.max(14, sy(edge) - 13);
					const at = [top, top - 20, top + 20, sy(y)].find((v) =>
						free(px - half, v - 11, px + half, v + 11),
					);
					if (at === undefined) continue;
					pen.globalAlpha =
						big * (s.aimed && s.aimed !== g ? 1 - 0.75 * fade : 1);
					write(g.name, px, at, tone(g.hue, light));
					pen.globalAlpha = 1;
				}
			if (focus)
				for (const n of [...focus.uses, ...focus.users])
					if (on.has(n)) label(n, false);
			const room = Math.round(10 + k * k * 26);
			if (!focus)
				for (const n of hubs
					.filter((n) => on.has(n) && (!s.aimed || n.group === s.aimed))
					.slice(0, s.aimed ? 40 : room))
					label(n, false);

			const busy = heat > 0 || moving || fade !== want || (burning && !calm);
			if (busy) again();
			else if (burning) {
				clearTimeout(later);
				later = window.setTimeout(again, GLOW);
			}
		}
		const again = () => {
			if (!pending) pending = requestAnimationFrame(draw);
		};
		wake.current = again;
		fit.current = () => {
			cam.own = false;
			goal.current = whole();
			again();
		};
		const scale = (
			by: number,
			px = el.clientWidth / 2,
			py = el.clientHeight / 2,
		) => {
			const k = Math.max(0.12, Math.min(5, cam.k * by));
			// What is under the pointer stays under it.
			const [dx, dy] = [px - el.clientWidth / 2, py - el.clientHeight / 2];
			cam.x += dx / cam.k - dx / k;
			cam.y += dy / cam.k - dy / k;
			cam.k = k;
			cam.own = true;
			goal.current = null;
			again();
		};
		zoom.current = (by) => scale(by);
		const spot = (e: MouseEvent) => {
			const box = el.getBoundingClientRect();
			return { x: e.clientX - box.left, y: e.clientY - box.top };
		};
		const find = (e: MouseEvent) => {
			const { x, y } = spot(e);
			let best: Node | null = null;
			let least = 13;
			for (const n of nodes) {
				if (!seenNode(n)) continue;
				const d =
					Math.hypot(
						(n.x - cam.x) * cam.k + el.clientWidth / 2 - x,
						(n.y - cam.y) * cam.k + el.clientHeight / 2 - y,
					) -
					n.r * Math.min(1.7, Math.max(0.62, cam.k ** 0.6));
				if (d < least) [best, least] = [n, d];
			}
			return best;
		};
		const down = (e: PointerEvent) => {
			if (e.button) return;
			el.setPointerCapture(e.pointerId);
			held = { node: find(e), x: e.clientX, y: e.clientY, moved: false };
		};
		const move = (e: PointerEvent) => {
			if (!held) {
				const node = find(e);
				el.style.cursor = node ? "pointer" : "grab";
				if (node !== state.current.over) setOver(node);
				return;
			}
			const [dx, dy] = [e.clientX - held.x, e.clientY - held.y];
			if (!held.moved && Math.hypot(dx, dy) < 4) return;
			held.moved = true;
			el.style.cursor = "grabbing";
			[held.x, held.y] = [e.clientX, e.clientY];
			cam.own = true;
			goal.current = null;
			if (held.node) {
				// The rest gives way while one is moved.
				held.node.held = true;
				held.node.x += dx / cam.k;
				held.node.y += dy / cam.k;
				if (!calm) heat = Math.max(heat, 0.16);
			} else {
				cam.x -= dx / cam.k;
				cam.y -= dy / cam.k;
			}
			again();
		};
		const up = () => {
			if (!held) return;
			const { node, moved } = held;
			if (node) node.held = false;
			held = null;
			if (moved) return;
			setStep(-1);
			setPath(node?.path ?? null);
		};
		const out = () => {
			if (!held) setOver(null);
		};
		const twice = (e: MouseEvent) => {
			const node = find(e);
			if (node) void openFile(node.path);
		};
		const wheel = (e: WheelEvent) => {
			e.preventDefault();
			const { x, y } = spot(e);
			scale(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0016)), x, y);
		};
		// With the keyboard, the arrows go to the nearest file on that side.
		const key = (e: KeyboardEvent) => {
			const { picked } = state.current;
			const side = {
				ArrowRight: [1, 0],
				ArrowLeft: [-1, 0],
				ArrowDown: [0, 1],
				ArrowUp: [0, -1],
			}[e.key];
			if (side) {
				const from = picked ?? hubs[0];
				let best = from;
				let least = Infinity;
				if (picked)
					for (const n of nodes) {
						const [dx, dy] = [n.x - from.x, n.y - from.y];
						const ahead = dx * side[0] + dy * side[1];
						const aside = Math.abs(dx * side[1]) + Math.abs(dy * side[0]);
						if (n === from || ahead <= 0 || aside > ahead * 1.2 || !seenNode(n))
							continue;
						if (ahead + aside < least) [best, least] = [n, ahead + aside];
					}
				setStep(-1);
				setPath(best.path);
				cam.own = true;
				goal.current = frame(best, el);
			} else if (e.key === "Enter" && picked) void openFile(picked.path);
			else if (e.key === "Escape" && picked) setPath(null);
			else if (e.key === "+" || e.key === "-")
				scale(e.key === "+" ? 1.25 : 0.8);
			else if (e.key === "0") fit.current();
			else return;
			e.preventDefault();
			e.stopPropagation();
		};
		if (!cam.own) Object.assign(cam, whole());
		again();
		const watcher = new ResizeObserver(again);
		watcher.observe(el);
		const on = {
			pointerdown: down,
			pointermove: move,
			pointerup: up,
			pointercancel: up,
			pointerleave: out,
			dblclick: twice,
			keydown: key,
		};
		for (const [name, f] of Object.entries(on))
			el.addEventListener(name, f as EventListener);
		el.addEventListener("wheel", wheel, { passive: false });
		return () => {
			cancelAnimationFrame(pending);
			clearTimeout(later);
			wake.current = () => {};
			watcher.disconnect();
			for (const [name, f] of Object.entries(on))
				el.removeEventListener(name, f as EventListener);
			el.removeEventListener("wheel", wheel);
		};
	}, [scene, motion, theme, accent]);

	const found = useMemo(() => {
		const q = query.trim().toLowerCase();
		if (!q) return [];
		return scene.nodes
			.flatMap((node) => {
				const name = node.name.toLowerCase();
				const inner = node.names.find(([n]) => n.toLowerCase().includes(q));
				const score = name.startsWith(q)
					? 4
					: name.includes(q)
						? 3
						: inner
							? 2
							: `${node.path} ${node.about}`.toLowerCase().includes(q)
								? 1
								: 0;
				return score
					? [{ node, score, inner: score === 2 ? inner?.[0] : "" }]
					: [];
			})
			.sort(
				(a, b) =>
					b.score - a.score || b.node.users.length - a.node.users.length,
			)
			.slice(0, 30);
	}, [query, scene]);
	const light = isLight();
	const dot = (g: Group) => <i style={{ background: tone(g.hue, light) }} />;
	const item = (node: Node, note?: string) => (
		<li key={node.path}>
			<button
				type="button"
				title={node.about ? `${node.path}\n${node.about}` : node.path}
				onClick={() => {
					setStep(-1);
					go(node);
				}}
				onPointerEnter={() => setOver(node)}
				onPointerLeave={() => setOver(null)}
			>
				{dot(node.group)}
				<span className="clip">{node.name}</span>
				{note && <small>{note}</small>}
			</button>
		</li>
	);
	const top = useMemo(
		() =>
			[...scene.nodes]
				.sort((a, b) => b.users.length - a.users.length)
				.slice(0, 6),
		[scene],
	);
	return (
		<div className="net">
			<div className="net-field">
				<canvas
					ref={canvas}
					role="img"
					tabIndex={0}
					aria-label={trx`${scene.nodes.length} archivos y ${scene.links.length} conexiones en ${scene.groups.length} grupos. Los más usados: ${top.map((n) => n.path).join(", ")}`}
				/>
				<div className="net-tools">
					<button
						type="button"
						className="icon"
						aria-label={tr("Acercar")}
						title={tr("Acercar (+)")}
						onClick={() => zoom.current(1.35)}
					>
						<Plus />
					</button>
					<button
						type="button"
						className="icon"
						aria-label={tr("Alejar")}
						title={tr("Alejar (−)")}
						onClick={() => zoom.current(1 / 1.35)}
					>
						<Minus />
					</button>
					<button
						type="button"
						className="icon"
						aria-label={tr("Ver todo el grafo")}
						title={tr("Ver todo (0)")}
						onClick={() => fit.current()}
					>
						<Maximize />
					</button>
				</div>
				{touched.size > 0 && (
					<button
						type="button"
						className="net-mine"
						aria-pressed={mine}
						onClick={() => {
							setMine(!mine);
							requestAnimationFrame(() => fit.current());
						}}
					>
						{tr("Solo esta tarea")}
					</button>
				)}
			</div>
			<section className="net-side" aria-label={tr("Detalle del grafo")}>
				<label className="net-search">
					<Search aria-hidden="true" />
					<input
						value={query}
						aria-label={tr("Buscar en el grafo")}
						placeholder={tr("Buscar archivo o función")}
						onChange={(e) => setQuery(e.target.value)}
						onKeyDown={(e) => {
							if (e.key === "Enter" && found[0]) {
								setStep(-1);
								go(found[0].node);
							} else if (e.key === "Escape" && query) setQuery("");
							else return;
							e.preventDefault();
							e.stopPropagation();
						}}
					/>
				</label>
				<div className="net-scroll">
					{query.trim() ? (
						found.length ? (
							<ul>{found.map((f) => item(f.node, f.inner))}</ul>
						) : (
							<p>{tr("Nada con ese nombre.")}</p>
						)
					) : (
						<>
							{stop && (
								<div className="net-tour" aria-live="polite">
									<small>
										{tr("Paso")} {step + 1} {tr("de")} {stops.length}
									</small>
									<p>{stop.text}</p>
									<div>
										<button
											type="button"
											className="icon"
											aria-label={tr("Paso anterior")}
											disabled={!step}
											onClick={() => walk(step - 1)}
										>
											<ArrowLeft />
										</button>
										<button
											type="button"
											className="button primary"
											onClick={() =>
												walk(step + 1 < stops.length ? step + 1 : -1)
											}
										>
											{step + 1 < stops.length
												? tr("Siguiente")
												: tr("Terminar")}
											{step + 1 < stops.length && <ArrowRight />}
										</button>
									</div>
								</div>
							)}
							{picked ? (
								<Detail
									node={picked}
									reached={reached.size}
									item={item}
									onClose={() => {
										setStep(-1);
										setPath(null);
									}}
								/>
							) : (
								<>
									{stops.length > 0 && (
										<button
											type="button"
											className="net-start"
											onClick={() => walk(0)}
										>
											<Compass aria-hidden="true" />
											<span>
												<strong>{tr("Recorrido")}</strong>
												<small>
													{tr("El proyecto en")} {stops.length} {tr("pasos")}
												</small>
											</span>
											<ArrowRight aria-hidden="true" />
										</button>
									)}
									<h4>{tr("Grupos")}</h4>
									<ul className="net-groups">
										{scene.groups.map((g) => (
											<li key={g.name}>
												<button
													type="button"
													aria-pressed={!hidden.has(g.name)}
													title={
														hidden.has(g.name)
															? trx`Mostrar ${g.name}`
															: trx`Ocultar ${g.name}`
													}
													onClick={() => {
														const next = new Set(hidden);
														if (!next.delete(g.name)) next.add(g.name);
														hide(next);
													}}
													onPointerEnter={() => aim(g)}
													onPointerLeave={() => aim(null)}
												>
													{dot(g)}
													<span className="clip">{g.name}</span>
													<small>{g.nodes.length}</small>
												</button>
											</li>
										))}
									</ul>
									<h4>{tr("Lo más usado")}</h4>
									<ul>{top.map((n) => item(n, String(n.users.length)))}</ul>
									{scene.alone > 0 && (
										<p>
											{many(
												scene.alone,
												tr("archivo suelto no aparece."),
												tr("archivos sueltos no aparecen."),
											)}
										</p>
									)}
								</>
							)}
						</>
					)}
				</div>
			</section>
		</div>
	);
}

const FEW = 8;
/** What a file is for, what it uses and what breaks if it changes. */
function Detail({
	node,
	reached,
	item,
	onClose,
}: {
	node: Node;
	reached: number;
	item: (node: Node) => React.ReactNode;
	onClose: () => void;
}) {
	const [all, setAll] = useState("");
	const [name, about] = parts[node.part];
	const list = (title: string, nodes: Node[], kind: "uses" | "users") =>
		nodes.length > 0 && (
			<>
				<h4 data-kind={kind}>
					{title}
					<small>{nodes.length}</small>
				</h4>
				<ul>
					{(all === node.path + kind ? nodes : nodes.slice(0, FEW)).map((n) =>
						item(n),
					)}
					{nodes.length > FEW && all !== node.path + kind && (
						<li>
							<button type="button" onClick={() => setAll(node.path + kind)}>
								<small>
									{tr("Ver")} {nodes.length - FEW} {tr("más")}
								</small>
							</button>
						</li>
					)}
				</ul>
			</>
		);
	const names = (nodes: Node[]) =>
		nodes
			.slice(0, 12)
			.map((n) => n.path)
			.join(", ") || "ninguno";
	return (
		<div className="net-node">
			<header>
				<div>
					<strong className="clip" title={node.path}>
						{node.name}
					</strong>
					<small className="clip">
						{name} · {node.group.name}
					</small>
				</div>
				<button
					type="button"
					className="icon"
					aria-label={tr("Quitar la selección")}
					onClick={onClose}
				>
					<X />
				</button>
			</header>
			<p>{node.about || `${about}.`}</p>
			<div className="net-actions">
				<button
					type="button"
					className="button"
					onClick={() => void openFile(node.path)}
				>
					{tr("Abrir")}
				</button>
				<button
					type="button"
					className="button"
					onClick={() =>
						ask({
							label: node.name,
							lang: "",
							text: trx`Archivo: ${node.path}\nUsa: ${names(node.uses)}\nLo usan: ${names(node.users)}`,
							hint: tr(
								"Explicame para qué sirve este archivo y qué puedo cambiar sin romper nada.",
							),
						})
					}
				>
					{tr("Preguntar")}
				</button>
			</div>
			<p className="net-reach" data-none={!reached}>
				{reached
					? trx`Si lo cambiás, puede afectar a ${many(reached, tr("archivo"), tr("archivos"))}.`
					: tr("Ningún otro archivo depende de este.")}
			</p>
			{list(tr("Lo usan"), node.users, "users")}
			{list(tr("Usa"), node.uses, "uses")}
			{node.names.length > 0 && (
				<>
					<h4>{tr("Tiene adentro")}</h4>
					<div className="net-names">
						{node.names.map(([n, line]) => (
							<button
								type="button"
								key={n}
								title={trx`Línea ${line}`}
								onClick={() =>
									void navigate({ path: node.path, line, column: 1, length: 0 })
								}
							>
								<span className="clip">{n}</span>
							</button>
						))}
					</div>
				</>
			)}
		</div>
	);
}
