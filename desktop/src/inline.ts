import { Prec, StateEffect, StateField } from "@codemirror/state";
import {
	Decoration,
	EditorView,
	keymap,
	ViewPlugin,
	type ViewUpdate,
	WidgetType,
} from "@codemirror/view";
import { tr } from "./i18n";
import { ipc } from "./ipc";
import { current } from "./prefs";
import { get, here, say } from "./store";

const offer = StateEffect.define<string>();
const ghost = StateField.define<string>({
	create: () => "",
	update(text, tr) {
		for (const e of tr.effects) if (e.is(offer)) return e.value;
		if (tr.state.readOnly) return "";
		if (tr.docChanged && text && tr.isUserEvent("input.type")) {
			const from = tr.startState.selection.main.head;
			const to = tr.state.selection.main.head;
			const add = to > from ? tr.state.sliceDoc(from, to) : "";
			if (add && text.startsWith(add)) return text.slice(add.length);
		}
		return tr.docChanged || tr.selection ? "" : text;
	},
	provide: (field) =>
		EditorView.decorations.compute([field, "selection"], (state) => {
			const text = state.field(field);
			return text && state.selection.main.empty
				? Decoration.set([
						Decoration.widget({ side: 1, widget: new Hint(text) }).range(
							state.selection.main.head,
						),
					])
				: Decoration.none;
		}),
});
class Hint extends WidgetType {
	constructor(readonly text: string) {
		super();
	}
	eq(other: Hint) {
		return this.text === other.text;
	}
	toDOM() {
		const span = document.createElement("span");
		span.className = "cm-inline-hint";
		span.textContent = this.text;
		span.ariaHidden = "true";
		return span;
	}
}
function accept(view: EditorView, partial = false) {
	const text = view.state.field(ghost, false);
	if (!text || view.state.readOnly) return false;
	const add = partial
		? (/^\s*(?:[\p{L}\p{N}_$]+|[^\p{L}\p{N}_$\s]+)/u.exec(text)?.[0] ?? text)
		: text;
	const at = view.state.selection.main.head;
	view.dispatch({
		changes: { from: at, insert: add },
		selection: { anchor: at + add.length },
		userEvent: "input.complete",
		effects: offer.of(text.slice(add.length)),
		scrollIntoView: true,
	});
	return true;
}
export const inline = [
	ghost,
	Prec.highest(
		keymap.of([
			{ key: "Tab", run: (v) => accept(v) },
			{ key: "Ctrl-ArrowRight", run: (v) => accept(v, true) },
			{
				key: "Escape",
				run: (v) => {
					if (!v.state.field(ghost)) return false;
					v.dispatch({ effects: offer.of("") });
					return true;
				},
			},
		]),
	),
	ViewPlugin.fromClass(
		class {
			timer = 0;
			revision = 0;
			update(update: ViewUpdate) {
				if (
					!(
						update.docChanged ||
						update.selectionSet ||
						update.focusChanged ||
						update.state.readOnly !== update.startState.readOnly
					)
				)
					return;
				clearTimeout(this.timer);
				const tag = ++this.revision;
				const { state, view } = update,
					at = state.selection.main.head;
				if (
					!current().ghost ||
					!view.hasFocus ||
					!state.selection.main.empty ||
					state.selection.ranges.length !== 1 ||
					state.readOnly ||
					state.field(ghost) ||
					state.doc.length > 300000 ||
					!update.transactions.some((t) => t.isUserEvent("input.type"))
				)
					return;
				this.timer = window.setTimeout(() => {
					if (tag !== this.revision || view.composing) return;
					void here((epoch) =>
						ipc.localCompletion(epoch, state.doc.toString(), at),
					)
						.then((text) => {
							if (
								tag !== this.revision ||
								!text ||
								!view.hasFocus ||
								view.state.readOnly ||
								view.state.doc !== state.doc ||
								view.state.field(ghost)
							)
								return;
							view.dispatch({ effects: offer.of(text) });
						})
						.catch(say);
				}, current().ghostDelay);
			}
			destroy() {
				this.revision++;
				clearTimeout(this.timer);
			}
		},
	),
];

export async function requestCompletion(view: EditorView, path: string) {
	const state = view.state;
	if (state.readOnly || !state.selection.main.empty) return;
	const at = state.selection.main.head;
	const before = state.sliceDoc(Math.max(0, at - 3800), at),
		after = state.sliceDoc(at, at + 900);
	const text = await here((epoch) =>
		ipc.lumaCompletion(epoch, path, before, after),
	);
	if (
		!view.dom.isConnected ||
		state.doc !== view.state.doc ||
		!view.state.selection.eq(state.selection) ||
		view.state.readOnly ||
		get().active !== path
	)
		return;
	if (!text) return say(tr("No llegó una sugerencia para esta posición."));
	view.dispatch({ effects: offer.of(text) });
	view.focus();
}
