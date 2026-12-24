// What the person writes and what travels with it, in one text. The agent reads it as is, and the
// conversation takes it apart again to show each piece.
export type Block = { label: string; lang: string; text: string };
export type Parts = {
	text: string;
	blocks: Block[];
	pictures: string[];
	rules: string[];
};
const PICTURES = "Imágenes adjuntas: ";
const RULES = "Preferencias de este proyecto:";

/** In a fence longer than any inside it. */
function fenced({ label, lang, text }: Block) {
	const longest = Math.max(
		2,
		...[...text.matchAll(/`+/g)].map((m) => m[0].length),
	);
	const fence = "`".repeat(longest + 1);
	return `${label}:\n${fence}${lang}\n${text}\n${fence}`;
}
export const compose = ({ text, blocks, pictures, rules }: Parts) =>
	[
		text,
		...blocks.map(fenced),
		pictures.length && PICTURES + pictures.join(", "),
		rules.length && [RULES, ...rules.map((r) => `- ${r}`)].join("\n"),
	]
		.filter(Boolean)
		.join("\n\n");

const BLOCK =
	/\n\n([^\n]+):\n(`{3,})([^\n`]*)\n([\s\S]*?)\n\2(?=\n\n[^\n]+:\n`{3}|$)/y;
export function parse(body: string): Parts {
	const parts: Parts = { text: body, blocks: [], pictures: [], rules: [] };
	const cut = (mark: string) => {
		const at = parts.text.lastIndexOf(`\n\n${mark}`);
		if (at < 0) return null;
		const rest = parts.text.slice(at + 2 + mark.length);
		return { at, rest };
	};
	const rules = cut(`${RULES}\n`);
	if (rules?.rest.split("\n").every((l) => l.startsWith("- "))) {
		parts.rules = rules.rest.split("\n").map((l) => l.slice(2));
		parts.text = parts.text.slice(0, rules.at);
	}
	const pictures = cut(PICTURES);
	if (pictures && !pictures.rest.includes("\n")) {
		parts.pictures = pictures.rest.split(", ");
		parts.text = parts.text.slice(0, pictures.at);
	}
	// The blocks go at the end: from the first one, nothing else may follow.
	const { text } = parts;
	for (
		let at = text.indexOf("\n\n");
		at >= 0;
		at = text.indexOf("\n\n", at + 2)
	) {
		const blocks: Block[] = [];
		BLOCK.lastIndex = at;
		let end = at;
		for (let m = BLOCK.exec(text); m; m = BLOCK.exec(text)) {
			blocks.push({ label: m[1], lang: m[3], text: m[4] });
			end = BLOCK.lastIndex;
		}
		if (blocks.length && end === text.length)
			return { ...parts, text: text.slice(0, at), blocks };
	}
	return parts;
}

const CLOSING = /\n?[ \t]*[*_]*(Sigue|Recordar)[*_]*:[ \t]*([^\n]*)\s*$/;
/** Takes from an answer the lines that Covalos shows apart: the next step and what to remember. */
export function closing(body: string) {
	let text = body;
	let next = "";
	const keep: string[] = [];
	for (let m = CLOSING.exec(text); m; m = CLOSING.exec(text)) {
		// Only whole lines: the same word inside a sentence is part of the answer.
		if (m.index > 0 && !m[0].startsWith("\n")) break;
		const said = m[2].replace(/^["«*_\s]+|["»*_\s]+$/g, "");
		if (said && m[1] === "Sigue") next ||= said;
		else if (said) keep.unshift(said);
		text = text.slice(0, m.index);
	}
	return { text: text.trimEnd(), next, keep };
}

export type Question = { text: string; options: string[] };
const QUESTION =
	/^[ \t]*(?:(`{3,}|~{3,})(.*)|(?:[-*]|\d+[.)])?[ \t]*[*_]*Pregunta[*_]*:[*_]*[ \t]*(.*))$/gm;
/** Takes from an answer what the agent asks before it starts. The first option is the best one. */
export function asking(body: string) {
	const list: Question[] = [];
	let fence = "";
	const text = body.replace(
		QUESTION,
		(full, marker: string, rest: string, line: string) => {
			if (marker) {
				if (!fence) fence = marker;
				else if (marker.startsWith(fence) && !rest.trim()) fence = "";
				return full;
			}
			if (fence || list.length >= 4) return full;
			const [question, ...options] = line
				.split("|")
				.map((p) => p.replace(/^[*_\s]+|[*_\s]+$/g, ""));
			if (question && !list.some((q) => q.text === question))
				list.push({
					text: question,
					options: [...new Set(options.filter(Boolean))].slice(0, 4),
				});
			return "";
		},
	);
	return { text: list.length ? text.trim() : body, list };
}
