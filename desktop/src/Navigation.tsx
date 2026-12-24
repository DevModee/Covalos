import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { type EditorState, Prec } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { ChevronRight, ListTree, Search, Sparkles, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { diagnostics } from "./diagnostics";
import { tr } from "./i18n";
import { inline, requestCompletion } from "./inline";
import { current } from "./prefs";
import { selection } from "./selection";
import { projectSearch, reportIssues, say } from "./store";
import "./styles/navigation.css";

export { support } from "./language";

type SymbolInfo = {
	name: string;
	at: number;
	line: number;
	end: number;
	start: number;
};
const containers =
	/^(FunctionDeclaration|FunctionDefinition|MethodDeclaration|ClassDeclaration|ClassDefinition|InterfaceDeclaration|TypeAliasDeclaration|TypeDefinition|EnumDeclaration|FunctionItem|StructItem|EnumItem|TraitItem|ImplItem|MethodDefinition|FunctionSignature|VariableDeclaration|LetDeclaration|LexicalDeclaration|AssignmentExpression|ATXHeading[1-6])$/;
const names =
	/^(VariableDefinition|TypeDefinition|PropertyDefinition|Identifier|TypeIdentifier|PropertyName|FieldIdentifier|VariableName|TypeName|Self|String)$/;
export function symbols(state: EditorState): SymbolInfo[] {
	const items: SymbolInfo[] = [];
	if (state.doc.length > 450000) return items;
	const tree =
		ensureSyntaxTree(state, state.doc.length, 24) ?? syntaxTree(state);
	tree.iterate({
		enter: (node) => {
			if (items.length >= 800 || node.type.isError) return false;
			if (!containers.test(node.name)) return;
			if (node.name === "TypeDefinition" && !node.node.firstChild) return;
			let name = node.node.firstChild;
			while (name && !names.test(name.name)) name = name.nextSibling;
			const isHeading = node.name.startsWith("ATXHeading");
			if (isHeading || name) {
				const at = name?.from ?? node.from;
				const value = state
					.sliceDoc(at, Math.min(name?.to ?? node.to, at + 128))
					.replace(/^#+\s*/, "");
				if (value)
					items.push({
						name: value,
						at,
						start: node.from,
						line: state.doc.lineAt(at).number,
						end: node.to,
					});
			}
		},
	});
	return items;
}
function lookupAt(v: EditorView, at: number) {
	const range = v.state.wordAt(at);
	if (!range) return false;
	projectSearch(v.state.sliceDoc(range.from, range.to), true);
	return true;
}
type Action = "line" | "symbols" | "completion";
export function editorSupport(path: string, open: (a: Action) => void) {
	return [
		inline,
		selection(path),
		current().lint
			? diagnostics(path, (issues) => reportIssues(path, issues))
			: [],
		Prec.highest(
			keymap.of([
				{
					key: "Mod-g",
					run: () => {
						open("line");
						return true;
					},
				},
				{
					key: "Mod-Shift-o",
					run: () => {
						open("symbols");
						return true;
					},
				},
				{ key: "F12", run: (v) => lookupAt(v, v.state.selection.main.head) },
			]),
		),
		EditorView.domEventHandlers({
			keydown(e, v) {
				if (
					e.altKey &&
					!e.ctrlKey &&
					!e.metaKey &&
					(e.code === "Backslash" || e.key === "\\")
				) {
					e.preventDefault();
					if (!v.state.readOnly && v.state.selection.main.empty)
						open("completion");
					else
						say(tr("Para completar, poné el cursor en una posición editable."));
					return true;
				}
				return false;
			},
			mousedown(e, v) {
				if (!(e.ctrlKey || e.metaKey) || e.button !== 0) return false;
				const pos = v.posAtCoords(e);
				if (pos === null || !lookupAt(v, pos)) return false;
				e.preventDefault();
				return true;
			},
		}),
	];
}
function currentSymbol(state: EditorState) {
	const at = state.selection.main.head;
	const node = syntaxTree(state).resolveInner(at, -1);
	let fallback = "";
	for (let item: typeof node | null = node; item; item = item.parent) {
		if (!containers.test(item.name) || !item.firstChild) continue;
		for (
			let name: typeof item.firstChild | null = item.firstChild;
			name;
			name = name.nextSibling
		)
			if (names.test(name.name)) {
				const label = state.sliceDoc(
					name.from,
					Math.min(name.to, name.from + 100),
				);
				if (/^(Variable|Let|Lexical|Assignment)/.test(item.name)) {
					fallback ||= label;
					break;
				}
				return label;
			}
	}
	return fallback;
}
export function position(state: EditorState) {
	const head = state.selection.main.head,
		line = state.doc.lineAt(head);
	return {
		line: line.number,
		column: head - line.from + 1,
		symbol: currentSymbol(state),
	};
}
export function Breadcrumb({
	path,
	location,
	open,
	busy,
}: {
	path: string;
	location: ReturnType<typeof position>;
	open: (a: Action) => void;
	busy: boolean;
}) {
	return (
		<div className="crumb">
			<button
				type="button"
				title={tr("Esquema del archivo (Ctrl+Mayús+O)")}
				aria-label={tr("Esquema del archivo")}
				onClick={() => open("symbols")}
			>
				<ListTree />
				<span className="clip">{path.replaceAll("/", " › ")}</span>
				{location.symbol && (
					<>
						<ChevronRight />
						<strong className="clip">{location.symbol}</strong>
					</>
				)}
			</button>
			<button
				type="button"
				title={tr("Pedir sugerencia de Luma (Alt + barra inversa)")}
				aria-label={tr("Sugerencia de Luma")}
				disabled={busy}
				onClick={() => open("completion")}
			>
				<Sparkles />
				{busy && <small>{tr("Consultando…")}</small>}
			</button>
		</div>
	);
}
export function Navigator({
	view,
	path,
	mode,
	close,
	busy,
}: {
	view: EditorView;
	path: string;
	mode: Action;
	close: () => void;
	busy: (b: boolean) => void;
}) {
	const dialog = useRef<HTMLDialogElement>(null);
	const [query, change] = useState("");
	const [index, select] = useState(0);
	const [items] = useState(() =>
		mode === "symbols" ? symbols(view.state) : [],
	);
	const filtered = items.filter((item) =>
		item.name.toLowerCase().includes(query.toLowerCase()),
	);
	const wantLine = mode === "line",
		ai = mode === "completion";
	const line = Number(query.split(":")[0]);
	const col = Number(query.split(":")[1] ?? 1);
	const valid =
		/^\d+(:\d+)?$/.test(query) &&
		line > 0 &&
		line <= view.state.doc.lines &&
		col > 0;
	// The browser reports a close later. Waiting for it would also shut a dialog
	// opened by the next shortcut.
	function finish() {
		dialog.current?.close();
		close();
		view.focus();
	}
	function go(n = index) {
		const item = filtered[n];
		if ((wantLine && !valid) || (!wantLine && !item)) return;
		const at = wantLine
			? Math.min(
					view.state.doc.line(line).to,
					view.state.doc.line(line).from + col - 1,
				)
			: item.at;
		view.dispatch({
			selection: { anchor: at },
			effects: EditorView.scrollIntoView(at, { y: "center" }),
		});
		finish();
	}
	useEffect(() => {
		dialog.current?.showModal();
		// The browser would pick the close button, which comes first.
		dialog.current
			?.querySelector<HTMLElement>("input, .button.primary")
			?.focus();
	}, []);
	useEffect(() => {
		dialog.current
			?.querySelector("[aria-current=true]")
			?.scrollIntoView({ block: "nearest" });
	}, [index]);
	const title = ai
		? tr("Sugerencia de Luma")
		: wantLine
			? tr("Ir a la línea")
			: tr("Símbolos del archivo");
	return (
		<dialog
			ref={dialog}
			aria-label={title}
			className="action-dialog navigator"
			onClose={finish}
		>
			<div className="dialog-title">
				<h2>{title}</h2>
				<button
					type="button"
					aria-label={tr("Cerrar")}
					className="icon"
					onClick={finish}
				>
					<X />
				</button>
			</div>
			{ai ? (
				<>
					<p>
						{tr(
							"Enviar hasta 4700 caracteres alrededor del cursor a Claude Code con Haiku. Usa tu cuenta, sin herramientas ni sesión guardada.",
						)}
					</p>
					<div className="dialog-buttons">
						<button type="button" className="button" onClick={finish}>
							{tr("Cancelar")}
						</button>
						<button
							type="button"
							className="button primary"
							onClick={() => {
								finish();
								busy(true);
								void requestCompletion(view, path)
									.catch(say)
									.finally(() => busy(false));
							}}
						>
							{tr("Pedir sugerencia")}
						</button>
					</div>
				</>
			) : (
				<>
					<label className="nav-field">
						<Search />
						<input
							aria-label={title}
							placeholder={
								wantLine
									? tr("Línea o línea:columna")
									: tr("Filtrar por nombre")
							}
							value={query}
							onChange={(e) => {
								change(e.target.value);
								select(0);
							}}
							onKeyDown={(e) => {
								if (e.key === "Enter") {
									e.preventDefault();
									go();
								} else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
									e.preventDefault();
									select(
										Math.min(
											Math.max(filtered.length - 1, 0),
											Math.max(0, index + (e.key === "ArrowUp" ? -1 : 1)),
										),
									);
								}
							}}
						/>
					</label>
					{wantLine ? (
						<div className="dialog-buttons">
							<small>
								{tr("De 1 a")} {view.state.doc.lines}
							</small>
							<button
								type="button"
								className="button primary"
								disabled={!valid}
								onClick={() => go()}
							>
								{tr("Ir")}
							</button>
						</div>
					) : (
						<div className="symbol-list">
							{filtered.map((s, i) => (
								<button
									type="button"
									aria-current={index === i}
									key={s.at}
									onClick={() => go(i)}
								>
									<code>{s.name}</code>
									<small>
										{tr("Lín.")} {s.line}
									</small>
								</button>
							))}
							{!filtered.length && (
								<p className="meta">
									{tr("No encontré símbolos en este archivo.")}
								</p>
							)}
						</div>
					)}
				</>
			)}
		</dialog>
	);
}
