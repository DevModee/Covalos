import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import {
	ChevronLeft,
	ChevronRight,
	CircleAlert,
	Eye,
	FilePlus2,
	History,
	MessageSquare,
	Pause,
	PenLine,
	Play,
	RotateCcw,
	Search,
	SquareTerminal,
	UserRound,
	Wrench,
	X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { differ } from "./buffers";
import { FileIcon } from "./FileIcon";
import { tr, trx } from "./i18n";
import { type Frame, ipc, type Replay as Kept, type Message } from "./ipc";
import {
	chosenLook,
	compare,
	extensions,
	fresh,
	language,
	remote,
	syntax,
	taste,
} from "./language";
import { Markdown } from "./Markdown";
import { closing } from "./message";
import { current } from "./prefs";
import { closeReplay, here, restored, useStore } from "./store";
import "./styles/replay.css";

/** What happened, as the conversation recorded it. `step` is the write that can be shown. */
type Moment = {
	message: Message;
	icon: typeof Eye;
	label: string;
	detail: string;
	step: number | null;
};
const kinds: [RegExp, string, typeof Eye][] = [
	[/^write$/i, tr("Escribió"), FilePlus2],
	[/^(edit|multiedit|notebookedit)$/i, tr("Editó"), PenLine],
	[/^read$/i, tr("Leyó"), Eye],
	[/^(bash|shell|powershell)$/i, tr("Ejecutó"), SquareTerminal],
	[/^(grep|glob|websearch|toolsearch)$/i, tr("Buscó"), Search],
];
const name = (path: string) => path.slice(path.lastIndexOf("/") + 1);
function describe(message: Message, step: number | null): Moment {
	const { role, body, path } = message;
	const first = body.split("\n")[0];
	if (role === "user")
		return {
			message,
			step,
			icon: UserRound,
			label: tr("Tu pedido"),
			detail: first,
		};
	if (role === "agent")
		return {
			message,
			step,
			icon: MessageSquare,
			label: "Luma",
			detail: first.replace(/[*`#]/g, ""),
		};
	if (role === "error")
		return {
			message,
			step,
			icon: CircleAlert,
			label: tr("Falló"),
			detail: first,
		};
	const [, label, icon] = kinds.find(([r]) => r.test(first)) ?? [
		0,
		first,
		Wrench,
	];
	const detail = path ? name(path) : body.slice(first.length + 1);
	return { message, step, icon, label, detail };
}
/** The messages of one turn: from what the person asked to what they asked next. */
export function moments(messages: Message[], kept: Kept): Moment[] {
	const steps = new Map(kept.steps.map((s, i) => [s.seq, i]));
	const at = messages.findIndex((m) => steps.has(m.seq));
	if (at < 0) return [];
	let from = at;
	while (from > 0 && messages[from].role !== "user") from--;
	let to = messages.findIndex((m, i) => i > at && m.role === "user");
	if (to < 0) to = messages.length;
	return messages
		.slice(from, to)
		.filter((m) => m.role !== "usage")
		.map((m) => describe(m, steps.get(m.seq) ?? null));
}

const still = () =>
	current().motion === "off" ||
	matchMedia("(prefers-reduced-motion: reduce)").matches;

export default function Replay({
	thread,
	turn,
}: {
	thread: string;
	turn: string;
}) {
	const messages = useStore((s) => s.messages);
	const tabs = useStore((s) => s.tabs);
	const box = useRef<HTMLDialogElement>(null);
	const list = useRef<HTMLOListElement>(null);
	const [kept, keep] = useState<Kept | null>(null);
	const [at, go] = useState({ pos: 0, write: false });
	const [playing, play] = useState(false);
	const [speed, setSpeed] = useState(1);
	const [frame, show] = useState<{ step: number; data: Frame } | null>(null);
	const [done, finish] = useState(true);
	const [busy, setBusy] = useState(false);
	const [note, tell] = useState<{ text: string; bad: boolean } | null>(null);
	const frames = useRef(new Map<number, Frame>());
	useEffect(() => {
		box.current?.showModal();
		here((e) => ipc.replay(e, thread, turn)).then(
			(data) => data && keep(data),
			(e) => tell({ text: String(e), bad: true }),
		);
	}, [thread, turn]);
	const all = useMemo(
		() => (kept && messages ? moments(messages, kept) : []),
		[kept, messages],
	);
	const last = all.length - 1;
	const now = all[at.pos];
	// How many writes had landed at this moment.
	const count = all
		.slice(0, at.pos + 1)
		.reduce((n, m) => (m.step === null ? n : m.step + 1), 0);
	const step = now?.step ?? null;
	useEffect(() => {
		if (step === null) return;
		let live = true;
		const put = (data: Frame) => {
			frames.current.set(step, data);
			if (live) show({ step, data });
		};
		const known = frames.current.get(step);
		if (known) put(known);
		else
			here((e) => ipc.frame(e, thread, turn, step)).then(
				(data) => data && put(data),
				(e) => {
					if (!live) return;
					tell({ text: String(e), bad: true });
					finish(true);
				},
			);
		return () => {
			live = false;
		};
	}, [thread, turn, step]);
	const move = useCallback(
		(pos: number, write = false) => {
			const next = Math.max(0, Math.min(last, pos));
			go({ pos: next, write });
			finish(!write || all[next]?.step == null);
			tell(null);
		},
		[all, last],
	);
	useEffect(() => {
		if (!playing || !done || !now) return;
		if (at.pos >= last) return play(false);
		const length = now.step === null ? now.message.body.length : 0;
		const wait = Math.min(3800, 900 + length * 11) / speed;
		const timer = setTimeout(() => move(at.pos + 1, true), wait);
		return () => clearTimeout(timer);
	}, [playing, done, now, at.pos, last, speed, move]);
	useEffect(() => {
		list.current
			?.querySelector(`[data-pos="${at.pos}"]`)
			?.scrollIntoView({ block: "nearest" });
	}, [at.pos]);
	const toggle = () => {
		if (!playing && at.pos >= last) move(0);
		play(!playing);
	};
	const pick = (pos: number) => {
		play(false);
		move(pos);
	};
	const dirty = tabs.find(
		(t) =>
			(t.dirty || t.conflict) && kept?.steps.some((s) => s.path === t.path),
	);
	async function rewind() {
		play(false);
		setBusy(true);
		try {
			const paths = await here((e) => ipc.rewind(e, thread, turn, count));
			if (!paths) return;
			await restored(paths);
			tell({
				bad: false,
				text: paths.length
					? trx`Listo: ${paths.length === 1 ? name(paths[0]) : trx`${paths.length} archivos`} como en este paso. Podés moverte a otro y volver a aplicarlo.`
					: tr("Los archivos ya están como en este paso."),
			});
		} catch (e) {
			tell({ text: String(e), bad: true });
		} finally {
			setBusy(false);
		}
	}
	const shown = step !== null && frame?.step === step ? frame : null;
	return (
		<dialog
			ref={box}
			className="replay"
			aria-label={tr("Repetir el turno")}
			onClose={closeReplay}
			onKeyDown={(e) => {
				if (e.key !== " " || (e.target as Element).closest("button, input"))
					return;
				e.preventDefault();
				toggle();
			}}
		>
			<header>
				<History />
				<h2>{tr("Repetir el turno")}</h2>
				<small>
					{now ? trx`Paso ${at.pos + 1} de ${all.length}` : tr("Abriendo…")}
				</small>
				<button
					type="button"
					className="icon"
					aria-label={tr("Cerrar")}
					onClick={() => box.current?.close()}
				>
					<X />
				</button>
			</header>
			<div className="replay-body">
				<ol ref={list} aria-label={tr("Pasos del turno")}>
					{all.map((m, i) => (
						<li key={m.message.seq}>
							<button
								type="button"
								data-pos={i}
								data-past={i < at.pos}
								aria-current={i === at.pos ? "step" : undefined}
								onClick={() => pick(i)}
							>
								<m.icon />
								<span>
									<b>{m.label}</b>
									<small className="clip">{m.detail}</small>
								</span>
							</button>
						</li>
					))}
				</ol>
				<section aria-live="off">
					{now && step !== null ? (
						<>
							<p className="replay-file" title={now.message.path ?? ""}>
								<FileIcon name={name(now.message.path ?? "")} />
								<span className="clip">{now.message.path}</span>
								<small>
									{shown?.data.before === null
										? tr("Archivo nuevo")
										: shown?.data.after === null
											? tr("Eliminado")
											: ""}
								</small>
							</p>
							{shown && (
								<Code
									key={now.message.path}
									path={now.message.path ?? ""}
									frame={shown.data}
									write={at.write}
									playing={playing}
									speed={speed}
									onEnd={() => finish(true)}
								/>
							)}
						</>
					) : (
						now && (
							<div className="replay-said" data-role={now.message.role}>
								{now.message.role === "agent" ? (
									<Markdown text={closing(now.message.body).text} />
								) : now.message.role === "tool" ? (
									<>
										<strong>{now.label}</strong>
										<pre>
											{now.message.path ??
												now.message.body.slice(
													now.message.body.indexOf("\n") + 1,
												)}
										</pre>
										<small>
											{/^(Escribió|Editó)$/.test(now.label)
												? tr(
														"Este cambio no se aplicó o no quedó una copia para mostrarlo.",
													)
												: tr(
														"La conversación guarda la acción, no lo que devolvió.",
													)}
										</small>
									</>
								) : (
									<p>{now.message.body}</p>
								)}
							</div>
						)
					)}
				</section>
			</div>
			{(note || kept?.cut) && (
				<p
					className="replay-note"
					data-bad={note?.bad ?? false}
					role={note?.bad ? "alert" : "status"}
				>
					{note?.text ??
						tr(
							"El turno escribió más de lo que se guarda: faltan los últimos pasos.",
						)}
				</p>
			)}
			<footer>
				<button
					type="button"
					className="icon"
					aria-label={tr("Paso anterior")}
					title={tr("Paso anterior")}
					disabled={at.pos <= 0}
					onClick={() => pick(at.pos - 1)}
				>
					<ChevronLeft />
				</button>
				<button
					type="button"
					className="button primary replay-play"
					aria-label={playing ? tr("Pausar") : tr("Reproducir")}
					title={trx`${playing ? tr("Pausar") : tr("Reproducir")} (Espacio)`}
					disabled={!all.length}
					onClick={toggle}
				>
					{playing ? <Pause /> : <Play />}
				</button>
				<button
					type="button"
					className="icon"
					aria-label={tr("Paso siguiente")}
					title={tr("Paso siguiente")}
					disabled={at.pos >= last}
					onClick={() => {
						play(false);
						move(at.pos + 1, true);
					}}
				>
					<ChevronRight />
				</button>
				<input
					type="range"
					aria-label={tr("Momento del turno")}
					min={0}
					max={Math.max(0, last)}
					value={at.pos}
					style={{ "--at": last > 0 ? at.pos / last : 0 } as never}
					onChange={(e) => pick(Number(e.target.value))}
				/>
				<fieldset className="segmented" aria-label={tr("Velocidad")}>
					{[1, 2, 4].map((n) => (
						<button
							type="button"
							key={n}
							aria-pressed={speed === n}
							onClick={() => setSpeed(n)}
						>
							{n}×
						</button>
					))}
				</fieldset>
				<button
					type="button"
					className="button"
					disabled={busy || !kept?.steps.length || !!dirty}
					title={
						dirty
							? trx`Guardá o descartá primero lo que escribiste en ${name(dirty.path)}.`
							: tr(
									"Deja los archivos de este turno como estaban en este paso. No toca los demás ni lo que cambiaste después.",
								)
					}
					onClick={() => void rewind()}
				>
					<RotateCcw />
					{count === 0 ? tr("Volver al inicio") : tr("Volver a este paso")}
				</button>
			</footer>
		</dialog>
	);
}

/** The real text before and after one write. Playing types what changed. */
function Code({
	path,
	frame,
	write,
	playing,
	speed,
	onEnd,
}: {
	path: string;
	frame: Frame;
	write: boolean;
	playing: boolean;
	speed: number;
	onEnd: () => void;
}) {
	const host = useRef<HTMLDivElement>(null);
	const view = useRef<EditorView | null>(null);
	const typed = useRef<{ frame: Frame | null; n: number }>({
		frame: null,
		n: 0,
	});
	const end = useRef(onEnd);
	end.current = onEnd;
	const before = frame.before ?? "";
	const after = frame.after ?? "";
	useEffect(() => {
		if (!host.current) return;
		const v = new EditorView({
			parent: host.current,
			state: EditorState.create({
				extensions: [
					extensions(path),
					EditorState.readOnly.of(true),
					EditorView.editable.of(false),
				],
			}),
		});
		v.dispatch({ effects: taste.reconfigure(chosenLook(v.state)) });
		view.current = v;
		void language(path).then((ext) => {
			if (view.current === v) v.dispatch({ effects: syntax.reconfigure(ext) });
		});
		return () => {
			view.current = null;
			v.destroy();
		};
	}, [path]);
	useEffect(() => {
		const v = view.current;
		if (!v) return;
		const edit = differ(before, after);
		const added = after.slice(edit.from, edit.to);
		const state = typed.current;
		const place = (n: number) => {
			const text =
				n < added.length
					? before.slice(0, edit.from) +
						added.slice(0, n) +
						before.slice(edit.old)
					: after;
			const change = differ(v.state.doc.toString(), text);
			const caret = edit.from + n;
			v.dispatch({
				changes: {
					from: change.from,
					to: change.old,
					insert: text.slice(change.from, change.to),
				},
				effects: [
					fresh.of({ from: edit.from, to: caret, writing: true }),
					EditorView.scrollIntoView(caret, { y: "nearest", yMargin: 60 }),
				],
				annotations: remote.of(true),
			});
		};
		if (state.frame !== frame) {
			state.frame = frame;
			state.n = write && !still() ? 0 : added.length;
			v.dispatch({ effects: compare.reconfigure([]) });
			place(state.n);
		}
		let live = true;
		const rest = () => {
			end.current();
			// At rest it also shows what was there before.
			void import("@codemirror/merge").then(({ unifiedMergeView }) => {
				if (live && view.current === v)
					v.dispatch({
						effects: compare.reconfigure(
							unifiedMergeView({ original: before, mergeControls: false }),
						),
					});
			});
		};
		if (state.n >= added.length) {
			rest();
			return () => {
				live = false;
			};
		}
		// A long file does not take longer than a few seconds.
		const pace = Math.max(0.09, added.length / 4200) * speed;
		let frameId = 0;
		let past = 0;
		const tick = (time: number) => {
			const passed = past ? Math.min(50, time - past) : 16;
			past = time;
			state.n = Math.min(
				added.length,
				state.n + Math.max(1, Math.round(passed * pace)),
			);
			place(state.n);
			if (state.n < added.length) frameId = requestAnimationFrame(tick);
			else rest();
		};
		// Stepping by hand types too. Only pausing a reproduction stops it.
		if (playing || !state.n) frameId = requestAnimationFrame(tick);
		return () => {
			live = false;
			cancelAnimationFrame(frameId);
		};
	}, [frame, before, after, write, playing, speed]);
	return <div className="editor replay-code" ref={host} />;
}
