import { tr, trx } from "./i18n";
// The files of a project as a web: who works with whom, which groups they form and where each one
// stands. All of it is worked out here, from what the files import.
import type { Graph } from "./ipc";
import { type PartKey, partOf } from "./kinds";

/** More than this can not be read, and it would not move smoothly either. */
const MOST = 800;
const GROUPS = 11;
/** Far apart from one to the next, so two groups side by side never look the same. */
const HUES = [128, 236, 38, 306, 178, 84, 272, 8, 206, 152, 336];

export type Node = {
	path: string;
	name: string;
	part: PartKey;
	group: Group;
	about: string;
	names: [string, number][];
	uses: Node[];
	users: Node[];
	r: number;
	x: number;
	y: number;
	vx: number;
	vy: number;
	/** Held by the pointer. */
	held: boolean;
};
export type Group = { name: string; hue: number | null; nodes: Node[] };
export type Scene = {
	nodes: Node[];
	links: [Node, Node][];
	groups: Group[];
	/** Files that nothing uses and that use nothing. */
	alone: number;
	/** Connected, but beyond what is drawn. */
	left: number;
};
const base = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const folder = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);

/** Louvain: each file joins the neighbours it works with the most, and then the groups do the same. */
function communities(size: number, links: [number, number, number][]) {
	let member = Array.from({ length: size }, (_, i) => i);
	let edges = links;
	let count = size;
	for (let level = 0; level < 6; level++) {
		const near = Array.from({ length: count }, () => new Map<number, number>());
		const degree = new Array<number>(count).fill(0);
		let total = 0;
		for (const [a, b, w] of edges) {
			degree[a] += w;
			degree[b] += w;
			total += w;
			if (a === b) continue;
			near[a].set(b, (near[a].get(b) ?? 0) + w);
			near[b].set(a, (near[b].get(a) ?? 0) + w);
		}
		if (!total) break;
		const label = Array.from({ length: count }, (_, i) => i);
		const weight = [...degree];
		let moved = false;
		for (let pass = 0, any = true; any && pass < 12; pass++) {
			any = false;
			for (let i = 0; i < count; i++) {
				const own = label[i];
				const to = new Map<number, number>([[own, 0]]);
				for (const [j, w] of near[i])
					to.set(label[j], (to.get(label[j]) ?? 0) + w);
				weight[own] -= degree[i];
				let best = own;
				let most = -Infinity;
				for (const [l, w] of to) {
					const gain = w - (weight[l] * degree[i]) / (2 * total);
					if (gain > most + 1e-9 || (l === own && gain > most - 1e-9))
						[best, most] = [l, gain];
				}
				weight[best] += degree[i];
				if (best !== own) {
					label[i] = best;
					any = true;
					moved = true;
				}
			}
		}
		if (!moved) break;
		const order = new Map([...new Set(label)].map((l, i) => [l, i]));
		const to = label.map((l) => order.get(l) as number);
		member = member.map((m) => to[m]);
		edges = edges.map(([a, b, w]) => [to[a], to[b], w]);
		count = order.size;
	}
	return member;
}
/** The folder most of them share, when it says something; the file they turn around if not. */
function call(nodes: Node[], taken: Set<string>) {
	const count = new Map<string, number>();
	for (const n of nodes) {
		const f = base(folder(n.path).slice(0, -1));
		if (f && f !== "src") count.set(f, (count.get(f) ?? 0) + 1);
	}
	const [shared, times] = [...count].sort((a, b) => b[1] - a[1])[0] ?? ["", 0];
	const hub = nodes.reduce((a, b) => (b.users.length > a.users.length ? b : a));
	const plain = (hub.name.split(".")[0] || hub.name).replace(/[-_]+/g, " ");
	const upper = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
	for (const name of [
		times >= nodes.length * 0.55 ? upper(shared.replace(/[-_]+/g, " ")) : "",
		upper(plain),
		hub.name,
	])
		if (name && !taken.has(name)) return name;
	return hub.path;
}

