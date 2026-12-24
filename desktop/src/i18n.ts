import { en } from "./i18n.en.ts";

export type Language = "es" | "en";
const KEY = "covalos.language";

// Read once, before any module builds its labels.
function read(): Language {
	try {
		const saved = localStorage.getItem(KEY);
		if (saved === "es" || saved === "en") return saved;
	} catch {
		/* No storage: follow the system. */
	}
	// Outside a window (the Node tests) the source language applies.
	if (typeof document === "undefined") return "es";
	return navigator.language.startsWith("es") ? "es" : "en";
}

export const language = read();
export const locale = language === "es" ? "es-AR" : "en-US";

export const tr = (text: string): string =>
	language === "es" ? text : (en[text] ?? text);

/** The same for a template: its key marks each value as {0}, {1}. */
export function trx(parts: TemplateStringsArray, ...values: unknown[]): string {
	const key = parts.reduce((all, part, i) => `${all}{${i - 1}}${part}`);
	const found = language === "es" ? key : (en[key] ?? key);
	return found.replace(/\{(\d+)\}/g, (_, i) => String(values[Number(i)]));
}
