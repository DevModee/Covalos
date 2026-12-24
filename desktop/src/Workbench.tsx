import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import {
	ChevronRight,
	CircleAlert,
	Files as Files2,
	FolderTree,
	GitCompare,
	GitPullRequest,
	RefreshCw,
	Save,
	Search,
	TriangleAlert,
	X,
} from "lucide-react";
import { lazy, memo, Suspense, useEffect, useRef, useState } from "react";
import { buffers } from "./buffers";
import { age, useBoard } from "./checks";
import { FileIcon } from "./FileIcon";
import { tr, trx } from "./i18n";
import { type Entry, ipc } from "./ipc";
import { comboOf } from "./keys";
import {
	chosenLook,
	compare,
	language,
	languageOf,
	locked,
	remote,
	syntax,
	taste,
} from "./language";
import {
	Breadcrumb,
	editorSupport,
	Navigator,
	position,
	support,
} from "./Navigation";
import { Splitter } from "./Splitter";
import {
	autosave,
	closeFile,
	edited,
	get,
	hideChange,
	loadChanges,
	markTyping,
	navigate,
	navigated,
	openFile,
	projectSearch,
	reportIssues,
	resolveConflict,
	rest,
	saveFile,
	say,
	setPrefs,
	setSide,
	showChange,
	showChanges,
	showProblems,
	type Tab,
	useStore,
} from "./store";
import { TreeActions, TreeProvider } from "./TreeActions";
import { signals } from "./workspace/signals";

const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const Console = lazy(() => import("./TerminalPanel"));
const ProjectSearch = lazy(() => import("./ProjectSearch"));
const Web = lazy(() => import("./Web"));
const ProjectMap = lazy(() => import("./ProjectMap"));
const Problems = lazy(() => import("./Problems"));

export function Workbench() {
	const side = useStore((s) => s.side);
	const count = useStore((s) => s.changes?.items.length ?? 0);
	const epoch = useStore((s) => s.view?.epoch);
	const bench = useRef<HTMLElement>(null);
	const [narrow, setNarrow] = useState(false);
	const auto = useStore(
		(s) => s.autoFold && s.mode === "ade" && !!s.active && s.side === "files",
	);
	useEffect(() => {
		if (!bench.current) return;
		const observer = new ResizeObserver(([entry]) =>
			setNarrow(entry.contentRect.width < 732),
		);
		observer.observe(bench.current);
		return () => observer.disconnect();
	}, []);
	const zen = useStore((s) => s.zen && !!s.active);
	const page = useStore((s) => s.web === "open" || s.map);
	const tree =
		useStore((s) => s.prefs.tree) && !zen && !((auto || page) && narrow);
	return (
		<section
			ref={bench}
			className="bench"
			aria-label={tr("Código")}
			data-tree={tree}
			data-stage="bench"
		>
			<aside>
				<div
					className="tabs"
					role="tablist"
					aria-label={tr("Panel del proyecto")}
				>
					<button
						type="button"
						role="tab"
						aria-selected={side === "files"}
						aria-label={tr("Archivos")}
						title={tr("Archivos del proyecto")}
						onClick={() => setSide("files")}
					>
						<Files2 />
						<span>{tr("Archivos")}</span>
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={side === "search"}
						aria-label={tr("Buscar en el proyecto")}
						title={tr("Buscar en el proyecto (Ctrl+Mayús+F)")}
						onClick={() => projectSearch()}
					>
						<Search />
						<span>{tr("Buscar")}</span>
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={side === "changes"}
						aria-label={trx`Cambios${count ? ` ${count}` : ""}`}
						title={tr("Cambios desde el último commit")}
						onClick={() => setSide("changes")}
					>
						<GitCompare />
						<span>{tr("Cambios")}</span>
						{count > 0 && <b>{count > 99 ? "99+" : count}</b>}
					</button>
					<ProblemsTab selected={side === "problems"} />
				</div>
				{side === "files" ? (
					<TreeProvider key={epoch}>
						<div className="tree">
							<div className="tree-tools">
								<small className="clip">{get().view?.workspace.name}</small>
								<TreeActions />
							</div>
							<Folder dir="" depth={0} />
						</div>
					</TreeProvider>
				) : side === "search" ? (
					<Suspense
						fallback={<p className="meta">{tr("Preparando búsqueda…")}</p>}
					>
						<ProjectSearch key={epoch} />
					</Suspense>
				) : side === "problems" ? (
					<Suspense
						fallback={<p className="meta empty">{tr("Preparando…")}</p>}
					>
						<Problems key={epoch} />
					</Suspense>
				) : (
					<ChangeList />
				)}
			</aside>
			<Splitter panel="tree" />
			<Files tree={tree} />
		</section>
	);
}

