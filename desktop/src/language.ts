import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import {
	defaultKeymap,
	history,
	historyKeymap,
	indentWithTab,
} from "@codemirror/commands";
import {
	bracketMatching,
	HighlightStyle,
	indentOnInput,
	indentUnit,
	syntaxHighlighting,
} from "@codemirror/language";
import {
	highlightSelectionMatches,
	search,
	searchKeymap,
} from "@codemirror/search";
import {
	Annotation,
	Compartment,
	countColumn,
	EditorState,
	type Extension,
	type Range,
	StateEffect,
	StateField,
	Transaction,
} from "@codemirror/state";
import {
	Decoration,
	type DecorationSet,
	drawSelection,
	EditorView,
	highlightActiveLine,
	highlightActiveLineGutter,
	keymap,
	lineNumbers,
	MatchDecorator,
	ViewPlugin,
	type ViewUpdate,
	WidgetType,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import { tr } from "./i18n";
import { BODY } from "./Luma";
import { current as prefs } from "./prefs";

/** Text that did not come from this keyboard. */
export const remote = Annotation.define<boolean>();
export const fresh = StateEffect.define<{
	from: number;
	to: number;
	writing: boolean;
}>();
export const support = new Compartment();
export const locked = new Compartment();
export const compare = new Compartment();

const line = Decoration.line({ class: "cm-fresh" });
const current = Decoration.line({ class: "cm-writing" });
class LumaCaret extends WidgetType {
	eq = () => true;
	toDOM() {
		const el = document.createElement("span");
		el.className = "cm-luma";
		el.setAttribute("aria-hidden", "true");
		const luma = document.createElement("i");
		luma.innerHTML = `<svg viewBox="22 16 156 125"><path d="${BODY}"/><rect x="77" y="75" width="13" height="25" rx="6.5"/><rect x="110" y="75" width="13" height="25" rx="6.5"/></svg>`;
		el.append(luma);
		return el;
	}
}
const caret = Decoration.widget({ widget: new LumaCaret(), side: 1 });
/** Lines written by someone else stay marked until the person edits the file. */
const freshLines = StateField.define<DecorationSet>({
	create: () => Decoration.none,
	update(set, tr) {
		if (tr.docChanged && !tr.annotation(remote)) return Decoration.none;
		let next = set.map(tr.changes);
		for (const e of tr.effects)
			if (e.is(fresh)) {
				if (e.value.to === e.value.from && !e.value.writing) {
					next = Decoration.none;
					continue;
				}
				const add: Range<Decoration>[] = [];
				const last = tr.state.doc.lineAt(
					Math.max(e.value.from, e.value.to - 1),
				);
				for (
					let n = tr.state.doc.lineAt(e.value.from).number;
					n <= last.number;
					n++
				)
					add.push(line.range(tr.state.doc.line(n).from));
				if (e.value.writing)
					add.push(
						current.range(tr.state.doc.lineAt(e.value.to).from),
						caret.range(e.value.to),
					);
				next = Decoration.set(add, true);
			}
		return next;
	},
	provide: (f) => EditorView.decorations.from(f),
});

const colors = HighlightStyle.define([
	{
		tag: [t.keyword, t.operatorKeyword, t.modifier],
		color: "var(--code-keyword)",
	},
	{
		tag: [t.string, t.special(t.string), t.regexp],
		color: "var(--code-string)",
	},
	{ tag: [t.number, t.bool, t.null, t.atom], color: "var(--code-number)" },
	{
		tag: [t.function(t.variableName), t.function(t.propertyName), t.tagName],
		color: "var(--code-name)",
	},
	{
		tag: [t.typeName, t.className, t.namespace],
		color: "var(--code-type)",
	},
	{ tag: [t.propertyName, t.attributeName], color: "var(--heading)" },
	{ tag: [t.comment, t.meta], color: "var(--code-comment)" },
	{ tag: t.heading, color: "var(--heading)", fontWeight: "600" },
	{ tag: [t.link, t.url], color: "var(--link)" },
	{ tag: t.strong, fontWeight: "600" },
	{ tag: t.invalid, color: "var(--error)" },
]);

/** `@param` and the like stand out, so a long comment does not read as one grey block. */
const tags = new MatchDecorator({
	regexp: /(?<=^\s*(?:\/?\*{1,2}|\/\/\/?)\s*)@\w+/g,
	decoration: Decoration.mark({ class: "cm-doc-tag" }),
});
const docTags = ViewPlugin.fromClass(
	class {
		decorations: DecorationSet;
		constructor(view: EditorView) {
			this.decorations = tags.createDeco(view);
		}
		update(u: ViewUpdate) {
			this.decorations = tags.updateDeco(u, this.decorations);
		}
	},
	{ decorations: (v) => v.decorations },
);

/** A long line continues under its own indentation instead of falling back to the margin. */
const HANG = 4;
class HangingIndent {
	decorations: DecorationSet;
	constructor(view: EditorView) {
		this.decorations = this.build(view);
	}
	update(u: ViewUpdate) {
		if (u.docChanged || u.viewportChanged)
			this.decorations = this.build(u.view);
	}
	private build(view: EditorView) {
		const out: Range<Decoration>[] = [];
		const { doc, tabSize } = view.state;
		for (const { from, to } of view.visibleRanges)
			for (let at = from; at <= to; ) {
				const line = doc.lineAt(at);
				const lead = /^\s*/.exec(line.text)?.[0] ?? "";
				// Capped so that deeply nested code keeps room to be read in a narrow panel.
				const columns = Math.min(24, countColumn(lead, tabSize)) + HANG;
				out.push(
					Decoration.line({
						attributes: { style: `--hang:${columns}ch` },
					}).range(line.from),
				);
				at = line.to + 1;
			}
		return Decoration.set(out, true);
	}
}
const wrapping: Extension = [
	EditorView.lineWrapping,
	ViewPlugin.fromClass(HangingIndent, { decorations: (v) => v.decorations }),
];

const names: Record<string, string> = {
	ts: "TypeScript",
	tsx: "TypeScript JSX",
	js: "JavaScript",
	mjs: "JavaScript",
	jsx: "JavaScript JSX",
	rs: "Rust",
	py: "Python",
	css: "CSS",
	html: "HTML",
	json: "JSON",
	md: "Markdown",
};
export const languageOf = (path: string) =>
	names[path.slice(path.lastIndexOf(".") + 1).toLowerCase()] ?? tr("Texto");

export const syntax = new Compartment();
export async function language(path: string): Promise<Extension> {
	const ext = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
	if (/^[cm]?[jt]sx?$/.test(ext))
		return (await import("@codemirror/lang-javascript")).javascript({
			jsx: ext.endsWith("x"),
			typescript: ext.includes("t"),
		});
	switch (ext) {
		case "rs":
			return (await import("@codemirror/lang-rust")).rust();
		case "py":
			return (await import("@codemirror/lang-python")).python();
		case "css":
			return (await import("@codemirror/lang-css")).css();
		case "html":
		case "vue":
		case "svelte":
			return (await import("@codemirror/lang-html")).html();
		case "json":
			return (await import("@codemirror/lang-json")).json();
		case "md":
		case "mdx":
			return (await import("@codemirror/lang-markdown")).markdown();
		default:
			return [];
	}
}
/** The indentation the file already uses. Tabs when nothing tells. */
function ownIndent(state: EditorState) {
	for (let n = 1; n <= Math.min(400, state.doc.lines); n++) {
		const lead = /^(\t| {2,8})(?=[^\s*])/.exec(state.doc.line(n).text)?.[1];
		if (lead) return lead;
	}
	return "\t";
}
export const taste = new Compartment();
/** What each person chooses in the settings. Changing it keeps the text, the caret and undo. */
export function chosenLook(state: EditorState): Extension {
	const p = prefs();
	return [
		p.lineNumbers ? [lineNumbers(), highlightActiveLineGutter()] : [],
		p.activeLine ? highlightActiveLine() : [],
		p.matches ? highlightSelectionMatches() : [],
		p.wrap ? wrapping : [],
		p.brackets ? closeBrackets() : [],
		EditorState.tabSize.of(p.tabSize),
		indentUnit.of(
			p.indent === "auto"
				? ownIndent(state)
				: p.indent === "tab"
					? "\t"
					: " ".repeat(Number(p.indent)),
		),
	];
}
const phrases = {
	Find: tr("Buscar"),
	Replace: tr("Reemplazar"),
	next: tr("Siguiente"),
	previous: tr("Anterior"),
	all: tr("Todas"),
	"match case": tr("Mayúsculas"),
	"by word": tr("Palabra completa"),
	regexp: "Regex",
	replace: tr("Reemplazar"),
	"replace all": tr("Reemplazar todas"),
	close: tr("Cerrar"),
	"$ unchanged lines": tr("$ líneas sin cambios"),
};

export const extensions = (path: string): Extension => [
	taste.of([]),
	history(),
	drawSelection(),
	indentOnInput(),
	bracketMatching(),
	search({ top: true }),
	syntaxHighlighting(colors),
	freshLines,
	docTags,
	locked.of([]),
	support.of([]),
	compare.of([]),
	EditorState.phrases.of(phrases),
	EditorView.contentAttributes.of({ "aria-label": path, spellcheck: "false" }),
	// The agent's text is not something Ctrl+Z should walk through letter by letter.
	EditorState.transactionExtender.of((tr) =>
		tr.annotation(remote)
			? { annotations: Transaction.addToHistory.of(false) }
			: null,
	),
	keymap.of([
		...closeBracketsKeymap,
		...defaultKeymap,
		...historyKeymap,
		...searchKeymap,
		indentWithTab,
	]),
	syntax.of([]),
];
