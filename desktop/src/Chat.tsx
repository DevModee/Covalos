import {
	ArrowDown,
	ArrowUpRight,
	ChevronDown,
	ChevronRight,
	CircleAlert,
	Eye,
	FileText,
	FolderOpen,
	GitCompare,
	History,
	Image,
	Maximize2,
	Minimize2,
	PenLine,
	Plus,
	TextQuote as QuoteMark,
	Search,
	Sparkle,
	Terminal,
	Wrench,
} from "lucide-react";
import {
	memo,
	useEffect,
	useLayoutEffect,
	useMemo,
	useRef,
	useState,
} from "react";
import { useMood } from "./App";
import { Composer, type Draft, empty } from "./Composer";
import { useBoard, verification } from "./checks";
import { Family } from "./Family";
import { locale, tr, trx } from "./i18n";
import { fromHost } from "./i18n.host";
import type { Message } from "./ipc";
import { comboOf, readable } from "./keys";
import { Luma } from "./Luma";
import { Markdown } from "./Markdown";
import { asking, type Block, closing, parse } from "./message";
import { Nudge } from "./Nudge";
import { starterOf } from "./prefs";
import {
	RULES,
	rulesOf,
	saveRules,
	useAim,
	useAway,
	useFindings,
	useNudge,
	useRules,
} from "./presence";
import { Questions } from "./Questions";
import { Review } from "./Review";
import { Rail } from "./refs/Rail";
import {
	navigate,
	openFile,
	openThread,
	selectWorkspace,
	setDock,
	showChanges,
	showProblems,
	useStore,
} from "./store";

const ideas = [
	tr("Explicame cómo está organizado este proyecto"),
	tr("Buscá un error probable y proponé el arreglo"),
	tr("Agregá una prueba para la función más frágil"),
];