export function weave(
	graph: Graph,
	touched: Set<string>,
	/** Where the files were, so reading the project again does not shuffle them. */
	before: Map<string, { x: number; y: number }>,
): Scene {
	const degree = new Array<number>(graph.files.length).fill(0);
	const users = new Array<number>(graph.files.length).fill(0);
	for (const [a, b] of graph.links) {
		degree[a]++;
		degree[b]++;
		users[b]++;
	}
	const joined = graph.files.flatMap((_, i) => (degree[i] ? [i] : []));
	const rank = (i: number) =>
		degree[i] + users[i] + (touched.has(graph.files[i]) ? 1e6 : 0);
	const chosen = [...joined]
		.sort((a, b) => rank(b) - rank(a))
		.slice(0, MOST)
		// Always in the same order, so each group keeps its color.
		.sort((a, b) => a - b);
	const at = new Map(chosen.map((i, n) => [i, n]));
	const rest: Group = { name: tr("Otros"), hue: null, nodes: [] };
	const nodes = chosen.map((i): Node => {
		const path = graph.files[i];
		return {
			path,
			name: base(path),
			part: partOf(path),
			group: rest,
			about: graph.about?.[i] ?? "",
			names: graph.names?.[i] ?? [],
			uses: [],
			users: [],
			r: 3.4 + Math.min(13, Math.sqrt(users[i] + degree[i] * 0.25) * 2),
			x: 0,
			y: 0,
			vx: 0,
			vy: 0,
			held: false,
		};
	});
	const pairs: [number, number, number][] = [];
	const links: [Node, Node][] = [];
	for (const [a, b] of graph.links) {
		const [i, j] = [at.get(a), at.get(b)];
		if (i === undefined || j === undefined) continue;
		const [from, to] = [nodes[i], nodes[j]];
		from.uses.push(to);
		to.users.push(from);
		links.push([from, to]);
		// Living in the same folder also says that they go together.
		pairs.push([i, j, folder(from.path) === folder(to.path) ? 1.6 : 1]);
	}
	const member = communities(nodes.length, pairs);
	const sets = new Map<number, Node[]>();
	nodes.forEach((n, i) => {
		sets.set(member[i], [...(sets.get(member[i]) ?? []), n]);
	});
	const groups: Group[] = [];
	const taken = new Set<string>();
	for (const own of [...sets.values()].sort((a, b) => b.length - a.length)) {
		if (own.length < 3 || groups.length === GROUPS) {
			rest.nodes.push(...own);
			continue;
		}
		const name = call(own, taken);
		taken.add(name);
		const group = { name, hue: HUES[groups.length], nodes: own };
		for (const n of own) n.group = group;
		groups.push(group);
	}
	if (rest.nodes.length) groups.push(rest);

	// Each group starts in its own place, the biggest in the middle.
	const wide = Math.sqrt(nodes.length) * 21;
	groups.forEach((g, i) => {
		const turn = i * 2.39996;
		const far = i ? wide * (0.55 + 0.5 * Math.sqrt(i / groups.length)) : 0;
		g.nodes.forEach((n, k) => {
			const old = before.get(n.path);
			const d = 9 * Math.sqrt(k + 0.5);
			n.x = old?.x ?? Math.cos(turn) * far + Math.cos(k * 2.39996) * d;
			n.y = old?.y ?? Math.sin(turn) * far + Math.sin(k * 2.39996) * d;
		});
	});
	return {
		nodes,
		links,
		groups,
		alone: graph.files.length - joined.length,
		left: joined.length - chosen.length,
	};
}

/**
 * One step of the forces. `heat` goes from one, everything moves, to zero, all still. `wide` is
 * how much wider than tall the place is, so the web takes its shape.
 */
