/** Ranks project paths off the main thread. */
type Entry = { path: string; low: string; name: number };
let paths: Entry[] | undefined;

function score(p: Entry, query: string): number {
	const at = p.low.lastIndexOf(query);
	if (at >= p.name) return 1000 - (at - p.name) * 4 - p.low.length * 0.1;
	if (at >= 0) return 600 - p.low.length * 0.1;
	let from = 0;
	let total = 300;
	for (const c of query) {
		const i = p.low.indexOf(c, from);
		if (i < 0) return -1;
		total -= Math.min(i - from, 12);
		from = i + 1;
	}
	return total - p.low.length * 0.1;
}

type Ask = { paths?: string[]; id: number; query: string };
export type Matches = { id: number; found: string[] };
addEventListener("message", (e: MessageEvent<Ask>) => {
	const { data } = e;
	if (data.paths)
		paths = data.paths.map((path) => ({
			path,
			low: path.toLowerCase(),
			name: path.lastIndexOf("/") + 1,
		}));
	if (!paths) return;
	const query = data.query.toLowerCase().replace(/\s+/g, "");
	const found = paths
		.map((p) => ({ path: p.path, rank: score(p, query) }))
		.filter((p) => p.rank > 0)
		.sort((a, b) => b.rank - a.rank)
		.slice(0, 60)
		.map((p) => p.path);
	postMessage({ id: data.id, found } satisfies Matches);
});
