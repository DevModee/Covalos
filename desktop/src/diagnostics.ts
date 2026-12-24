import { ensureSyntaxTree, language } from "@codemirror/language";
import { type Extension, StateEffect, StateField } from "@codemirror/state";
import {
	Decoration,
	type DecorationSet,
	EditorView,
	ViewPlugin,
	type ViewUpdate,
} from "@codemirror/view";
import { tr } from "./i18n";

export type Issue = {
	from: number;
	to: number;
	line: number;
	column: number;
	message: string;
};

const setIssues = StateEffect.define<Issue[]>();
const marks = StateField.define<DecorationSet>({
	create: () => Decoration.none,
	update(value, transaction) {
		value = value.map(transaction.changes);
		for (const effect of transaction.effects) {
			if (effect.is(setIssues)) {
				value = Decoration.set(
					effect.value
						.filter((issue) => issue.to > issue.from)
						.map((issue) =>
							Decoration.mark({
								class: "cm-diagnostic-error",
								attributes: { title: issue.message },
							}).range(issue.from, issue.to),
						),
					true,
				);
			}
		}
		return value;
	},
	provide: (field) => EditorView.decorations.from(field),
});

export function diagnostics(
	path: string,
	report: (issues: Issue[]) => void,
): Extension {
	const extension = path.split(".").pop()?.toLowerCase() ?? "";
	const json = extension === "json";
	const javascript = /^[cm]?[jt]sx?$/.test(extension);
	return [
		marks,
		ViewPlugin.fromClass(
			class {
				private timer: ReturnType<typeof setTimeout> | undefined;
				constructor(private view: EditorView) {
					this.schedule();
				}
				update(update: ViewUpdate) {
					if (
						update.docChanged ||
						update.startState.facet(language) !==
							update.state.facet(language) ||
						update.startState.readOnly !== update.state.readOnly
					)
						this.schedule();
				}
				private schedule() {
					clearTimeout(this.timer);
					this.timer = setTimeout(() => this.check(), 250);
				}
				private check() {
					const state = this.view.state;
					const issues: Issue[] = [];
					const add = (position: number, end: number, message: string) => {
						const length = state.doc.length;
						const at = Math.max(0, Math.min(position, length));
						const line = state.doc.lineAt(at);
						let from = at === length && at > 0 ? at - 1 : at;
						while (from > 0 && state.sliceDoc(from, from + 1) === "\n") from--;
						const to = Math.min(length, Math.max(end, from + 1));
						issues.push({
							from,
							to,
							line: line.number,
							column: at - line.from + 1,
							message,
						});
					};
					if (!state.readOnly && json) {
						try {
							JSON.parse(state.doc.toString());
						} catch (error) {
							const message =
								error instanceof Error ? error.message : tr("JSON inválido");
							const match = /position (\d+)/i.exec(message);
							const coordinates = /line (\d+) column (\d+)/i.exec(message);
							let at = match ? Number(match[1]) : state.doc.length;
							if (!match && !coordinates) {
								// V8 doesn't include a position on all JSON errors.
								let first: number | undefined;
								ensureSyntaxTree(state, state.doc.length, 25)?.iterate({
									enter(node) {
										if (first !== undefined) return false;
										if (node.type.isError) first = node.from;
									},
								});
								at = first ?? at;
							}
							if (!match && coordinates) {
								const number = Math.max(
									1,
									Math.min(state.doc.lines, Number(coordinates[1])),
								);
								const line = state.doc.line(number);
								at = Math.min(line.to, line.from + Number(coordinates[2]) - 1);
							}
							add(
								at,
								at + 1,
								tr("JSON inválido. Revisá la sintaxis en esta posición."),
							);
						}
					} else if (!state.readOnly && javascript && state.facet(language)) {
						const tree = ensureSyntaxTree(state, state.doc.length, 100);
						// Not read in time: what was known stays, and it tries again. No answer is not «no errors».
						if (!tree) return this.schedule();
						tree.iterate({
							enter(node) {
								if (node.type.isError)
									add(node.from, node.to, tr("Error de sintaxis"));
							},
						});
					}
					this.view.dispatch({ effects: setIssues.of(issues) });
					report(issues);
				}
				destroy() {
					clearTimeout(this.timer);
				}
			},
		),
	];
}
