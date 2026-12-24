import { ChangeSet, EditorState, Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { extensions, fresh, remote } from "./language";

/** The single stretch where two texts differ: from, and where it ends in each one. */
export function differ(a: string, b: string) {
	const max = Math.min(a.length, b.length);
	let from = 0;
	while (from < max && a.charCodeAt(from) === b.charCodeAt(from)) from++;
	let end = 0;
	while (
		end < max - from &&
		a.charCodeAt(a.length - 1 - end) === b.charCodeAt(b.length - 1 - end)
	)
		end++;
	return { from, old: a.length - end, to: b.length - end };
}

/** Editor states by path. They live outside React so switching tabs keeps undo and scroll. */
class Buffers {
	private states = new Map<string, EditorState>();
	private bases = new Map<string, Text>();
	private view: EditorView | null = null;
	private shown: string | null = null;

	attach(view: EditorView | null, path: string | null) {
		this.view = view;
		this.shown = path;
	}
	sync(path: string, state: EditorState) {
		if (this.states.has(path)) this.states.set(path, state);
	}
	state = (path: string) => this.states.get(path);
	open(path: string, text: string) {
		const doc = Text.of(text.split("\n"));
		this.bases.set(path, doc);
		this.states.set(
			path,
			EditorState.create({ doc, extensions: extensions(path) }),
		);
	}
	move(old: string, path: string) {
		const state = this.states.get(old),
			base = this.bases.get(old);
		if (!state || !base) return;
		this.close(old);
		this.states.set(path, state);
		this.bases.set(path, base);
	}
	close(path: string) {
		this.states.delete(path);
		this.bases.delete(path);
	}
	clear() {
		this.states.clear();
		this.bases.clear();
	}
	text = (path: string) => this.states.get(path)?.doc.toString() ?? "";
	base = (path: string) => this.bases.get(path)?.toString() ?? "";
	dirty(path: string) {
		const [a, b] = [this.states.get(path)?.doc, this.bases.get(path)];
		return !!a && !!b && !a.eq(b);
	}
	saved(path: string, text: string) {
		this.bases.set(path, Text.of(text.split("\n")));
	}
	/** Cleans the text before saving, as one more step that can be undone. */
	tidy(path: string, trim: boolean, last: boolean) {
		const state = this.states.get(path);
		if (!state) return;
		const { doc } = state;
		const changes: { from: number; to?: number; insert?: string }[] = [];
		if (trim)
			for (let n = 1; n <= doc.lines; n++) {
				const line = doc.line(n);
				const kept = line.text.trimEnd().length;
				if (kept < line.length)
					changes.push({ from: line.from + kept, to: line.to });
			}
		if (last && doc.length && doc.line(doc.lines).text.trim())
			changes.push({ from: doc.length, insert: "\n" });
		if (!changes.length) return;
		const view = this.shown === path ? this.view : null;
		if (view) view.dispatch({ changes });
		else this.states.set(path, state.update({ changes }).state);
	}
	/** Shows text that came from outside. Everything that differs from the saved version is marked. */
	show(path: string, text: string, writing: boolean) {
		const state = this.states.get(path);
		if (!state) return;
		const old = state.doc.toString();
		const edit = differ(old, text);
		const mark = differ(this.base(path), text);
		const spec = {
			changes: ChangeSet.of(
				{
					from: edit.from,
					to: edit.old,
					insert: text.slice(edit.from, edit.to),
				},
				old.length,
			),
			effects: fresh.of({ from: mark.from, to: mark.to, writing }),
			annotations: remote.of(true),
		};
		const view = this.shown === path ? this.view : null;
		if (view) {
			view.dispatch(spec);
			if (mark.to > mark.from) this.scroll(writing ? mark.to : mark.from);
		} else this.states.set(path, state.update(spec).state);
	}
	/** The file as it is on disk now. */
	replace(path: string, text: string) {
		this.show(path, text, false);
		this.saved(path, text);
	}
	private scroll(at: number) {
		const view = this.view;
		if (!view) return;
		const box = view.scrollDOM.getBoundingClientRect();
		const block = view.lineBlockAt(at);
		const { scrollTop } = view.scrollDOM;
		// A long line takes several rows: its last one has to stay in sight.
		if (block.bottom - scrollTop > box.height * 0.75 || block.top < scrollTop)
			view.scrollDOM.scrollTop = Math.max(0, block.bottom - box.height * 0.63);
	}
}
export const buffers = new Buffers();
