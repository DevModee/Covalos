import {
	Focus,
	FolderOpen,
	GitBranch,
	Globe,
	PanelLeft,
	PanelRight,
	Plus,
	Settings2,
	Terminal,
	Waypoints,
	X,
} from "lucide-react";
import {
	lazy,
	Suspense,
	useEffect,
	useLayoutEffect,
	useRef,
	useState,
} from "react";
import { createPortal } from "react-dom";
import { Chat } from "./Chat";
import { tr, trx } from "./i18n";
import { type Action, actionOf, comboOf, readable } from "./keys";
import { Luma, type Mood } from "./Luma";
import { Mark } from "./Mark";
import { ModeMark } from "./ModeMark";
import { transport } from "./marketplace/Spotify";
import { Nav, Project } from "./Nav";
import { QuickOpen } from "./QuickOpen";
import { Permissions } from "./Review";
import { NewProject } from "./refs/NewProject";
import { Updates } from "./refs/Updates";
import { Splitter } from "./Splitter";
import { play } from "./stage";
import {
	branch,
	closeChat,
	closeToast,
	dismiss,
	get,
	type Mode,
	openElsewhere,
	openSettings,
	openThread,
	pickWorkspace,
	projectSearch,
	saveFile,
	setDock,
	setMode,
	setSheet,
	setZen,
	showProblems,
	start,
	toggleMap,
	toggleNav,
	toggleTerminal,
	toggleWeb,
	useStore,
} from "./store";
import { WindowControls } from "./WindowBar";
import { Workbench } from "./Workbench";

/** One expression for the open task, always taken from what the task really reported. */
export function useMood(): Mood {
	const ready = useStore((s) => s.providers.some((p) => p.ready));
	const status = useStore(
		(s) => s.threads.find((t) => t.id === s.thread)?.status,
	);
	const busy = useStore((s) => s.threads.some((t) => t.status === "running"));
	const acting = useStore(
		(s) => !!s.live || !!s.draft || s.messages?.at(-1)?.role === "tool",
	);
	const finished = useStore((s) => s.finished);
	const [pleased, setPleased] = useState(false);
	useEffect(() => {
		if (!finished) return;
		setPleased(true);
		const t = setTimeout(() => setPleased(false), 8000);
		return () => clearTimeout(t);
	}, [finished]);
	if (!ready) return "offline";
	if (status === "running") return acting ? "working" : "thinking";
	if (status === "failed") return "waiting";
	if (pleased) return "done";
	return busy ? "working" : "idle";
}

const Replay = lazy(() => import("./Replay"));
const Settings = lazy(() =>
	import("./Settings").then((m) => ({ default: m.Settings })),
);

