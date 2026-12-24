import { locale, tr } from "./i18n";
// The files of a project sorted into what each one is for, in words anyone knows. By name and
// folder only: it is instant, it costs nothing and it can be wrong in a project with odd names.
import type { Graph } from "./ipc";

export const parts = {
	screens: [tr("Pantallas"), tr("Lo que ve la gente"), "see"],
	pieces: [tr("Piezas"), tr("Botones, listas y paneles"), "see"],
	styles: [tr("Estilos"), tr("Colores, tamaños y formas"), "see"],
	logic: [tr("Lógica"), tr("Reglas y cálculos de la app"), "work"],
	server: [tr("Servidor"), tr("Lo que pasa por detrás"), "work"],
	data: [tr("Datos"), tr("Lo que la app recuerda"), "keep"],
	tests: [tr("Pruebas"), tr("Comprueban que todo ande"), "help"],
	docs: [tr("Documentos"), tr("Notas e instrucciones"), "help"],
	setup: [tr("Configuración"), tr("Cómo se arma el proyecto"), "help"],
} as const;
export type PartKey = keyof typeof parts;
export const columns = [
	["see", tr("Se ve")],
	["work", tr("Funciona")],
	["keep", tr("Guarda")],
	["help", tr("Apoyo")],
] as const;

const inside = (names: string) => new RegExp(`(^|/)(${names})/`, "i");
const TESTS = /(^|\/)(tests?|__tests__|e2e|specs?)\/|[._-](test|spec)s?\./i;
const SETUP = /\.config\.|(^|\/)\.[^/]+$|\.json$|(^|\/)build\.rs$/i;
const DATA =
	/(^|\/)(db|database|models?|schemas?|migrations|prisma|supabase|entities|repositories|stores?)(\/|\.[a-z]+$)/i;
const SERVER = inside(
	"api|server|backend|controllers?|functions|services|src-tauri",
);
const SCREENS = inside("app|pages|screens|views|routes");
const VISUAL = /\.(tsx|jsx|vue|svelte|astro|html)$/i;

export function partOf(path: string): PartKey {
	if (TESTS.test(path)) return "tests";
	if (/\.md$/i.test(path)) return "docs";
	if (/\.(css|scss|less)$/i.test(path)) return "styles";
	if (SETUP.test(path)) return "setup";
	if (VISUAL.test(path))
		return SCREENS.test(path) ||
			/\.html$/i.test(path) ||
			/(^|\/)(App|index|main)\.|(Page|Screen|View)\./.test(path)
			? "screens"
			: "pieces";
	if (DATA.test(path)) return "data";
	if (SERVER.test(path) || /\.(rs|py|go|java|kt|php|rb|cs)$/i.test(path))
		return "server";
	return "logic";
}

export type Part = {
	key: PartKey;
	/** The most used first. */
	files: { path: string; used: number }[];
	/** How many times it uses each other part. */
	uses: Map<PartKey, number>;
};
export function sortParts(graph: Graph): Part[] {
	const used = new Array<number>(graph.files.length).fill(0);
	const where = graph.files.map(partOf);
	const found = new Map<PartKey, Part>();
	const get = (key: PartKey): Part => {
		const part = found.get(key) ?? { key, files: [], uses: new Map() };
		found.set(key, part);
		return part;
	};
	for (const [a, b] of graph.links) {
		used[b]++;
		if (where[a] === where[b]) continue;
		const part = get(where[a]);
		part.uses.set(where[b], (part.uses.get(where[b]) ?? 0) + 1);
	}
	graph.files.forEach((path, i) => {
		get(where[i]).files.push({ path, used: used[i] });
	});
	for (const part of found.values())
		part.files.sort((a, b) => b.used - a.used || a.path.localeCompare(b.path));
	return (Object.keys(parts) as PartKey[]).flatMap((k) => found.get(k) ?? []);
}
/** «Pantallas, Piezas y Datos» */
export const listed = (keys: PartKey[]) =>
	new Intl.ListFormat(locale, { type: "conjunction" }).format(
		keys.map((k) => parts[k][0]),
	);
