import {
	ChartColumn,
	Check,
	ChevronDown,
	FileDiff,
	FolderPlus,
	PanelLeft,
	Search,
	Settings2,
	Split,
	SquarePen,
	SquarePlus,
	Trash2,
	Undo2,
} from "lucide-react";
import {
	type CSSProperties,
	type ReactNode,
	useEffect,
	useMemo,
	useRef,
	useState,
} from "react";
import { locale, tr, trx } from "./i18n";
import type { Status } from "./ipc";
import { comboOf, readable } from "./keys";
import { Mark } from "./Mark";
import { Brand } from "./Models";
import { Spotify } from "./marketplace/Spotify";
import { parse } from "./message";
import { starterOf } from "./prefs";
import { FaceMark } from "./refs/faces";
import { GitHub } from "./refs/GitHub";
import { looks, showNewProject } from "./refs/store";
import { Updates } from "./refs/Updates";
import {
	openElsewhere,
	openThread,
	pickWorkspace,
	removeThread,
	selectWorkspace,
	settleThread,
	showChanges,
	toggleNav,
	useStore,
} from "./store";

const words: Record<Status, string> = {
	running: tr("Trabajando"),
	done: tr("Terminada"),
	failed: tr("Con error"),
	stopped: tr("Detenida"),
};
function ago(at: number) {
	const m = Math.max(0, Math.round((Date.now() - at) / 60000));
	if (m < 1) return tr("recién");
	if (m < 60) return `${m} min`;
	if (m < 1440) return `${Math.round(m / 60)} h`;
	if (m < 10080) return `${Math.round(m / 1440)} d`;
	return new Date(at).toLocaleDateString(locale, {
		day: "numeric",
		month: "short",
	});
}

/** The mark chosen for the project, or two letters on a colour that always is
 *  the same for the same name. */
export function Tile({ name, id }: { name: string; id?: string }) {
	const face = looks.use()[id ?? ""]?.face;
	const own = useStore((s) => s.marks[id ?? ""]);
	if (face) return <FaceMark face={face} />;
	if (own) return <img className="face" alt="" src={own} />;
	const words = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
	const letters =
		words.length > 1
			? words[0][0] + words[1][0]
			: (words[0] ?? "?").slice(0, 2);
	let hue = 0;
	for (const c of name) hue = (hue * 31 + c.charCodeAt(0)) % 360;
	return (
		<i className="tile" style={{ "--hue": hue } as CSSProperties}>
			{letters.toUpperCase()}
		</i>
	);
}

/** The project in the path of the window. It opens the list of projects. */
export function Project() {
	const workspace = useStore((s) => s.view?.workspace);
	const recent = useStore((s) => s.recent);
	const menu = useRef<HTMLDivElement>(null);
	const chosen = looks.use();
	const anchor = useRef<HTMLButtonElement>(null);
	const place = () => {
		const r = anchor.current?.getBoundingClientRect();
		if (!r || !menu.current) return;
		menu.current.style.left = `${r.left}px`;
		menu.current.style.top = `${r.bottom + 6}px`;
	};
	return (
		<>
			<button
				type="button"
				ref={anchor}
				className="project"
				popoverTarget="projects"
				onClick={place}
				title={workspace?.path}
			>
				<Tile name={workspace?.name ?? ""} id={workspace?.id} />
				<span className="clip">
					{chosen[workspace?.id ?? ""]?.name ?? workspace?.name}
				</span>
			</button>
			<div className="menu" id="projects" popover="auto" ref={menu}>
				{recent.map((w) => (
					<button
						type="button"
						key={w.id}
						onClick={() => {
							menu.current?.hidePopover();
							void selectWorkspace(w.id);
						}}
					>
						<Tile name={w.name} id={w.id} />
						<span>
							<strong className="clip">{chosen[w.id]?.name ?? w.name}</strong>
							<small className="clip">{w.path}</small>
						</span>
						{w.id === workspace?.id && <Check />}
					</button>
				))}
				<hr />
				<button
					type="button"
					onClick={() => {
						menu.current?.hidePopover();
						void pickWorkspace();
					}}
				>
					<FolderPlus />
					{tr("Abrir otra carpeta")}
				</button>
				<button
					type="button"
					onClick={() => {
						menu.current?.hidePopover();
						showNewProject();
					}}
				>
					<SquarePlus />
					{tr("Crear un proyecto")}
				</button>
			</div>
		</>
	);
}

type Task = {
	id: string;
	title: string;
	provider: string;
	status: Status;
	waiting?: string;
	updatedAt: number;
	settled: boolean;
	parent: string | null;
	last: string | null;
	project: string;
	/** Set when the task belongs to a project that is not open. */
	workspace: string | null;
};