export function App() {
	const widths = useStore((s) => s.widths);
	const phase = useStore((s) => s.phase);
	const view = useStore((s) => s.view);
	const notice = useStore((s) => s.notice);
	const settings = useStore((s) => s.settings);
	const replay = useStore((s) => s.replay);
	const [finding, setFinding] = useState(false);
	const open = !!view;
	const tasks = useStore((s) => s.prefs.nav && s.mode === "ade");
	useEffect(() => {
		// Ahead of the editor, so a chosen shortcut always answers the same.
		const key = (e: KeyboardEvent) => {
			const action = actionOf(e);
			if (!action || document.querySelector("dialog[open]")) return;
			// The programs in the terminal keep their keys, except what moves the window.
			if (
				(e.target as Element)?.closest?.(".xterm") &&
				action !== "terminal" &&
				action !== "mode"
			)
				return;
			if (!open && action !== "settings") return;
			const { mode, dock, active } = get();
			if (
				action === "musicBack" ||
				action === "musicToggle" ||
				action === "musicNext"
			) {
				if (e.repeat || !transport(action)) return;
			} else if (action === "terminal") toggleTerminal();
			else if (action === "mode") setMode(mode === "ide" ? "ade" : "ide");
			else if (action === "zen") setZen(!get().zen);
			else if (action === "panel") toggleNav();
			else if (action === "search") projectSearch();
			else if (action === "problems") showProblems();
			else if (action === "web") toggleWeb();
			else if (action === "file") setFinding(true);
			else if (action === "settings") openSettings("last");
			else if (action === "task") void openThread(null);
			else if (action === "map") toggleMap();
			else if (action === "branch") {
				const { thread } = get();
				if (thread) branch(thread);
			} else if (action === "save") {
				if (active) void saveFile(active);
			} else if (mode === "ide") setDock(dock === "folded" ? "open" : "folded");
			else return;
			e.preventDefault();
			e.stopPropagation();
		};
		// After everyone else: closing a search or a menu comes first.
		const leave = (e: KeyboardEvent) => {
			if (
				e.key === "Escape" &&
				!e.defaultPrevented &&
				!document.querySelector("dialog[open], :popover-open")
			)
				setZen(false);
		};
		addEventListener("keydown", key, true);
		addEventListener("keydown", leave);
		return () => {
			removeEventListener("keydown", key, true);
			removeEventListener("keydown", leave);
		};
	}, [open]);

	if (phase !== "ready" || !view)
		return (
			<main className="access">
				<header>
					{phase !== "ready" && (
						<>
							<Mark />
							Covalos
						</>
					)}
					<WindowControls />
				</header>
				<section className="surface">
					{phase === "ready" && (
						<div className="welcome-name">
							<Mark /> Covalos
						</div>
					)}
					<Luma
						mood={phase === "failed" ? "waiting" : "idle"}
						size={104}
						watch
					/>
					<h1>
						{phase === "failed"
							? tr("Covalos no pudo iniciar")
							: tr("Abrí un proyecto")}
					</h1>
					<p role={phase === "failed" ? "alert" : undefined}>
						{phase === "loading"
							? tr("Preparando tu espacio.")
							: phase === "failed"
								? notice
								: tr(
										"Elegí una carpeta para editar tus archivos. Podés empezar por tu cuenta o pedirle ayuda a Luma.",
									)}
					</p>
					{phase === "failed" && (
						<button
							type="button"
							className="button primary"
							onClick={() => void start()}
						>
							{tr("Reintentar")}
						</button>
					)}
					{phase === "ready" && (
						<button
							type="button"
							className="button primary"
							onClick={pickWorkspace}
						>
							<FolderOpen />
							{tr("Elegir carpeta")}
						</button>
					)}
					{phase === "ready" && notice && (
						<p className="failure" role="alert">
							{notice}
						</p>
					)}
				</section>
			</main>
		);
	return (
		<div
			className="shell"
			style={Object.fromEntries(
				Object.entries(widths).map(([k, n]) => [`--width-${k}`, `${n}px`]),
			)}
		>
			{tasks && (
				<>
					<Nav
						onFind={() => setFinding(true)}
						onSettings={() => openSettings("last")}
						onUsage={() => openSettings("usage")}
					/>
					<Splitter panel="nav" />
				</>
			)}
			<Main onSettings={() => openSettings("last")} />
			{settings && (
				<Suspense fallback={null}>
					<Settings
						start={settings === "last" ? undefined : settings}
						onClose={() => openSettings(null)}
					/>
				</Suspense>
			)}
			{replay && (
				<Suspense fallback={null}>
					<Replay key={replay.turn} {...replay} />
				</Suspense>
			)}
			{finding && <QuickOpen onClose={() => setFinding(false)} />}
			<NewProject />
			<TaskNotice />
			{notice && (
				<div className="notice surface" role="alert">
					<span>{notice}</span>
					<button
						type="button"
						className="icon"
						aria-label={tr("Cerrar aviso")}
						onClick={dismiss}
					>
						<X />
					</button>
				</div>
			)}
		</div>
	);
}