/** The number of errors known so far, whatever found them. */
function ProblemsTab({ selected }: { selected: boolean }) {
	const board = useBoard();
	const tree = useStore((s) => s.tree);
	const syntax = useStore((s) =>
		s.tabs.reduce((n, t) => n + (t.issues?.length ?? 0) + +t.conflict, 0),
	);
	useEffect(age, [tree]);
	const known = [
		...(board.overview?.issues ?? []),
		...board.run,
		...Object.values(board.results).flatMap((r) => r.report?.issues ?? []),
	];
	const errors = syntax + known.filter((p) => !p.warning).length;
	return (
		<button
			type="button"
			role="tab"
			aria-selected={selected}
			aria-label={trx`Problemas del proyecto${errors ? `, ${errors}` : ""}`}
			title={trx`Problemas del proyecto (${comboOf("problems")})`}
			data-alert={errors > 0}
			onClick={showProblems}
		>
			<CircleAlert />
			<span>{tr("Problemas")}</span>
			{errors > 0 && <b>{errors > 99 ? "99+" : errors}</b>}
		</button>
	);
}

const Folder = memo(function Folder({
	dir,
	depth,
}: {
	dir: string;
	depth: number;
}) {
	const tick = useStore((s) => s.tree);
	const active = useStore((s) => s.active);
	const [entries, setEntries] = useState<Entry[] | null>(null);
	const [error, setError] = useState("");
	const [open, setOpen] = useState<Record<string, boolean>>({});
	useEffect(() => {
		let live = true;
		const epoch = get().view?.epoch;
		if (epoch === undefined) return;
		ipc.list(epoch, dir).then(
			(e) => {
				if (!live) return;
				setEntries(e);
				setError("");
			},
			(e) => live && e !== "stale" && setError(String(e)),
		);
		return () => {
			live = false;
		};
	}, [dir, tick]);
	if (error)
		return (
			<p className="meta empty" role="alert">
				{error}
			</p>
		);
	if (entries?.length === 0)
		return (
			<p className="meta empty" style={{ paddingLeft: 14 + depth * 14 }}>
				{tr("Carpeta vacía")}
			</p>
		);
	// The folders that lead to the active file start open.
	const shown = (path: string) =>
		open[path] ?? active?.startsWith(`${path}/`) ?? false;
	return (
		<ul>
			{entries?.map((e) => (
				<li key={e.path}>
					<div className="entry-row">
						<button
							type="button"
							className="entry"
							onContextMenu={(ev) => {
								ev.preventDefault();
								ev.currentTarget.parentElement
									?.querySelector<HTMLButtonElement>(".tree-more")
									?.click();
							}}
							style={{ paddingLeft: 8 + depth * 13 }}
							aria-expanded={e.dir ? shown(e.path) : undefined}
							aria-current={e.path === active}
							onClick={() =>
								e.dir
									? setOpen({ ...open, [e.path]: !shown(e.path) })
									: void openFile(e.path)
							}
						>
							{e.dir ? <ChevronRight /> : <i className="no-chevron" />}
							<FileIcon
								name={e.name}
								dir={e.dir}
								open={e.dir && shown(e.path)}
							/>
							<span className="clip">{e.name}</span>
						</button>
						<TreeActions entry={e} />
					</div>
					{e.dir && shown(e.path) && <Folder dir={e.path} depth={depth + 1} />}
				</li>
			))}
		</ul>
	);
});

