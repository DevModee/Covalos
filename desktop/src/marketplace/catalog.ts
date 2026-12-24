import type { Skill } from "../assist/plan";
import { tr, trx } from "../i18n.ts";

/** The catalogue ships with Desktop. A local file can never register executable code. */
type Base = {
	id: string;
	name: string;
	summary: string;
	version: string;
	requires: string;
};
export type Colors = {
	base: "dark" | "dim" | "light";
	canvas: string;
	surface: string;
	panel: string;
	accent: string;
};
type Theme = { kind: "theme"; colors: Colors };
type Manual = { kind: "skill"; instructions: string };
export type Local = Base & (Theme | Manual) & { format: 1; author: string };
type Included = Base &
	(
		| Theme
		| Manual
		| { kind: "skill"; builtin: Skill }
		| { kind: "plugin"; plugin: "spotify" }
	);
export type Item = Included | Local;
export const local = (item: Item): item is Local => "author" in item;
export const mediaId = "covalos.spotify";
/** The host defines these rights. An imported manifest cannot ask for others. */
export function permission(item: Item) {
	if (item.kind === "plugin") return "spotify.transport";
	if (item.kind === "theme") return "appearance.colors";
	if ("builtin" in item) return "agent.builtin";
	return "agent.readonly";
}
const release = { version: "1.0.0", requires: "1.3.1" };
const guide = (builtin: Skill, name: string, summary: string): Included => ({
	...release,
	kind: "skill",
	id: `covalos.${builtin}`,
	builtin,
	name,
	summary,
});

export const catalog: readonly Included[] = [
	{
		...release,
		kind: "plugin",
		id: mediaId,
		plugin: "spotify",
		name: tr("Control de Spotify"),
		summary: tr(
			"Controlá la música de Spotify para Windows sin salir del editor.",
		),
	},
	{
		...release,
		kind: "skill",
		id: "covalos.revision",
		name: tr("Revisión de cambios"),
		summary: tr("Revisá riesgos y pruebas pendientes antes de entregar."),
		instructions: tr(
			"Revisá los cambios del pedido. Priorizá errores reproducibles y regresiones. Para cada hallazgo indicá archivo, línea y una prueba que lo detecte. Si no encontrás problemas, nombrá solo lo que falta comprobar.",
		),
	},
	{
		...release,
		kind: "theme",
		id: "covalos.noche",
		name: tr("Noche azul"),
		summary: tr("Fondo azul profundo y acentos celestes."),
		colors: {
			base: "dark",
			canvas: "#0a1120",
			surface: "#101a2b",
			panel: "#172338",
			accent: "#9ed6ff",
		},
	},
	guide(
		"debug",
		tr("Diagnóstico"),
		tr("Buscá la causa antes de corregir un error."),
	),
	guide(
		"test",
		tr("Pruebas de comportamiento"),
		tr("Comprobá primero el caso que debe funcionar."),
	),
	guide(
		"verify",
		tr("Verificación"),
		tr("Pedí resultados concretos al terminar un cambio."),
	),
	guide(
		"handoff",
		tr("Continuidad"),
		tr("Al resumir, conservá decisiones y pendientes."),
	),
	guide(
		"clarify",
		tr("Aclarar el pedido"),
		tr("Resolvé dudas importantes antes de programar."),
	),
	{
		...release,
		kind: "theme",
		id: "covalos.arcilla",
		name: tr("Arcilla"),
		summary: tr("Papel cálido con detalles terracota."),
		colors: {
			base: "light",
			canvas: "#faf5ed",
			surface: "#fffcf7",
			panel: "#f6efe7",
			accent: "#903e24",
		},
	},
	{
		...release,
		kind: "theme",
		id: "covalos.bosque",
		name: tr("Bosque"),
		summary: tr("Verdes apagados con un acento menta."),
		colors: {
			base: "dim",
			canvas: "#121c1a",
			surface: "#182420",
			panel: "#1c2925",
			accent: "#9ae6be",
		},
	},
];

