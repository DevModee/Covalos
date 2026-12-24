import { Prec, StateEffect, StateField } from "@codemirror/state";
import {
	type EditorView,
	keymap,
	showTooltip,
	type Tooltip,
} from "@codemirror/view";
import { tr, trx } from "./i18n";
import { languageOf } from "./language";
import { current } from "./prefs";
import { ask, point } from "./store";

const taken = StateEffect.define();
function take(view: EditorView, path: string) {
	const { state } = view;
	const { from, to, empty } = state.selection.main;
	const first = state.doc.lineAt(from);
	// Without a selection the line of the cursor is what the person means.
	const text = empty
		? first.text
		: state.sliceDoc(from, to).replace(/\n+$/, "");
	if (!text.trim()) return false;
	// A selection that stops before the first letter of a line does not include it.
	const end = to > first.to && state.doc.lineAt(to).from === to ? to - 1 : to;
	const last = empty ? first : state.doc.lineAt(end);
	ask({
		label: `${path}, ${first.number === last.number ? trx`línea ${first.number}` : trx`líneas ${first.number} a ${last.number}`}`,
		lang: languageOf(path).toLowerCase().replace(/\s+/g, ""),
		text,
	});
	view.dispatch({ effects: taken.of(null) });
	return true;
}

/** Offers to take the selected code to Luma, after the end of its first line. */
export const selection = (path: string) => {
	const tip = (pos: number): Tooltip => ({
		pos,
		above: true,
		strictSide: false,
		arrow: false,
		create(view) {
			const dom = document.createElement("div");
			dom.className = "ask-luma";
			const button = document.createElement("button");
			button.type = "button";
			button.textContent = tr("Pedir a Luma");
			const key = document.createElement("kbd");
			key.textContent = "Ctrl L";
			button.append(key);
			// Keep the selection while pressing.
			button.onmousedown = (e) => e.preventDefault();
			button.onclick = () => take(view, path);
			dom.append(button);
			// Down to the row of the selection, so no other line is covered.
			return {
				dom,
				offset: { x: 14, y: -25 },
				mount: () => point(true),
				destroy: () => point(false),
			};
		},
	});
	return [
		StateField.define<Tooltip | null>({
			create: () => null,
			update(value, tr) {
				const range = tr.state.selection.main;
				if (range.empty || tr.docChanged || tr.effects.some((e) => e.is(taken)))
					return null;
				if (!tr.selection) return value;
				// Only a selection made by hand asks for help. Search results also select.
				return current().askLuma &&
					tr.isUserEvent("select") &&
					tr.state.sliceDoc(range.from, range.to).trim().length > 1
					? tip(tr.state.doc.lineAt(range.from).to)
					: null;
			},
			provide: (f) => showTooltip.from(f),
		}),
		Prec.high(keymap.of([{ key: "Mod-l", run: (v) => take(v, path) }])),
	];
};