const kinds = {
	new: tr("Nuevo"),
	edited: tr("Editado"),
	deleted: tr("Borrado"),
	conflict: tr("En conflicto"),
};
function ChangeList() {
	const changes = useStore((s) => s.changes);
	const error = useStore((s) => s.changesError);
	const active = useStore((s) => s.active);
	if (error)
		return (
			<div className="empty" role="alert">
				<p>{error}</p>
				<button
					type="button"
					className="button"
					onClick={() => void loadChanges()}
				>
					<RefreshCw />
					{tr("Reintentar")}
				</button>
			</div>
		);
	if (!changes) return <p className="meta empty">{tr("Consultando Git.")}</p>;
	if (!changes.branch)
		return (
			<p className="meta empty">
				{tr(
					"Esta carpeta no usa Git. Inicializá un repositorio para comparar cambios.",
				)}
			</p>
		);
	if (!changes.items.length)
		return (
			<p className="meta empty">
				{tr("No hay cambios desde el último commit.")}
			</p>
		);
	return (
		<ul className="tree">
			{changes.items.map((c) => (
				<li key={c.path}>
					<button
						type="button"
						className="entry change"
						aria-current={c.path === active}
						title={c.path}
						onClick={() => void showChange(c.path)}
					>
						<FileIcon name={nameOf(c.path)} />
						<span className="name" data-kind={c.kind}>
							{nameOf(c.path)}
						</span>
						<small className="clip where">
							{c.path.slice(0, Math.max(0, c.path.lastIndexOf("/")))}
						</small>
						<small className="count" data-kind={c.kind}>
							{c.kind === "edited" && c.added !== null ? (
								<>
									<ins>+{c.added}</ins> <del>−{c.removed}</del>
								</>
							) : (
								kinds[c.kind]
							)}
						</small>
					</button>
				</li>
			))}
		</ul>
	);
}

function Files({ tree }: { tree: boolean }) {
	const terminal = useStore((s) => s.terminal);
	const epoch = useStore((s) => s.view?.epoch);
	const tabs = useStore((s) => s.tabs);
	const active = useStore((s) => s.active);
	const writing = useStore((s) => s.live?.path);
	const tab = tabs.find((t) => t.path === active);
	const web = useStore((s) => s.web);
	const map = useStore((s) => s.map);
	return (
		<div className="files" data-web={web === "open" || map}>
			{map && epoch && (
				<Suspense fallback={null}>
					<div className="web-slot">
						<ProjectMap key={epoch} epoch={epoch} />
					</div>
				</Suspense>
			)}
			{web !== "closed" && epoch && (
				<Suspense fallback={null}>
					<div className="web-slot" hidden={web !== "open"}>
						<Web key={epoch} />
					</div>
				</Suspense>
			)}
			{tabs.length > 0 && (
				<div className="head">
					<button
						type="button"
						className="icon"
						aria-label={tr("Panel de archivos")}
						aria-pressed={tree}
						title={tree ? tr("Ocultar archivos") : tr("Mostrar archivos")}
						onClick={() => setPrefs({ tree: !tree })}
					>
						<FolderTree />
					</button>
					{!tree && (
						<button
							type="button"
							aria-label={tr("Mostrar cambios")}
							title={tr("Mostrar cambios")}
							className="icon"
							onClick={showChanges}
						>
							<GitPullRequest />
						</button>
					)}
					<div
						className="strip"
						role="tablist"
						aria-label={tr("Archivos abiertos")}
					>
						{tabs.map((t) => (
							<div key={t.path} className="tab" data-active={t.path === active}>
								<button
									type="button"
									role="tab"
									aria-selected={t.path === active}
									title={t.path}
									onClick={() => void openFile(t.path)}
								>
									{(t.dirty || t.path === writing) && (
										<i
											className="dot"
											data-status={t.path === writing ? "running" : "dirty"}
										/>
									)}
									<FileIcon name={nameOf(t.path)} />
									<span className="clip">{nameOf(t.path)}</span>
									{!!t.issues?.length && (
										<span className="issue-count" title={t.issues[0].message}>
											{t.issues.length}
										</span>
									)}
									{t.dirty && <span className="sr">{tr("sin guardar")}</span>}
								</button>
								<button
									type="button"
									className="icon"
									aria-label={trx`Cerrar ${nameOf(t.path)}`}
									onClick={() => closeFile(t.path)}
								>
									<X />
								</button>
							</div>
						))}
					</div>
					{tab && <Tools tab={tab} />}
				</div>
			)}
			{tab ? (
				<Editor key={tab.path} tab={tab} />
			) : terminal !== "open" ? (
				<div className="blank">
					<p>
						{tr("Elegí un archivo o dejá que Luma abra el que está editando.")}
					</p>
				</div>
			) : null}
			{epoch && terminal !== "closed" && (
				<Suspense fallback={null}>
					<Console
						key={epoch}
						epoch={epoch}
						visible={terminal === "open"}
						full={!tab && web !== "open" && !map}
					/>
				</Suspense>
			)}
		</div>
	);
}