export const limit = 16 * 1024;
const maxLocal = 48;
const version = /^(?:0|[1-9]\d{0,4})(?:\.(?:0|[1-9]\d{0,4})){2}$/;
export function compare(left: string, right: string) {
	const rhs = right.split(".").map(Number);
	for (const [i, n] of left.split(".").entries()) {
		const diff = Number(n) - rhs[i];
		if (diff) return diff;
	}
	return 0;
}

export function incompatible(item: Item, desktop: string, windows: boolean) {
	if (!version.test(desktop) || compare(item.requires, desktop) > 0)
		return trx`Necesitás Covalos ${item.requires} o posterior.`;
	if (item.kind === "plugin" && !windows)
		return tr("Disponible en Windows con controles multimedia.");
	return "";
}

function object(value: unknown): value is Record<string, unknown> {
	return !!value && typeof value === "object" && !Array.isArray(value);
}
function exact(value: Record<string, unknown>, keys: string[]) {
	if (
		Object.keys(value).length !== keys.length ||
		keys.some((k) => !Object.hasOwn(value, k))
	)
		throw new Error(tr("Hay campos desconocidos o faltan datos del paquete."));
}
function words(
	value: unknown,
	max: number,
	multiline = false,
): value is string {
	return (
		typeof value === "string" &&
		value.length <= max &&
		!!value.trim() &&
		!/[\p{Cf}\p{Cs}]/u.test(value) &&
		![...value].some(
			(c) => /\p{Cc}/u.test(c) && !(multiline && "\n\t".includes(c)),
		)
	);
}

function light(hex: string) {
	const parts = [1, 3, 5].map((i) => {
		const s = Number.parseInt(hex.slice(i, i + 2), 16) / 255;
		return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	});
	return parts[0] * 0.2126 + parts[1] * 0.7152 + parts[2] * 0.0722;
}
function contrast(a: string, b: string) {
	const x = light(a),
		y = light(b);
	return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}