export function settle(
	{ nodes, links, groups }: Scene,
	heat: number,
	wide: number,
) {
	const lean = Math.max(0.55, Math.min(1.8, wide));
	for (let i = 0; i < nodes.length; i++) {
		const a = nodes[i];
		for (let j = i + 1; j < nodes.length; j++) {
			const b = nodes[j];
			let dx = b.x - a.x;
			let dy = b.y - a.y;
			let d = dx * dx + dy * dy;
			if (d > 160_000) continue;
			if (d < 0.01) {
				dx = ((i % 7) - 3) * 0.1 + 0.05;
				dy = ((j % 5) - 2) * 0.1 + 0.05;
				d = 0.05;
			}
			const touch = a.r + b.r + 7;
			const push =
				((a.group === b.group ? 150 : 250) * heat) / Math.max(d, 30) +
				(d < touch * touch ? (touch / Math.sqrt(d) - 1) * 0.35 : 0);
			a.vx -= dx * push;
			a.vy -= dy * push;
			b.vx += dx * push;
			b.vy += dy * push;
		}
	}
	for (const [a, b] of links) {
		const dx = b.x - a.x;
		const dy = b.y - a.y;
		const d = Math.hypot(dx, dy) || 1;
		const same = a.group === b.group;
		const few = Math.min(
			a.uses.length + a.users.length,
			b.uses.length + b.users.length,
		);
		const pull =
			((d - (same ? 34 : 105)) / d) * heat * ((same ? 0.55 : 0.12) / few);
		a.vx += dx * pull;
		a.vy += dy * pull;
		b.vx -= dx * pull;
		b.vy -= dy * pull;
	}
	for (const g of groups) {
		const m = middle(g.nodes);
		for (const n of g.nodes) {
			if (g.hue !== null) {
				n.vx += (m.x - n.x) * 0.045 * heat;
				n.vy += (m.y - n.y) * 0.045 * heat;
			}
			n.vx -= (n.x * 0.023 * heat) / lean;
			n.vy -= n.y * 0.023 * heat * lean;
		}
	}
	for (const n of nodes) {
		const v = Math.hypot(n.vx, n.vy);
		const slow = v > 26 ? 26 / v : 1;
		if (!n.held) {
			n.x += n.vx * slow;
			n.y += n.vy * slow;
		}
		n.vx *= 0.58 * slow;
		n.vy *= 0.58 * slow;
	}
}
export function middle(nodes: Node[]) {
	let [x, y] = [0, 0];
	for (const n of nodes) {
		x += n.x;
		y += n.y;
	}
	const m = { x: x / nodes.length, y: y / nodes.length, r: 0 };
	let sum = 0;
	for (const n of nodes) sum += (n.x - m.x) ** 2 + (n.y - m.y) ** 2;
	m.r = Math.sqrt(sum / nodes.length);
	return m;
}
/** Everything that is reached from a file, following who uses it or what it uses. */
export function reach(from: Node, by: "uses" | "users") {
	const seen = new Set([from]);
	for (const n of seen) for (const o of n[by]) seen.add(o);
	seen.delete(from);
	return seen;
}

export type Stop = { node: Node; text: string };
const files = (n: number) => (n === 1 ? tr("1 archivo") : trx`${n} archivos`);
/** A walk through the project in a few steps: where it starts and what holds it together. */
export function tour({ nodes, groups }: Scene): Stop[] {
	const code = nodes.filter(
		(n) => !["tests", "docs", "setup", "styles"].includes(n.part),
	);
	if (code.length < 4) return [];
	const START = /^(main|index|app|_layout|layout|server|program)\./i;
	const start = [...code]
		.sort(
			(a, b) =>
				Number(START.test(b.name)) - Number(START.test(a.name)) ||
				b.uses.length - a.uses.length,
		)
		.slice(0, 14)
		.map((n) => ({ n, far: reach(n, "uses").size }))
		.sort((a, b) => b.far - a.far || a.n.users.length - b.n.users.length)[0];
	const stops: Stop[] = [
		{
			node: start.n,
			text: trx`Empezá por acá: desde este archivo se llega a ${files(start.far)}.`,
		},
	];
	for (const g of groups) {
		if (g.hue === null || stops.length === 7) continue;
		const own = g.nodes.filter(
			(n) => code.includes(n) && !stops.some((s) => s.node === n),
		);
		if (!own.length) continue;
		const hub = own.reduce((a, b) => (b.users.length > a.users.length ? b : a));
		if (hub.users.length < 2) continue;
		stops.push({
			node: hub,
			text: trx`Es el centro de «${g.name}», un grupo de ${files(g.nodes.length)}. Lo usan ${hub.users.length}: si falla, se nota en todos.`,
		});
	}
	return stops.length > 1 ? stops : [];
}