export function Nav({
	onFind,
	onSettings,
	onUsage,
}: {
	onFind: () => void;
	onSettings: () => void;
	onUsage: () => void;
}) {
	const project = useStore((s) => s.view?.workspace.name ?? "");
	const threads = useStore((s) => s.threads);
	const permissions = useStore((s) => s.permissions);
	const questions = useStore((s) => s.questions);
	const elsewhere = useStore((s) => s.others);
	const {
		others: mixed,
		settled: resolved,
		byProject,
	} = useStore((s) => s.prefs);
	const here = useStore((s) => s.view?.workspace.id);
	const chosen = looks.use();
	const count = useStore((s) => s.changes?.items.length ?? 0);

	const [open, running, settled] = useMemo(() => {
		const all: Task[] = [
			...threads.map((t) => ({ ...t, project, workspace: null })),
			...(mixed ? elsewhere.map((t) => ({ ...t })) : []),
		].sort((a, b) => b.updatedAt - a.updatedAt);
		for (const t of all) {
			if (permissions.some((p) => p.thread === t.id && !p.request.questions))
				t.waiting = tr("Esperando aprobación");
			else if (
				permissions.some((p) => p.thread === t.id && p.request.questions) ||
				(t.status === "done" && !t.settled && questions.includes(t.id))
			)
				t.waiting = tr("Esperando respuesta");
		}
		const idle = all.filter((t) => t.status !== "running" && !t.waiting);
		return [
			idle.filter((t) => !t.settled),
			all
				.filter((t) => t.status === "running" || t.waiting)
				.sort((a, b) => Number(!!b.waiting) - Number(!!a.waiting)),
			resolved ? idle.filter((t) => t.settled) : [],
		];
	}, [threads, elsewhere, mixed, resolved, project, permissions, questions]);
	// With tasks of one project only, the list by state says more.
	const projects = useMemo(() => {
		const by = new Map<string, Task[]>();
		for (const t of open) {
			const key = t.workspace ?? "";
			by.set(key, [...(by.get(key) ?? []), t]);
		}
		// The open project goes first, the others by their latest task.
		return [...by].sort(
			([a, x], [b, y]) =>
				Number(!!a) - Number(!!b) ||
				Math.max(...y.map((t) => t.updatedAt)) -
					Math.max(...x.map((t) => t.updatedAt)),
		);
	}, [open]);
	const grouped = byProject && projects.length > 1;
	return (
		<nav aria-label={tr("Principal")}>
			<div className="brand">
				<button
					type="button"
					className="icon"
					aria-label={tr("Ocultar barra lateral")}
					title={trx`Ocultar tareas (${readable(comboOf("panel"))})`}
					onClick={toggleNav}
				>
					<PanelLeft />
				</button>
				<Mark />
				<span>Covalos</span>
			</div>
			<div className="finder">
				<button
					type="button"
					className="link"
					title={trx`Buscar archivo (${readable(comboOf("file"))})`}
					onClick={onFind}
				>
					<Search />
					<span>{tr("Buscar")}</span>
					<kbd>{readable(comboOf("file")).replaceAll("+", " ")}</kbd>
				</button>
				<button
					type="button"
					className="icon"
					aria-label={tr("Nueva tarea")}
					title={tr("Nueva tarea")}
					onClick={() => void openThread(null)}
				>
					<SquarePen />
				</button>
			</div>
			<section className="tasks" aria-label={tr("Tareas")}>
				{open.length + running.length + settled.length === 0 && (
					<p className="meta">{tr("Lo que le pidas a Luma queda acá.")}</p>
				)}
				<Group title={tr("En curso")} tasks={running} />
				{grouped ? (
					projects.map(([key, tasks]) => {
						const id = key || here || "";
						const name = chosen[id]?.name ?? tasks[0].project;
						return (
							<div className="project-group" key={key}>
								<Group
									title={name}
									tasks={tasks}
									mark={<Tile name={name} id={id} />}
								/>
							</div>
						);
					})
				) : (
					<Group title={tr("Recientes")} tasks={open} />
				)}
				<Group title={tr("Resueltos")} tasks={settled} brief />
			</section>
			<Spotify />
			<div className="foot">
				<button
					type="button"
					className="icon"
					aria-label={tr("Ajustes")}
					title={trx`Ajustes (${readable(comboOf("settings"))})`}
					onClick={onSettings}
				>
					<Settings2 />
				</button>
				<button
					type="button"
					className="icon"
					aria-label={tr("Uso y límites")}
					title={tr("Uso y límites")}
					onClick={onUsage}
				>
					<ChartColumn />
				</button>
				<button
					type="button"
					className="icon"
					aria-label={count ? trx`Cambios: ${count}` : tr("Cambios")}
					title={tr("Cambios")}
					onClick={showChanges}
				>
					<FileDiff />
					{count > 0 && <b className="count-dot">{count}</b>}
				</button>
				<GitHub kind="pr" />
				<GitHub kind="issue" />
				<button
					type="button"
					className="icon"
					aria-label={tr("Crear un proyecto")}
					title={tr("Crear un proyecto")}
					onClick={() => showNewProject()}
				>
					<FolderPlus />
				</button>
				<Updates />
			</div>
		</nav>
	);
}