/** Palette only. Styles, URLs, HTML and background scripts have no representation. */
export function palette(value: unknown): Colors {
	if (!object(value)) throw new Error(tr("Falta la paleta del tema."));
	exact(value, ["base", "canvas", "surface", "panel", "accent"]);
	const { base } = value;
	if (base !== "dark" && base !== "dim" && base !== "light")
		throw new Error(tr("Tema base desconocido."));
	const color = (v: unknown) => {
		if (typeof v !== "string" || !/^#[0-9a-f]{6}$/i.test(v))
			throw new Error(tr("Usá colores de seis dígitos (#RRGGBB)."));
		return v;
	};
	const canvas = color(value.canvas),
		surface = color(value.surface),
		panel = color(value.panel),
		accent = color(value.accent);
	const bright = base === "light";
	const muted = bright ? "#55595e" : base === "dim" ? "#bac3b6" : "#a3a8a0";
	const focus = bright ? "#1d5fbf" : "#91bcff";
	if (
		[canvas, surface, panel].some(
			(c) =>
				contrast(muted, c) < 4.5 ||
				contrast(accent, c) < 4.5 ||
				contrast(focus, c) < 3,
		) ||
		contrast(accent, bright ? "#ffffff" : "#0b0d0b") < 4.5
	)
		throw new Error(
			tr("El texto o el foco tienen poco contraste con el fondo."),
		);
	return { base, canvas, surface, panel, accent };
}

export function parseLocal(value: unknown): Local {
	if (
		!object(value) ||
		value.format !== 1 ||
		(value.kind !== "theme" && value.kind !== "skill")
	)
		throw new Error(
			tr(
				"Solo se pueden importar temas y skills de formato 1, sin código ejecutable.",
			),
		);
	exact(value, [
		"format",
		"kind",
		"id",
		"version",
		"requires",
		"author",
		"name",
		"summary",
		value.kind === "theme" ? "colors" : "instructions",
	]);
	const { id, author, name, summary, requires, version: revision } = value;
	if (
		typeof id !== "string" ||
		!/^[a-z][a-z0-9-]{1,30}\.[a-z][a-z0-9-]{1,30}$/.test(id) ||
		id.startsWith("covalos.")
	)
		throw new Error(tr("Usá un identificador propio como equipo.nombre."));
	if (!words(name, 56) || !words(summary, 190) || !words(author, 46))
		throw new Error(tr("Revisá el nombre, la descripción y el autor."));
	if (
		typeof revision !== "string" ||
		!version.test(revision) ||
		typeof requires !== "string" ||
		!version.test(requires)
	)
		throw new Error(tr("Usá versiones de tres números, como 1.0.0."));
	const data = {
		format: 1 as const,
		id,
		author,
		name,
		summary,
		version: revision,
		requires,
	};
	if (value.kind === "theme")
		return { ...data, kind: "theme", colors: palette(value.colors) };
	if (!words(value.instructions, 1600, true))
		throw new Error(
			tr("La guía necesita entre 1 y 1.600 caracteres legibles."),
		);
	return { ...data, kind: "skill", instructions: value.instructions };
}
export function fromFile(text: string) {
	if (new TextEncoder().encode(text).length > limit)
		throw new Error(tr("El archivo supera los 16 KB."));
	let value: unknown;
	try {
		value = JSON.parse(text);
	} catch {
		throw new Error(tr("El archivo no contiene un paquete JSON válido."));
	}
	return parseLocal(value);
}

export type Entry = {
	id: string;
	version: string;
	enabled: boolean;
	grant?: ReturnType<typeof permission>;
	file?: Local;
};
export type Library = readonly Entry[];
export function initial(): Library {
	return catalog
		.filter((i) => "builtin" in i)
		.map((item) => ({
			id: item.id,
			version: item.version,
			enabled: true,
			grant: permission(item),
		}));
}
export const resolve = (e: Entry): Item | undefined =>
	catalog.find((i) => i.id === e.id) ?? e.file;
export function restore(
	text: string | null,
	desktop = "1.3.1",
	windows = true,
): Library {
	if (text === null) return initial();
	let entries: unknown;
	try {
		entries = JSON.parse(text);
	} catch {
		return [];
	}
	if (!Array.isArray(entries) || entries.length > catalog.length + maxLocal)
		return [];
	const result: Entry[] = [];
	let theme = false,
		imported = 0;
	for (const row of entries) {
		try {
			if (
				!object(row) ||
				typeof row.enabled !== "boolean" ||
				typeof row.id !== "string" ||
				typeof row.version !== "string" ||
				!version.test(row.version) ||
				result.some((e) => e.id === row.id)
			)
				continue;
			const file = row.file === undefined ? undefined : parseLocal(row.file);
			const item = file ?? catalog.find((item) => item.id === row.id);
			if (!item || item.id !== row.id || (file && file.version !== row.version))
				continue;
			if (file && ++imported > maxLocal) continue;
			const enabled =
				row.enabled &&
				row.grant === permission(item) &&
				!incompatible(item, desktop, windows) &&
				!(item.kind === "theme" && theme);
			if (item.kind === "theme" && enabled) theme = true;
			result.push({
				id: item.id,
				version: row.version,
				enabled,
				...(enabled && { grant: permission(item) }),
				...(file && { file }),
			});
		} catch {
			/* One damaged package cannot disable the others. */
		}
	}
	return result;
}
export function active(library: Library, id: string) {
	const entry = library.find((e) => e.id === id);
	if (!entry?.enabled) return false;
	const item = resolve(entry);
	return (
		!!item && item.version === entry.version && entry.grant === permission(item)
	);
}

export type Change = "install" | "enable" | "disable" | "remove";
export function change(
	library: Library,
	item: Item,
	action: Change,
	desktop: string,
	windows: boolean,
): Library {
	const previous = library.find((e) => e.id === item.id);
	if (action === "remove") return library.filter((e) => e.id !== item.id);
	if (action === "disable")
		return library.map((e) =>
			e.id === item.id ? { ...e, enabled: false, grant: undefined } : e,
		);
	if (local(item)) item = parseLocal(item);
	else if (!catalog.includes(item))
		throw new Error(tr("Ese paquete no está en el catálogo de Covalos."));
	const reason = incompatible(item, desktop, windows);
	if (reason) throw new Error(reason);
	if (action === "enable" && (!previous || previous.version !== item.version))
		throw new Error(tr("Instalá la versión actual antes de activarla."));
	if (action === "enable" && previous?.file) item = previous.file;
	if (previous && action === "install") {
		if (compare(item.version, previous.version) <= 0)
			throw new Error(tr("Ya tenés esta versión u otra más nueva."));
		if (
			previous.file &&
			(previous.file.kind !== item.kind ||
				!local(item) ||
				previous.file.author !== item.author)
		)
			throw new Error(tr("El autor o el tipo difieren del paquete instalado."));
	}
	if (
		!previous &&
		local(item) &&
		library.filter((e) => e.file).length >= maxLocal
	)
		throw new Error(
			tr("Ya instalaste 48 archivos locales. Quitá uno antes de continuar."),
		);
	const enabled = action === "enable" || !previous || previous.enabled;
	const next: Entry = {
		id: item.id,
		version: item.version,
		enabled,
		...(enabled && { grant: permission(item) }),
		...(local(item) && { file: item }),
	};
	const others = library
		.filter((e) => e.id !== item.id)
		.map((e) =>
			enabled && item.kind === "theme" && resolve(e)?.kind === "theme"
				? { ...e, enabled: false, grant: undefined }
				: e,
		);
	return [...others, next];
}

/** Imported text is used only for a literal, explicit /author.name at the start of this message. */
export function manual(library: Library, text: string) {
	const shortcut = /^\/([a-z][a-z0-9-]*\.[a-z][a-z0-9-]*)(?:\s|$)/.exec(
		text.trimStart(),
	)?.[1];
	if (!shortcut || !active(library, shortcut)) return;
	const entry = library.find((e) => e.id === shortcut);
	const item = entry && resolve(entry);
	if (item?.kind === "skill" && "instructions" in item) return item;
}

export const storageKey = "covalos.marketplace.1";
export const onWindows = () => /Windows/i.test(navigator.userAgent);

export type Filter = Item["kind"] | "all" | "installed";
const fold = (s: string) =>
	s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
export function findItems(library: Library, filter: Filter, text: string) {
	const terms = fold(text).split(/\s+/).filter(Boolean);
	const localItems = library.flatMap((e) => (e.file ? [e.file] : []));
	return [...catalog, ...localItems].filter((item) => {
		if (filter === "installed") {
			if (!library.some((e) => e.id === item.id)) return false;
		} else if (filter !== "all" && item.kind !== filter) return false;
		if (terms.length === 0) return true;
		const kind = item.kind === "theme" ? "temas" : `${item.kind}s`;
		const author = local(item) ? item.author : "Covalos";
		const field = fold(
			[item.name, item.summary, kind, author, item.id].join(" "),
		);
		return terms.every((word) => field.includes(word));
	});
}

export function selectedTheme(library: Library) {
	for (const e of library) {
		if (!e.enabled || e.grant !== "appearance.colors") continue;
		const item = resolve(e);
		if (item?.kind === "theme" && e.version === item.version) return item;
	}
}

export function readLibrary(desktop: string) {
	try {
		return restore(localStorage.getItem(storageKey), desktop, onWindows());
	} catch {
		return initial();
	}
}

/** Commit the whole change in one write. A quota error leaves the old permissions intact. */
export function persist(library: Library) {
	try {
		localStorage.setItem(storageKey, JSON.stringify(library));
	} catch {
		throw new Error(
			tr(
				"No se pudo guardar el cambio en esta computadora. Revisá el espacio disponible.",
			),
		);
	}
}

export async function inspect(file: File) {
	if (file.size > limit) throw new Error(tr("El archivo supera los 16 KB."));
	const data = await file.arrayBuffer();
	const item = fromFile(new TextDecoder("utf-8", { fatal: true }).decode(data));
	const digest = await crypto.subtle.digest("SHA-256", data);
	const hash = [...new Uint8Array(digest)]
		.map((n) => n.toString(16).padStart(2, "0"))
		.join("");
	return { item, hash };
}