export function Chat() {
	const thread = useStore((s) => s.thread);
	const messages = useStore((s) => s.messages);
	const running = useStore(
		(s) => s.threads.find((t) => t.id === s.thread)?.status === "running",
	);
	const draft = useStore((s) => s.draft);
	const input = useStore((s) =>
		s.permissions.find((p) => p.thread === s.thread && p.request.questions),
	);
	const folded = useStore((s) => s.mode === "ide" && s.dock === "folded");
	const ide = useStore((s) => s.mode === "ide");
	// Each conversation keeps what was being written in it.
	const fork = useStore((s) => s.fork);
	const slot = useStore(
		(s) => `${s.view?.epoch}:${s.fork ? `>${s.fork.from}` : (s.thread ?? "")}`,
	);
	const starter = useStore((s) => starterOf(s.prefs, s.view?.workspace.id));
	const home = thread === null;
	const [drafts, setDrafts] = useState<Record<string, Draft>>({});
	// Until something is written, a new conversation shows what it starts with.
	const first = fork?.text || (home && !fork && starter) || "";
	const start = first ? { text: first, files: empty.files } : empty;
	const written = drafts[slot] ?? start;
	const setWritten = (patch: (old: Draft) => Draft | null) =>
		setDrafts(({ [slot]: old, ...rest }) => {
			const next = patch(old ?? start);
			return next ? { ...rest, [slot]: next } : rest;
		});
	// One that was left empty starts again from the beginning next time.
	useEffect(
		() => () =>
			setDrafts(({ [slot]: old, ...rest }) =>
				old && (old.text.trim() || old.files.length)
					? { ...rest, [slot]: old }
					: rest,
			),
		[slot],
	);
	const scroll = useRef<HTMLDivElement>(null);
	const pinned = useRef(true);
	const [below, setBelow] = useState(false);
	const { grouped: group, usage, rail } = useStore((s) => s.prefs);
	const rows = useMemo(() => {
		const shown = (messages ?? []).filter((m) => usage || m.role !== "usage");
		return group ? grouped(shown) : shown;
	}, [messages, group, usage]);
	useLayoutEffect(() => {
		const el = scroll.current;
		if (el && pinned.current) el.scrollTop = el.scrollHeight;
	}, [messages, draft, input]);
	// The panel changes size with the mode and the dividers. The end stays in view.
	useEffect(() => {
		const el = scroll.current;
		if (!el) return;
		const watcher = new ResizeObserver(() => {
			if (pinned.current) el.scrollTop = el.scrollHeight;
		});
		watcher.observe(el);
		return () => watcher.disconnect();
	}, [home]);
	// The box grows with what goes along with the message. What was said stays above it.
	const room = useRef<HTMLElement>(null);
	useEffect(() => {
		const box = room.current?.querySelector<HTMLElement>(".composer");
		if (!box) return;
		const watcher = new ResizeObserver(() => {
			room.current?.style.setProperty("--box", `${box.offsetHeight}px`);
			const el = scroll.current;
			if (el && pinned.current) el.scrollTop = el.scrollHeight;
		});
		watcher.observe(box);
		return () => watcher.disconnect();
	}, []);
	useEffect(() => {
		if (thread !== undefined) pinned.current = true;
		setBelow(false);
	}, [thread]);
	return (
		<section
			className="chat"
			ref={room}
			aria-label={tr("Conversación con Luma")}
			data-home={home}
			data-stage="chat"
		>
			{ide && <Dock />}
			{folded && <Folded />}
			<Family />
			{home ? (
				<Home
					onPick={(text) =>
						setWritten((d) => ({
							...d,
							text: starter && !fork ? `${starter}\n\n${text}` : text,
						}))
					}
				/>
			) : (
				<div
					className="messages"
					ref={scroll}
					onScroll={(e) => {
						const el = e.currentTarget;
						pinned.current =
							el.scrollHeight - el.scrollTop - el.clientHeight < 48;
						setBelow(!pinned.current);
					}}
				>
					{messages === null ? (
						<p className="meta" role="status">
							{tr("Abriendo la conversación.")}
						</p>
					) : (
						rows.map((row) =>
							Array.isArray(row) ? (
								<Actions key={row[0].seq} messages={row} />
							) : (
								<Row key={row.seq} message={row} />
							),
						)
					)}
					{draft && (
						<div className="said" aria-live="off">
							<Markdown text={asking(closing(draft).text).text} />
						</div>
					)}
					{running && input?.request.questions && (
						<Questions
							key={input.request.id}
							list={input.request.questions}
							live={input}
						/>
					)}
					{running && <Working />}
					{!running && thread && (
						<>
							<Verified thread={thread} />
							<Review key={thread} thread={thread} />
						</>
					)}
				</div>
			)}
			{!home && rail && <Rail box={scroll} rows={rows} />}
			{below && !home && (
				<button
					type="button"
					className="to-end"
					onClick={() => {
						pinned.current = true;
						scroll.current?.scrollTo({ top: scroll.current.scrollHeight });
					}}
				>
					<ArrowDown />
					{tr("Ir al final")}
				</button>
			)}
			<Composer
				draft={written}
				starter={fork ? "" : starter}
				setDraft={setWritten}
				running={running}
				home={home}
			/>
		</section>
	);
}

function Verified({ thread }: { thread: string }) {
	useBoard();
	useStore((s) => s.tabs);
	const r = verification(thread);
	if (!r) return null;
	const status = r.stale
		? tr("Los archivos cambiaron")
		: r.stopped
			? tr("Verificación incompleta")
			: r.pending
				? tr("Comprobando…")
				: r.issues.length
					? `${r.issues.length} problema${r.issues.length === 1 ? "" : "s"}`
					: r.failed
						? tr("Falló una comprobación")
						: r.total
							? trx`${r.passed} de ${r.total} comprobaciones correctas`
							: tr("Diagnóstico local sin hallazgos");
	return (
		<button className="review-link" type="button" onClick={showProblems}>
			{r.files === 1
				? tr("1 archivo editado")
				: trx`${r.files} archivos editados`}{" "}
			· {status}
		</button>
	);
}