function TaskNotice() {
	const approval = useStore((s) =>
		s.permissions.some((p) => !p.request.questions),
	);
	const toast = useStore((s) => !!s.toasts.length);
	return approval || toast ? <NoticeLayer approval={approval} /> : null;
}
/** A modal makes the rest of the window inert. Keep the same card in the active dialog. */
function NoticeLayer({ approval }: { approval: boolean }) {
	const [host, place] = useState<Element>(document.body);
	useLayoutEffect(() => {
		const sync = () =>
			place(
				Array.from(document.querySelectorAll("dialog:modal")).at(-1) ??
					document.body,
			);
		sync();
		const observer = new MutationObserver(sync);
		observer.observe(document.body, {
			childList: true,
			subtree: true,
			attributeFilter: ["open"],
		});
		return () => observer.disconnect();
	}, []);
	return createPortal(approval ? <Permissions /> : <Announcement />, host);
}
/** A task out of sight that finished or waits. It leaves by itself unless it needs an answer. */
function Announcement() {
	const toast = useStore((s) => s.toasts[0]);
	useEffect(() => {
		if (!toast || toast.text === tr("Esperando respuesta")) return;
		const t = setTimeout(closeToast, 9000);
		return () => clearTimeout(t);
	}, [toast]);
	if (!toast) return null;
	return (
		<div className="notice toast surface" role="status">
			<button
				type="button"
				className="toast-open"
				onClick={(event) => {
					const modal = event.currentTarget.closest("dialog");
					if (modal?.open) {
						modal.requestClose();
						if (modal.open) return;
					}
					closeToast();
					void (toast.workspace
						? openElsewhere(toast.workspace, toast.thread)
						: openThread(toast.thread));
				}}
			>
				<strong className="clip">{toast.title}</strong>
				<small>
					{toast.text}
					{toast.text === tr("Esperando respuesta") && " · Responder"}
				</small>
			</button>
			<button
				type="button"
				className="icon"
				aria-label={tr("Cerrar aviso")}
				onClick={closeToast}
			>
				<X />
			</button>
		</div>
	);
}
const hint = (action: Action) => readable(comboOf(action));
const modes: [Mode, string, string][] = [
	["ade", "Chat", tr("La conversación al centro")],
	["ide", "Code", tr("El código al centro")],
];