function Elapsed({ since }: { since: number }) {
	const [now, tick] = useState(Date.now);
	useEffect(() => {
		const timer = setInterval(() => tick(Date.now()), 1000);
		return () => clearInterval(timer);
	}, []);
	const seconds = Math.max(0, Math.floor((now - since) / 1000));
	return (
		<time>
			{seconds < 60
				? `${seconds} s`
				: seconds < 3600
					? `${Math.floor(seconds / 60)} min ${seconds % 60} s`
					: `${Math.floor(seconds / 3600)} h ${Math.floor((seconds % 3600) / 60)} min`}
		</time>
	);
}
function State({ task: t }: { task: Task }) {
	if (t.waiting) return <b className="task-waiting">{t.waiting}</b>;
	return t.status === "running" ? (
		<b title={words.running}>
			<i className="ring" />
			{words.running} <Elapsed since={t.updatedAt} />
		</b>
	) : (
		<span className="state">
			{t.status !== "done" && (
				<i className="dot" data-status={t.status} title={words[t.status]} />
			)}
			<span className="sr">{words[t.status]}</span>
			<time>{ago(t.updatedAt)}</time>
		</span>
	);
}

function Group({
	title,
	tasks,
	brief = false,
	mark,
}: {
	title?: string;
	tasks: Task[];
	brief?: boolean;
	/** Set in the list by project: one line per task under its project. */
	mark?: ReactNode;
}) {
	const current = useStore((s) => s.thread);
	const here = useStore((s) => s.view?.workspace.id);
	const providers = useStore((s) => s.providers);
	const every = useStore((s) => s.threads);
	const prefs = useStore((s) => s.prefs);
	const [open, setOpen] = useState(true);
	if (!tasks.length) return null;
	const label = (key: string) =>
		providers.find((p) => p.key === key)?.label ?? key;
	/** Who worked on it, counting its branches. */
	const agents = (t: Task) => [
		...new Set([
			t.provider,
			...every.filter((o) => o.parent === t.id).map((o) => o.provider),
		]),
	];
	const said = (t: Task) => {
		const text = parse(t.last ?? "").text;
		const first = starterOf(prefs, t.workspace ?? here);
		const line = (text.startsWith(first) ? text.slice(first.length) : text)
			.replace(/\s+/g, " ")
			.trim();
		return line.startsWith(t.title.replace(/…$/, "")) ? "" : line;
	};
	return (
		<>
			{title && (
				<h2>
					<button
						type="button"
						aria-expanded={open}
						onClick={() => setOpen(!open)}
					>
						{mark}
						<span>{title}</span>
						{tasks.length}
						<ChevronDown />
					</button>
				</h2>
			)}
			{open && (
				<ul data-brief={brief}>
					{tasks.map((t) => (
						<li key={t.id}>
							<button
								type="button"
								className="task"
								aria-current={t.id === current}
								title={t.title}
								onClick={() =>
									void (t.workspace
										? openElsewhere(t.workspace, t.id)
										: openThread(t.id))
								}
							>
								{!mark && !brief && (
									<small className="where">
										<Tile name={t.project} id={t.workspace ?? here} />
										<span className="clip">{t.project}</span>
										<State task={t} />
									</small>
								)}
								<strong className="clip">
									{t.parent && <Split aria-label={tr("Rama")} />}
									{t.title}
								</strong>
								{(mark || brief) && <State task={t} />}
								{!brief && (
									<small className="latest">
										<span className="clip">
											{t.waiting || t.status === "running"
												? label(t.provider)
												: said(t) || label(t.provider)}
										</span>
										<span className="provider-mini">
											{agents(t).map((p) => (
												<span key={p} title={label(p)}>
													<Brand provider={p} />
												</span>
											))}
										</span>
									</small>
								)}
							</button>
							{t.status !== "running" && !t.workspace && (
								<span className="quick-actions">
									<button
										type="button"
										className="icon"
										aria-label={`${t.settled ? tr("Reabrir") : tr("Resolver")} ${t.title}`}
										title={
											t.settled ? tr("Reabrir") : tr("Marcar como resuelta")
										}
										onClick={() => void settleThread(t.id, !t.settled)}
									>
										{t.settled ? <Undo2 /> : <Check />}
									</button>
									<button
										type="button"
										className="icon"
										aria-label={trx`Borrar ${t.title}`}
										title={tr("Borrar")}
										onClick={() => void removeThread(t.id)}
									>
										<Trash2 />
									</button>
								</span>
							)}
						</li>
					))}
				</ul>
			)}
		</>
	);
}