/** In IDE the conversation is a panel over the code. */
function Dock() {
	const dock = useStore((s) => s.dock);
	const threads = useStore((s) => s.threads);
	const current = useStore((s) => s.thread);
	const title =
		threads.find((t) => t.id === current)?.title ?? tr("Nueva tarea");
	const menu = useRef<HTMLDivElement>(null);
	const anchor = useRef<HTMLButtonElement>(null);
	const wide = dock === "wide";
	return (
		<div className="dock-bar">
			<button
				type="button"
				className="dock-title"
				ref={anchor}
				popoverTarget="dock-tasks"
				title={title}
				onClick={() => {
					const r = anchor.current?.getBoundingClientRect();
					if (!r || !menu.current) return;
					menu.current.style.left = `${r.left}px`;
					menu.current.style.top = `${r.bottom + 6}px`;
				}}
			>
				<span className="clip">{title}</span>
				<ChevronDown />
			</button>
			<div className="menu" id="dock-tasks" popover="auto" ref={menu}>
				{threads.length === 0 && (
					<p className="meta">{tr("Lo que le pidas a Luma queda acá.")}</p>
				)}
				{threads.map((t) => (
					<button
						type="button"
						key={t.id}
						aria-current={t.id === current}
						onClick={() => {
							menu.current?.hidePopover();
							void openThread(t.id);
						}}
					>
						<i className="dot" data-status={t.status} />
						<span className="clip">{t.title}</span>
					</button>
				))}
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
			<button
				type="button"
				className="icon"
				aria-label={wide ? tr("Achicar el panel") : tr("Agrandar el panel")}
				title={wide ? tr("Achicar") : tr("Agrandar")}
				onClick={() => setDock(wide ? "open" : "wide")}
			>
				{wide ? <Minimize2 /> : <Maximize2 />}
			</button>
			<button
				type="button"
				className="icon"
				aria-label={tr("Plegar a Luma")}
				title={trx`Plegar (${readable(comboOf("luma"))})`}
				onClick={() => setDock("folded")}
			>
				<ChevronDown />
			</button>
		</div>
	);
}
function Folded() {
	const mood = useMood();
	const away = useAway();
	const nudge = useNudge();
	const aim = useAim(nudge);
	return (
		<div className="dock-luma" data-away={away}>
			<Nudge finding={nudge} />
			<button
				type="button"
				aria-label={tr("Abrir la conversación con Luma")}
				title={trx`Hablar con Luma (${readable(comboOf("luma"))})`}
				onClick={() => setDock("open")}
			>
				<span data-stage="luma">
					<Luma mood={mood} size={40} watch aim={aim} />
				</span>
			</button>
		</div>
	);
}
const none: string[] = [];
/** By the hour of this computer. */
function hello() {
	const h = new Date().getHours();
	return h >= 5 && h < 13
		? tr("¡Buen día!")
		: h >= 13 && h < 20
			? tr("¡Buenas tardes!")
			: tr("¡Buenas noches!");
}
function Home({ onPick }: { onPick: (text: string) => void }) {
	const now = useMood();
	const greeting = useStore((s) => s.greeting);
	const [glad, setGlad] = useState(greeting);
	useEffect(() => {
		if (!glad) return;
		const t = setTimeout(() => setGlad(false), 2600);
		return () => clearTimeout(t);
	}, [glad]);
	const mood = glad && now === "idle" ? "done" : now;
	const fork = useStore((s) => s.fork);
	const origin = useStore(
		(s) => s.threads.find((t) => t.id === s.fork?.from) ?? null,
	);
	const ready = mood !== "offline";
	const threads = useStore((s) => s.threads)
		.filter((t) => !t.settled)
		.slice(0, 2);
	const changes = useStore((s) => s.changes?.items.length ?? 0);
	const findings = useFindings().slice(0, 2);
	const spot = useStore((s) => s.spot);
	const recent = useStore((s) =>
		s.prefs.homeFiles ? s.recentFiles : none,
	).slice(0, findings.length ? 2 : 3);
	const projects = useStore((s) => s.recent).slice(1, 3);
	const resume =
		threads.length +
			recent.length +
			changes +
			projects.length +
			findings.length >
		0;
	const project = useStore((s) => s.view?.workspace.name);
	if (fork && origin)
		return (
			<div className="home surface">
				<span className="figure" data-stage="luma">
					<Luma mood={now} size={92} watch />
				</span>
				<h1>{tr("Preguntá aparte")}</h1>
				<p>
					{fork.provider === origin.provider
						? trx`Partimos de «${origin.title}». Lo que pase acá no la interrumpe.`
						: trx`Llevo un resumen de «${origin.title}» a otro agente. Lo que pase acá no la interrumpe.`}
				</p>
			</div>
		);
	return (
		<div className="home surface" data-greeting={greeting}>
			<span className="figure" data-stage="luma">
				<Luma mood={mood} size={92} watch />
			</span>
			<h1>
				{greeting
					? hello()
					: resume
						? tr("Continuá donde lo dejaste")
						: tr("¿Qué hacemos hoy?")}
			</h1>
			<p>
				{ready && resume
					? greeting
						? trx`¿Seguimos con ${project}?`
						: project
					: ready
						? tr("Dame una tarea y mirá los cambios aparecer en el editor.")
						: tr(
								"Instalá Claude Code o Codex, iniciá sesión en su terminal y volvé a abrir Covalos.",
							)}
			</p>
			{resume ? (
				<div className="resume">
					{threads.map((t) => (
						<button
							key={t.id}
							type="button"
							onClick={() => void openThread(t.id)}
						>
							<History />
							<span className="clip">{t.title}</span>
							<small data-issue={t.status === "failed"}>
								{
									{
										failed: tr("Con error"),
										running: tr("En curso"),
										stopped: tr("Pausada"),
										done: tr("Retomar"),
									}[t.status]
								}
							</small>
						</button>
					))}
					{findings.map((f) => (
						<button key={f.id} type="button" onClick={f.run}>
							<CircleAlert data-kind={f.kind} />
							<span className="clip">{f.text}</span>
							<small>{f.action}</small>
						</button>
					))}
					{changes > 0 && (
						<button type="button" onClick={showChanges}>
							<GitCompare />
							<span className="clip">
								{changes}{" "}
								{changes === 1
									? tr("archivo con cambios")
									: tr("archivos con cambios")}
							</span>
							<small>{tr("Revisar")}</small>
						</button>
					)}
					{recent.map((p) => {
						const line = spot?.path === p && spot.line > 1 ? spot.line : 0;
						return (
							<button
								key={p}
								title={line ? trx`${p}, línea ${line}` : p}
								type="button"
								onClick={() =>
									void (line
										? navigate({ path: p, line, column: 1, length: 0 })
										: openFile(p))
								}
							>
								<FileText />
								<span className="clip">
									{p}
									{line > 0 && <i>:{line}</i>}
								</span>
								{line ? <small>{tr("Quedaste acá")}</small> : <ArrowUpRight />}
							</button>
						);
					})}
					{projects.map((w) => (
						<button
							key={w.id}
							title={w.path}
							type="button"
							onClick={() => void selectWorkspace(w.id)}
						>
							<FolderOpen />
							<span className="clip">{w.name}</span>
							<small>{tr("Otro proyecto")}</small>
						</button>
					))}
				</div>
			) : (
				ready && (
					<div className="ideas">
						{ideas.map((idea) => (
							<button
								type="button"
								key={idea}
								className="button"
								onClick={() => onPick(idea)}
							>
								{idea}
							</button>
						))}
					</div>
				)
			)}
		</div>
	);
}