function Main({ onSettings }: { onSettings: () => void }) {
	const mode = useStore((s) => s.mode);
	const sheet = useStore((s) => s.sheet);
	const dock = useStore((s) => s.dock);
	const nav = useStore((s) => s.prefs.nav);
	const terminal = useStore((s) => s.terminal === "open");
	const web = useStore((s) => s.web === "open");
	const map = useStore((s) => s.map);
	const open = useStore((s) => s.tabs.length > 0) || terminal || web || map;
	const thread = useStore((s) => s.thread);
	const title = useStore(
		(s) => s.threads.find((t) => t.id === s.thread)?.title ?? tr("Nueva tarea"),
	);
	const gitBranch = useStore((s) => s.changes?.branch);
	const ide = mode === "ide";
	const alone = ide || !nav;
	const strip = !ide && !nav;
	const zen = useStore((s) => s.zen && !!s.active);
	const editing = useStore((s) => !!s.active) && (ide || sheet);
	useLayoutEffect(play, [mode, sheet, dock, nav, thread, zen]);
	return (
		<main
			className="main"
			data-mode={mode}
			data-sheet={sheet}
			data-dock={dock}
			data-open={open}
			data-zen={zen}
		>
			<header>
				{alone && (
					<div className="brand">
						{!ide && (
							<button
								type="button"
								className="icon"
								aria-label={tr("Mostrar barra lateral")}
								title={trx`Mostrar tareas (${hint("panel")})`}
								onClick={toggleNav}
							>
								<PanelLeft />
							</button>
						)}
						<Mark />
						<span className="sr">Covalos</span>
					</div>
				)}
				<Project />
				<i className="slash">/</i>
				<h1 className={strip ? "sr" : "clip"} title={title}>
					{title}
				</h1>
				{strip && <ChatTabs />}
				{gitBranch && !strip && (
					<small className="branch clip">
						<GitBranch />
						{gitBranch}
					</small>
				)}
				<div className="window-tools">
					{alone && <Updates />}
					{alone && (
						<button
							type="button"
							className="icon"
							aria-label={tr("Ajustes")}
							title={trx`Ajustes (${hint("settings")})`}
							onClick={onSettings}
						>
							<Settings2 />
						</button>
					)}
					<button
						type="button"
						className="icon"
						title={`Terminal (${hint("terminal")})`}
						aria-label="Terminal"
						aria-pressed={terminal && (ide || sheet)}
						onClick={() => toggleTerminal()}
					>
						<Terminal />
					</button>
					<button
						type="button"
						className="icon"
						title={trx`Página del proyecto (${hint("web")})`}
						aria-label={tr("Página del proyecto")}
						aria-pressed={web && (ide || sheet)}
						onClick={toggleWeb}
					>
						<Globe />
					</button>
					<button
						type="button"
						className="icon"
						title={trx`Mapa del proyecto en vivo (${hint("map")})`}
						aria-label={tr("Mapa del proyecto")}
						aria-pressed={map && (ide || sheet)}
						onClick={toggleMap}
					>
						<Waypoints />
					</button>
					{!ide && (
						<button
							type="button"
							className="icon"
							title={sheet ? tr("Cerrar el editor") : tr("Abrir el editor")}
							aria-label={tr("Editor junto a la conversación")}
							aria-pressed={sheet}
							onClick={() => setSheet(!sheet)}
						>
							<PanelRight />
						</button>
					)}
					{editing && (
						<button
							type="button"
							className="icon"
							title={`${zen ? tr("Salir de la concentración") : tr("Concentrarte en el código")} (${hint("zen")})`}
							aria-label={tr("Concentrarte en el código")}
							aria-pressed={zen}
							onClick={() => setZen(!zen)}
						>
							<Focus />
						</button>
					)}
					<fieldset
						className="segmented modes"
						aria-label={tr("Modo de trabajo")}
					>
						{modes.map(([key, label, about]) => (
							<button
								type="button"
								key={key}
								aria-pressed={mode === key}
								aria-label={`${label} · ${key.toUpperCase()}`}
								title={`${label} · ${about} (${hint("mode")})`}
								onClick={() => setMode(key)}
							>
								<ModeMark mode={key} />
								<span>{label}</span>
							</button>
						))}
					</fieldset>
				</div>
				<WindowControls />
			</header>
			<div className="panes">
				<Chat />
				<Splitter panel="chat" />
				<Workbench />
			</div>
		</main>
	);
}

/** The open conversations, while the list of tasks is closed. Closing one keeps the task. */
function ChatTabs() {
	const chats = useStore((s) => s.chats);
	const threads = useStore((s) => s.threads);
	const current = useStore((s) => s.thread);
	const strip = useRef<HTMLDivElement>(null);
	useEffect(() => {
		if (current !== undefined)
			strip.current
				?.querySelector("[data-active=true]")
				?.scrollIntoView({ block: "nearest", inline: "nearest" });
	}, [current]);
	return (
		<>
			<div
				className="strip chats"
				role="tablist"
				aria-label={tr("Conversaciones abiertas")}
				ref={strip}
			>
				{chats.map((id) => {
					const t = threads.find((x) => x.id === id);
					if (!t) return null;
					return (
						<div key={id} className="tab" data-active={id === current}>
							<button
								type="button"
								role="tab"
								aria-selected={id === current}
								title={t.title}
								onClick={() => void openThread(id)}
							>
								{t.status === "running" ? (
									<i className="ring" />
								) : (
									<i className="dot" data-status={t.status} />
								)}
								<span className="clip">{t.title}</span>
							</button>
							<button
								type="button"
								className="icon"
								aria-label={trx`Cerrar pestaña ${t.title}`}
								onClick={() => closeChat(id)}
							>
								<X />
							</button>
						</div>
					);
				})}
				{current === null && (
					<div className="tab" data-active="true">
						<button type="button" role="tab" aria-selected="true">
							<span className="clip">{tr("Nueva tarea")}</span>
						</button>
					</div>
				)}
			</div>
			<button
				type="button"
				className="icon"
				aria-label={tr("Nueva tarea")}
				title={tr("Nueva tarea")}
				onClick={() => void openThread(null)}
			>
				<Plus />
			</button>
		</>
	);
}