function Tools({ tab }: { tab: Tab }) {
	const { path, base } = tab;
	return (
		<div className="tools">
			{base === null ? (
				<button
					type="button"
					className="icon"
					aria-label={tr("Comparar con el último commit")}
					title={tr("Comparar con el último commit")}
					onClick={() => void showChange(path)}
				>
					<GitCompare />
				</button>
			) : (
				<button
					type="button"
					className="icon"
					aria-pressed="true"
					aria-label={tr("Dejar de comparar")}
					title={tr("Dejar de comparar")}
					onClick={() => hideChange(path)}
				>
					<GitCompare />
				</button>
			)}
			<button
				type="button"
				className="icon"
				aria-label={tr("Guardar")}
				title={tr("Guardar (Ctrl+S)")}
				disabled={!tab.dirty || tab.conflict}
				onClick={() => void saveFile(path)}
			>
				<Save />
			</button>
		</div>
	);
}

function Editor({ tab }: { tab: Tab }) {
	const { path, base, readOnly } = tab;
	const live = useStore((s) => (s.live?.path === path ? s.live : null));
	const host = useRef<HTMLDivElement>(null);
	const view = useRef<EditorView | null>(null);
	const busy = !!live && !tab.dirty;
	const [at, setAt] = useState({ line: 1, column: 1, symbol: "" });
	const [mode, open] = useState<"symbols" | "line" | "completion" | null>(null);
	const [requesting, setRequesting] = useState(false);
	const prefs = useStore((s) => s.prefs);
	useEffect(() => {
		const state = buffers.state(path);
		if (!host.current || !state) return;
		const where = (s: EditorState) => {
			const next = position(s);
			setAt((old) =>
				old.line === next.line &&
				old.column === next.column &&
				old.symbol === next.symbol
					? old
					: next,
			);
		};
		where(state);
		const v = new EditorView({
			state,
			parent: host.current,
			dispatchTransactions(trs, v) {
				v.update(trs);
				buffers.sync(path, v.state);
				where(v.state);
				if (trs.some((t) => t.selection || t.docChanged))
					rest(path, v.state.doc.lineAt(v.state.selection.main.head).number);
				if (trs.some((t) => t.isUserEvent("input") || t.isUserEvent("delete")))
					markTyping();
				const local = trs.filter((t) => t.docChanged && !t.annotation(remote));
				if (local.length) {
					const epoch = get().view?.epoch;
					if (epoch !== undefined)
						for (const tr of local) signals.edit(epoch, path, tr);
					edited(path);
				}
			},
		});
		view.current = v;
		v.dom.addEventListener("focusout", () => {
			if (get().prefs.autosave === "blur") autosave(path);
		});
		void language(path)
			.then((ext) => {
				if (view.current === v)
					v.dispatch({ effects: syntax.reconfigure(ext) });
			})
			.catch(say);
		buffers.attach(v, path);
		return () => {
			// The comparison belongs to the tab on screen, not to the file.
			buffers.sync(
				path,
				v.state.update({
					effects: [
						compare.reconfigure([]),
						locked.reconfigure([]),
						support.reconfigure([]),
					],
				}).state,
			);
			buffers.attach(null, null);
			v.destroy();
			view.current = null;
		};
	}, [path]);
	const waiting = useStore((s) => s.pending.includes(path));
	const target = useStore((s) => s.target);
	useEffect(() => {
		const v = view.current;
		if (!v || !target || target.path !== path) return;
		const line = v.state.doc.line(
			Math.max(1, Math.min(v.state.doc.lines, target.line)),
		);
		const anchor = Math.max(
			line.from,
			Math.min(line.to, line.from + target.column - 1),
		);
		v.dispatch({
			selection: { anchor, head: Math.min(line.to, anchor + target.length) },
			effects: EditorView.scrollIntoView(anchor, { y: "center" }),
		});
		if (!target.quiet) v.focus();
		navigated(target);
	}, [target, path]);
	const lock = busy || waiting || !!readOnly || tab.gone || tab.hash === null;
	useEffect(() => {
		view.current?.dispatch({
			effects: [
				locked.reconfigure(
					lock
						? [EditorState.readOnly.of(true), EditorView.editable.of(false)]
						: [],
				),
			],
		});
	}, [path, lock]);
	useEffect(() => {
		const v = view.current;
		if (!v) return;
		let active = true;
		v.dispatch({ effects: compare.reconfigure([]) });
		if (base !== null)
			void import("@codemirror/merge")
				.then(({ unifiedMergeView }) => {
					if (active && view.current === v)
						v.dispatch({
							effects: compare.reconfigure(
								unifiedMergeView({
									original: base,
									mergeControls: false,
									...(prefs.diffFold && {
										collapseUnchanged: { margin: 3, minSize: 6 },
									}),
								}),
							),
						});
				})
				.catch(say);
		return () => {
			active = false;
		};
	}, [path, base, prefs.diffFold]);
	useEffect(() => {
		const v = view.current;
		if (!v) return;
		v.dispatch({
			effects: [
				taste.reconfigure(chosenLook(v.state)),
				support.reconfigure(editorSupport(path, open)),
			],
		});
		if (!prefs.lint) reportIssues(path, []);
	}, [path, prefs]);
	const [text, old] = [live?.text, live?.old];
	useEffect(() => {
		if (!busy || text === undefined) return;
		const saved = buffers.base(path);
		const at = old ? saved.indexOf(old) : 0;
		if (at < 0) return;
		buffers.show(
			path,
			old ? saved.slice(0, at) + text + saved.slice(at + old.length) : text,
			true,
		);
	}, [path, busy, text, old]);

	return (
		<>
			{live && tab.dirty && (
				<p className="strip-note" role="status">
					{tr(
						"Luma propone cambios en este archivo. Tus ediciones sin guardar siguen intactas.",
					)}
				</p>
			)}
			{tab.conflict && (
				<div className="strip-note warn" role="alert">
					<TriangleAlert />
					<span>
						{tr("El archivo cambió en el disco mientras lo editabas.")}
					</span>
					<div>
						<button
							type="button"
							onClick={() => void resolveConflict(path, "mine")}
						>
							{tr("Conservar lo mío")}
						</button>
						<button
							type="button"
							onClick={() => void resolveConflict(path, "disk")}
						>
							{tr("Usar la del disco")}
						</button>
					</div>
				</div>
			)}
			{!live && (readOnly || tab.gone) && (
				<p className="strip-note">{readOnly ?? tr("Este archivo se borró.")}</p>
			)}
			{prefs.crumbs && (
				<Breadcrumb
					path={path}
					location={at}
					open={open}
					busy={requesting || lock}
				/>
			)}
			{mode && view.current && (
				<Navigator
					key={mode}
					view={view.current}
					path={path}
					mode={mode}
					close={() => open(null)}
					busy={setRequesting}
				/>
			)}
			<div className="editor" ref={host} />
			<footer className="status">
				{busy ? (
					<span className="writing" role="status">
						<i className="dot" data-status="running" />
						{tr("Luma está escribiendo")}
					</span>
				) : (
					<span className="clip" title={path}>
						{path.split("/").join(" › ")}
					</span>
				)}
				{!!tab.issues?.length && (
					<button
						type="button"
						className="issue-count"
						title={tab.issues[0].message}
						onClick={() => {
							const issue = tab.issues?.[0];
							if (issue)
								void navigate({
									...issue,
									path,
									length: issue.to - issue.from,
								});
						}}
					>
						{tab.issues.length} {tab.issues.length === 1 ? "error" : "errores"}
					</button>
				)}
				<button
					type="button"
					title={tr("Ir a la línea (Ctrl+G)")}
					onClick={() => open("line")}
				>
					{tr("Lín.")} {at.line}, col. {at.column}
				</button>
				<span>{languageOf(path)}</span>
			</footer>
		</>
	);
}