function Working() {
	const waiting = useStore((s) =>
		s.permissions.some((p) => p.thread === s.thread && !p.request.questions)
			? tr("Esperando aprobación")
			: s.permissions.some((p) => p.thread === s.thread)
				? tr("Esperando respuesta")
				: null,
	);
	const live = useStore((s) => (s.live?.thread === s.thread ? s.live : null));
	if (waiting === tr("Esperando respuesta")) return null;
	return (
		<p className="working" role="status">
			{waiting ? (
				waiting
			) : live ? (
				<>
					{tr("Escribiendo")} <strong>{live.path}</strong>
				</>
			) : (
				tr("Trabajando")
			)}
		</p>
	);
}

type Rows = (Message | Message[])[];
/** Consecutive actions become one line. Edits stay apart: they are the result of the task. */
function grouped(messages: Message[]): Rows {
	const rows: Rows = [];
	for (const m of messages) {
		const last = rows.at(-1);
		if (m.role !== "tool" || kindOf(m) === "edit") rows.push(m);
		else if (Array.isArray(last)) last.push(m);
		else rows.push([m]);
	}
	return rows.map((r) => (Array.isArray(r) && r.length === 1 ? r[0] : r));
}
const kindOf = (m: Message) => {
	const name = m.body.slice(0, m.body.indexOf("\n"));
	if (/^(write|edit|multiedit|notebookedit)$/i.test(name)) return "edit";
	if (/^(bash|shell|powershell)$/i.test(name)) return "run";
	if (/^read$/i.test(name)) return "read";
	return /^(grep|glob|websearch|toolsearch)$/i.test(name) ? "find" : "other";
};
const phrases: Record<string, [string, string]> = {
	read: [tr("leyó 1 archivo"), tr("leyó # archivos")],
	run: [tr("ejecutó 1 comando"), tr("ejecutó # comandos")],
	find: [tr("hizo 1 búsqueda"), tr("hizo # búsquedas")],
	other: [tr("usó 1 herramienta"), tr("usó # herramientas")],
};
const Actions = memo(function Actions({ messages }: { messages: Message[] }) {
	const counts = new Map<string, number>();
	for (const m of messages)
		counts.set(kindOf(m), (counts.get(kindOf(m)) ?? 0) + 1);
	const parts = [...counts].map(([kind, n]) =>
		phrases[kind][n === 1 ? 0 : 1].replace("#", String(n)),
	);
	const last = parts.pop() ?? "";
	const text = parts.length
		? `${parts.join(", ")} ${last.startsWith("hizo") ? "e" : tr("y")} ${last}`
		: last;
	return (
		<details className="actions">
			<summary className="tool">
				{counts.has("run") ? <Terminal /> : <Eye />}
				<span>{text[0].toUpperCase() + text.slice(1)}</span>
				<ChevronRight />
			</summary>
			{messages.map((m) => (
				<Row key={m.seq} message={m} />
			))}
		</details>
	);
});

