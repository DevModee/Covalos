import { tr, trx } from "./i18n";
import { current } from "./prefs";

/** What the window answers to. The rest of the combinations belong to the editor. */
export const actions = [
	["mode", tr("Cambiar entre Chat y Code"), "Ctrl+E"],
	["luma", tr("Abrir o plegar a Luma en Code"), "Ctrl+J"],
	["panel", tr("Mostrar u ocultar el panel lateral"), "Ctrl+B"],
	["zen", tr("Concentrarte en el código"), "Ctrl+Shift+Enter"],
	["terminal", tr("Mostrar u ocultar la terminal"), "Ctrl+`"],
	["web", tr("Ver la página del proyecto"), "Ctrl+Shift+B"],
	["task", tr("Nueva tarea"), "Ctrl+Shift+N"],
	["branch", tr("Bifurcar la conversación"), "Ctrl+Shift+D"],
	["map", tr("Mapa del proyecto en vivo"), "Ctrl+Shift+G"],
	["file", tr("Abrir un archivo por nombre"), "Ctrl+P"],
	["search", tr("Buscar en el proyecto"), "Ctrl+Shift+F"],
	["problems", tr("Problemas del proyecto"), "Ctrl+Shift+M"],
	["save", tr("Guardar"), "Ctrl+S"],
	["settings", tr("Ajustes"), "Ctrl+,"],
	["musicBack", tr("Spotify · Anterior"), "Ctrl+Alt+J"],
	["musicToggle", tr("Spotify · Pausar o reanudar"), "Ctrl+Alt+K"],
	["musicNext", tr("Spotify · Siguiente"), "Ctrl+Alt+L"],
] as const;
export type Action = (typeof actions)[number][0];
/** Shown so they can be learned. They come from the editor and stay as they are. */
export const fixed: [string, string][] = [
	[tr("Buscar y reemplazar en el archivo"), "Ctrl+F"],
	[tr("Ir a la línea"), "Ctrl+G"],
	[tr("Símbolos del archivo"), "Ctrl+Shift+O"],
	[tr("Ir a la definición"), "F12"],
	[tr("Pedir a Luma por lo seleccionado"), "Ctrl+L"],
	[tr("Pedir una sugerencia con tu cuenta"), "Alt+\\"],
	[tr("Aceptar la sugerencia"), "Tab"],
	[tr("Aceptar una palabra"), "Ctrl+→"],
	[tr("Deshacer"), "Ctrl+Z"],
	[tr("Rehacer"), "Ctrl+Y"],
	[tr("Mover la línea"), "Alt+↑ / Alt+↓"],
	[tr("Comentar"), "Ctrl+/"],
];
const taken = new Set([
	...fixed.map(([, combo]) => combo),
	..."ACDVXYZ".split("").map((k) => `Ctrl+${k}`),
	"Alt+F4",
]);

export const comboOf = (action: Action) =>
	current().keys[action] ?? actions.find(([id]) => id === action)?.[2] ?? "";
/** The combination of an event as it is written on screen, or nothing without a modifier. */
export function comboFrom(e: KeyboardEvent) {
	if (e.getModifierState("AltGraph")) return "";
	const key = /^\p{L}$/u.test(e.key)
		? e.key.toUpperCase()
		: /^(Key|Digit)/.test(e.code)
			? e.code.replace(/^(Key|Digit)/, "")
			: e.code === "Backquote"
				? "`"
				: e.key;
	if (/^(Control|Shift|Alt|Meta|Dead|Unidentified|Process)$/.test(key))
		return "";
	const mods = [
		(e.ctrlKey || e.metaKey) && "Ctrl",
		e.altKey && "Alt",
		e.shiftKey && "Shift",
	].filter(Boolean);
	if (!/^F\d+$/.test(key) && !mods.some((m) => m !== "Shift")) return "";
	return [...mods, key].join("+");
}
export const actionOf = (e: KeyboardEvent) => {
	const combo = comboFrom(e);
	return combo ? actions.find(([id]) => comboOf(id) === combo)?.[0] : undefined;
};
/** Why a combination cannot be used, or nothing. */
export function clash(action: Action, combo: string) {
	if (taken.has(combo)) return trx`${combo} ya lo usa el editor.`;
	const other = actions.find(([id]) => id !== action && comboOf(id) === combo);
	return other ? trx`${combo} ya está en «${other[1]}».` : "";
}
export const readable = (combo: string) => combo.replace("Shift", tr("Mayús"));
