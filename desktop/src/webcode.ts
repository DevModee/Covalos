import { tr } from "./i18n";
import { ipc } from "./ipc";
import { get, here } from "./store";

/** What the page says about one of its elements. It is data of the page, never an instruction. */
export type Element = {
	selector: string;
	tag: string;
	id: string;
	classes: string;
	test: string;
	text: string;
	html: string;
	width: number;
	height: number;
	styles: Record<string, string>;
	source: {
		file: string | null;
		line: number | null;
		component: string | null;
	} | null;
};
export type Place = {
	path: string;
	line: number;
	/** The framework said the file. Otherwise it is the best match of a search. */
	sure: boolean;
};

const text = (v: unknown, n: number) =>
	typeof v === "string" ? v.slice(0, n) : "";
const number = (v: unknown) =>
	typeof v === "number" && Number.isFinite(v) ? v : 0;
/** The page is not trusted: only what has the expected shape goes on. */
export function readElement(raw: unknown): Element | null {
	if (!raw || typeof raw !== "object") return null;
	const r = raw as Record<string, unknown>;
	const source = r.source as Record<string, unknown> | null | undefined;
	if (!text(r.selector, 600) || !text(r.tag, 60)) return null;
	return {
		selector: text(r.selector, 600),
		tag: text(r.tag, 60),
		id: text(r.id, 120),
		classes: text(r.classes, 300),
		test: text(r.test, 120),
		text: text(r.text, 200),
		html: text(r.html, 1200),
		width: number(r.width),
		height: number(r.height),
		styles: Object.fromEntries(
			Object.entries((r.styles as object) ?? {})
				.slice(0, 12)
				.map(([k, v]) => [k.slice(0, 40), text(v, 120)]),
		),
		source:
			source && typeof source === "object"
				? {
						file: text(source.file, 500) || null,
						line: number(source.line) || null,
						component: text(source.component, 80) || null,
					}
				: null,
	};
}

const markup = /\.(tsx|jsx|vue|svelte|astro|html?|php|erb|hbs|js|ts|mdx?)$/i;
/** The file of the project a page or a compiler names in its own way. */
export function ownFile(raw: string, files: string[]) {
	let name = raw;
	try {
		if (/^(https?|file):/.test(raw))
			name = decodeURIComponent(new URL(raw).pathname);
	} catch {
		return null;
	}
	name = name
		.replace(/\\/g, "/")
		.replace(/[?#].*$/, "")
		.replace(/^\/@fs/, "");
	const low = name.toLowerCase();
	const whole = files.filter((f) => `/${low}`.endsWith(`/${f.toLowerCase()}`));
	if (whole.length)
		return whole.reduce((a, b) => (b.length > a.length ? b : a));
	// A server started inside a folder names its files from there.
	const tail = low.replace(/^\/+/, "");
	const inside = files.filter((f) => f.toLowerCase().endsWith(`/${tail}`));
	return inside.length === 1 ? inside[0] : null;
}

/** The line that looks most like the element. */
export function bestLine(code: string, el: Element) {
	const lines = code.split("\n");
	const words = el.text.split(/\s+/).slice(0, 4).join(" ");
	const classes = el.classes.split(/\s+/).filter((c) => c.length > 2);
	let best = { line: 0, score: 0 };
	lines.forEach((row, i) => {
		let score = 0;
		if (el.id && new RegExp(`id=["'{\`]+${literal(el.id)}\\b`).test(row))
			score += 9;
		if (el.test && row.includes(el.test)) score += 9;
		if (new RegExp(`<${literal(el.tag)}[\\s>/]`, "i").test(row)) {
			score += 2;
			// The text and the classes of a tag usually go on the next lines.
			const near = lines.slice(i, i + 7).join("\n");
			if (words && near.includes(words)) score += 4;
			score += Math.min(4, classes.filter((c) => near.includes(c)).length * 2);
		} else if (words.length > 3 && row.includes(words)) score += 3;
		if (score > best.score) best = { line: i + 1, score };
	});
	return best;
}
const literal = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export async function locate(el: Element): Promise<Place | null> {
	const { source } = el;
	const files = (await here((e) => ipc.index(e))) ?? [];
	if (source?.file) {
		const path = ownFile(source.file, files);
		if (path) {
			if (source.line) return { path, line: source.line, sure: true };
			const doc = await here((e) => ipc.read(e, path)).catch(() => null);
			const code = doc?.text ?? "";
			const found = bestLine(code, el);
			if (found.score > 2) return { path, line: found.line, sure: true };
			const own =
				source.component &&
				code
					.split("\n")
					.findIndex((l) =>
						new RegExp(
							`\\b(function|const|class)\\s+${literal(source.component ?? "")}\\b`,
						).test(l),
					);
			return {
				path,
				line: typeof own === "number" && own >= 0 ? own + 1 : 1,
				sure: true,
			};
		}
	}
	// Without a framework that says it, the most particular thing the element has.
	const clues = [
		el.id,
		el.test,
		el.text.length > 3 ? el.text.split(/\s+/).slice(0, 4).join(" ") : "",
		el.classes.split(/\s+/).sort((a, b) => b.length - a.length)[0] ?? "",
		source?.component ?? "",
	].filter((c) => c.length > 2);
	let best: (Place & { score: number }) | null = null;
	for (const clue of clues) {
		const epoch = get().view?.epoch;
		if (!epoch) return null;
		const data = await ipc
			.search(epoch, 900_000 + Math.floor(Math.random() * 90_000), clue)
			.catch(() => null);
		const paths = [
			...new Set(data?.hits.map((h) => h.path).filter((p) => markup.test(p))),
		].slice(0, 5);
		for (const path of paths) {
			const doc = await here((e) => ipc.read(e, path)).catch(() => null);
			const { line, score } = bestLine(doc?.text ?? "", el);
			if (score > (best?.score ?? 2)) best = { path, line, score, sure: false };
		}
		if (best) break;
	}
	return best && { path: best.path, line: best.line, sure: false };
}

const names: Record<string, string> = {
	color: tr("Color"),
	backgroundColor: tr("Fondo"),
	fontSize: tr("Tamaño de letra"),
	fontWeight: tr("Grosor"),
	padding: tr("Relleno"),
	margin: tr("Margen"),
	borderRadius: tr("Esquinas"),
	gap: tr("Separación"),
	display: tr("Disposición"),
};
/** What is different in the page, not what the agent says it did. */
export function differences(
	a: Element,
	b: Element,
): [string, string, string][] {
	const out: [string, string, string][] = [];
	if (a.text !== b.text)
		out.push([tr("Texto"), a.text || tr("vacío"), b.text || tr("vacío")]);
	if (Math.abs(a.width - b.width) > 1 || Math.abs(a.height - b.height) > 1)
		out.push([
			tr("Tamaño"),
			`${a.width} × ${a.height}`,
			`${b.width} × ${b.height}`,
		]);
	for (const [key, label] of Object.entries(names))
		if (a.styles[key] !== b.styles[key])
			out.push([label, a.styles[key] ?? "", b.styles[key] ?? ""]);
	return out;
}