const tools: [RegExp, string, typeof Eye][] = [
	[/^(write|notebookedit)$/i, tr("Escribir"), FileText],
	[/^(edit|multiedit)$/i, tr("Editar"), PenLine],
	[/^read$/i, tr("Leer"), Eye],
	[/^(bash|shell|powershell)$/i, tr("Ejecutar"), Terminal],
	[/^(grep|glob|websearch|toolsearch)$/i, tr("Buscar"), Search],
];
function Carried({
	block,
	icon: Icon,
}: {
	block: Block;
	icon: typeof QuoteMark;
}) {
	return (
		<details>
			<summary>
				<Icon />
				<span className="clip">{block.label}</span>
			</summary>
			<pre>{block.text}</pre>
		</details>
	);
}
/** The files named with «@» open from the message. */
function Mentions({ text }: { text: string }) {
	return text
		.split(/((?<=^|\s)@(?:"[^"\n]+"|[^\s@"]+\/[^\s@"]+|[^\s@"]+\.\w+))/)
		.map((piece, i) => {
			if (i % 2 === 0) return piece;
			const path = piece.slice(1).replace(/^"|"$|[.,;:)]+$/g, "");
			return (
				<button
					type="button"
					className="named"
					key={i}
					title={trx`Abrir ${path}`}
					onClick={() => void openFile(path, false, undefined, true)}
				>
					{piece}
				</button>
			);
		});
}
/** Something the agent thinks is worth knowing in other tasks. Only a click saves it. */
function Remember({ point }: { point: string }) {
	const workspace = useStore((s) => s.view?.workspace.id);
	const rules = useRules();
	const saved = rules.includes(point.replace(/\s+/g, " ").trim().slice(0, 200));
	if (!workspace) return null;
	return (
		<p className="remember" data-saved={saved}>
			<Sparkle />
			<span>{point}</span>
			{saved ? (
				<small>{tr("En la memoria")}</small>
			) : (
				<button
					type="button"
					className="link"
					disabled={rules.length >= RULES}
					title={
						rules.length >= RULES
							? tr(
									"La memoria del proyecto está llena. Quitá algo en Ajustes › Luma.",
								)
							: tr("Va con las tareas nuevas de este proyecto")
					}
					onClick={() => saveRules(workspace, [...rulesOf(workspace), point])}
				>
					{tr("Recordar")}
				</button>
			)}
		</p>
	);
}
const Row = memo(function Row({ message: m }: { message: Message }) {
	if (m.role === "user") {
		const { text, blocks, pictures, rules } = parse(m.body);
		return (
			<div className="asked">
				<Mentions text={text} />
				{blocks.map((b, i) => (
					<Carried key={`${i}:${b.label}`} block={b} icon={QuoteMark} />
				))}
				{pictures.length > 0 && (
					<p className="sent">
						<Image />
						<span className="clip">{pictures.join(", ")}</span>
					</p>
				)}
				{rules.length > 0 && (
					<Carried
						icon={Sparkle}
						block={{
							label:
								rules.length === 1
									? tr("1 preferencia del proyecto")
									: trx`${rules.length} preferencias del proyecto`,
							lang: "",
							text: rules.join("\n"),
						}}
					/>
				)}
			</div>
		);
	}
	if (m.role === "agent") {
		const { text: said, keep } = closing(m.body);
		const { text, list } = asking(said);
		return (
			<div className="said">
				{text && <Markdown text={text} />}
				{list.length > 0 && <Questions list={list} seq={m.seq} />}
				{keep.map((point) => (
					<Remember key={point} point={point} />
				))}
			</div>
		);
	}
	if (m.role === "error")
		return (
			<p className="failure" role="alert">
				<CircleAlert />
				<span>{fromHost(m.body)}</span>
			</p>
		);
	if (m.role === "usage") {
		const [input, output, cost, , , , sent, , compact] = m.body
			.split("\n")
			.map(Number);
		return (
			<p className="usage meta">
				{compact === 1 && tr("Sesión compactada · ")}
				{!input &&
					!output &&
					!cost &&
					sent > 0 &&
					trx`≈ ${sent.toLocaleString(locale)} tokens de texto enviado`}
				{input + output > 0 &&
					trx`${input.toLocaleString(locale)} tokens de entrada · ${output.toLocaleString(locale)} de salida`}
				{cost > 0 &&
					trx`${input + output > 0 ? tr(" · equivale") : tr("Equivale")} a US$\u00a0${(cost / 1e6).toLocaleString(locale, { maximumFractionDigits: 3 })}`}
			</p>
		);
	}
	const cut = m.body.indexOf("\n");
	const name = m.body.slice(0, cut);
	const [, label, Icon] = tools.find(([r]) => r.test(name)) ?? [
		0,
		name,
		Wrench,
	];
	const detail = m.body.slice(cut + 1);
	const line = m.path ? Number(detail.match(/:(\d+)$/)?.[1] ?? 0) : 0;
	return (
		<div className="tool">
			<Icon />
			<span>{label}</span>
			{m.path ? (
				<button
					type="button"
					className="path clip"
					title={line ? trx`${m.path}, línea ${line}` : m.path}
					onClick={() =>
						void (line
							? navigate({ path: m.path as string, line, column: 1, length: 0 })
							: openFile(m.path as string, false, undefined, true))
					}
				>
					{m.path}
					{line > 0 && <small>:{line}</small>}
				</button>
			) : (
				<code className="clip" title={detail}>
					{detail}
				</code>
			)}
		</div>
	);
});
