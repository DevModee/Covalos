import {
	ArrowUp,
	AtSign,
	Eye,
	FileText,
	FoldVertical,
	MessageCircleQuestionMark,
	Paperclip,
	PenLine,
	TextQuote as QuoteMark,
	Sparkle,
	Split,
	Square,
	X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useMood } from "./App";
import { splitTask } from "./assist/plan";
import { type Attachment, attach } from "./attach";
import { useBoard, verification } from "./checks";
import { short } from "./format";
import { Gauge, LowQuota } from "./Gauge";
import { tr, trx } from "./i18n";
import { comboOf, readable } from "./keys";
import { Luma } from "./Luma";
import { useMention } from "./Mention";
import { Models } from "./Models";
import { compose, parse } from "./message";
import { Nudge } from "./Nudge";
import { useNext, useWeight } from "./next";
import { reflect, useAim, useAway, useNudge, useRules } from "./presence";
import { useQuotas } from "./quota";
import {
	branch,
	dropQuote,
	get,
	openSettings,
	readsOnly,
	selection,
	send,
	setPrefs,
	stir,
	stop,
	useStore,
} from "./store";

export type Draft = { text: string; files: Attachment[] };
export const empty: Draft = { text: "", files: [] };

export function Composer({
	draft,
	starter,
	setDraft,
	running,
	home,
}: {
	draft: Draft;
	/** What a new conversation starts with, already written. */
	starter: string;
	setDraft: (patch: (old: Draft) => Draft | null) => void;
	running: boolean;
	home: boolean;
}) {
	const { text, files } = draft;
	const setText = (value: string) => setDraft((d) => ({ ...d, text: value }));
	const away = useAway();
	const providers = useStore((s) => s.providers);
	const fork = useStore((s) => s.fork);
	const chosen = useStore((s) => s.fork?.provider ?? s.prefs.provider);
	const thread = useStore((s) => s.threads.find((t) => t.id === s.thread));
	const mood = useMood();
	const nudge = useNudge();
	const aim = useAim(nudge);
	const rules = useRules();
	const [plain, setPlain] = useState(false);
	const [busy, setBusy] = useState(false);
	const [over, setOver] = useState(false);
	const [refused, setRefused] = useState("");
	const [loads, setLoads] = useState(0);
	const reading = loads > 0;
	const [wanted, setWanted] = useState(false);
	const box = useRef<HTMLTextAreaElement>(null);
	const chooser = useRef<HTMLInputElement>(null);
	const enter = useStore((s) => s.prefs.enter);
	const quote = useStore((s) => s.quote);
	const reads = useStore(readsOnly);
	const ask = useStore((s) => s.prefs.ask);
	const [refusedTip, refuseTip] = useState("");
	const weight = useWeight(thread);
	// It goes with this message only, unless the person says otherwise.
	const [lean, setLean] = useState<boolean | null>(null);
	const enabled = useStore((s) => s.prefs.splitTasks);
	const previous = useStore(
		(s) => s.messages?.findLast((m) => m.role === "user")?.body ?? "",
	);
	useBoard();
	useQuotas();
	const result = thread && verification(thread.id);
	const tip = useNext(!home && !running, result);
	const next = text || tip === refusedTip ? "" : tip;
	const done =
		!!result &&
		!result.stale &&
		!result.stopped &&
		!result.pending &&
		!result.issues.length &&
		result.passed > 0 &&
		result.passed === result.total;
	const previousText = useMemo(() => parse(previous).text, [previous]);
	const split =
		!running &&
		!quote &&
		!files.length &&
		splitTask(thread, text, previousText, enabled, done);
	const [separate, setSeparate] = useState<boolean | null>(null);
	const fresh = !!split && (separate ?? split.auto);
	const compact = !fresh && !!weight && !running && (lean ?? weight.auto);
	useEffect(() => {
		setLean(null);
		setSeparate(null);
		setPlain(false);
	}, [thread?.id, fork?.from]);
	useEffect(() => {
		if (!text.trim()) setSeparate(null);
	}, [text]);
	const untouched = !!starter && text === starter;
	// One batch after another, so the limits count what the previous one brought.
	const queue = useRef(Promise.resolve());
	const held = useRef(files);
	held.current = files;
	const mention = useMention(box, text, setText);
	useEffect(() => {
		if (!quote) return;
		const { hint } = quote;
		const said = box.current?.value.trim();
		if (hint && !said) setText(hint);
		else if (hint && said === starter) setText(`${starter}\n\n${hint}`);
		box.current?.focus();
	}, [quote]);
	const provider = thread?.provider ?? chosen;
	useStore((s) => s.extensions);
	useStore((s) => s.models[provider]);
	const request =
		starter && text.startsWith(starter)
			? text.slice(starter.length).trim()
			: text;
	const choice = selection(
		get(),
		provider,
		request,
		!!files.length || !!quote,
		fresh,
		compact,
		ask,
	);
	const ready = providers.find((p) => p.key === provider)?.ready ?? false;
	const can = ready && !running && !busy && !!text.trim();
	useEffect(() => {
		// The starting message is there from the beginning: it never takes the focus from anyone.
		if (untouched) box.current?.setSelectionRange(text.length, text.length);
		else if (text && document.activeElement !== box.current)
			box.current?.focus();
	}, [text, untouched]);
	// They go once, with the first message: the agent remembers them for the rest of the task.
	const carried = (home || fresh) && !fork && !plain ? rules : [];
	const whole = () =>
		compose({
			text:
				fresh && starter && !text.trim().startsWith(starter)
					? `${starter}\n\n${text.trim()}`
					: text.trim(),
			blocks: [
				...(quote ? [quote] : []),
				...files.flatMap((f) =>
					f.kind === "text"
						? [{ label: f.name, lang: f.lang, text: f.text }]
						: [],
				),
			],
			pictures: files.flatMap((f) => (f.kind === "image" ? [f.name] : [])),
			rules: carried,
		});
	function add(list: File[]) {
		if (!list.length) return;
		setLoads((n) => n + 1);
		queue.current = queue.current.then(async () => {
			const { added, problem } = await attach(list, held.current);
			held.current = [...held.current, ...added];
			if (added.length)
				setDraft((d) => ({ ...d, files: [...d.files, ...added] }));
			setRefused(problem);
			setLoads((n) => n - 1);
			box.current?.focus();
		});
	}
	async function submit() {
		if (!can) return;
		// What is still being read goes too: the message leaves when it is ready.
		if (reading) return setWanted(true);
		setBusy(true);
		mention.close();
		const sent = whole();
		const images = files.flatMap((f) =>
			f.kind === "image" ? [{ media: f.media, data: f.data }] : [],
		);
		if (await send(sent, images, compact, ask, fresh)) {
			setDraft(() => null);
			setLean(null);
			dropQuote();
			setPlain(false);
			setRefused("");
			void reflect(sent);
		}
		setBusy(false);
	}
	useEffect(() => {
		if (reading || !wanted) return;
		setWanted(false);
		if (!refused) void submit();
	}, [reading, wanted]);
	return (
		<form
			className="composer"
			data-over={over}
			onSubmit={(e) => {
				e.preventDefault();
				void submit();
			}}
			onDragOver={(e) => {
				if (!e.dataTransfer.types.includes("Files")) return;
				e.preventDefault();
				e.dataTransfer.dropEffect = "copy";
				setOver(true);
			}}
			onDragLeave={(e) => {
				if (!e.currentTarget.contains(e.relatedTarget as Node | null))
					setOver(false);
			}}
			onDrop={(e) => {
				setOver(false);
				if (!e.dataTransfer.files.length) return;
				e.preventDefault();
				add([...e.dataTransfer.files]);
			}}
		>
			{!home && (
				<div className="perch" data-away={away} data-stage="luma">
					<Nudge finding={text.trim() ? null : nudge} />
					<Luma mood={mood} size={40} watch down={!!text} aim={aim} />
				</div>
			)}
			{mention.list}
			{(quote ||
				files.length > 0 ||
				carried.length > 0 ||
				untouched ||
				reads ||
				split ||
				(weight && !running)) && (
				<div className="carried">
					{split && (
						<div className="quote" data-kind="split" data-on={fresh}>
							<Split />
							<button
								type="button"
								className="clip"
								aria-pressed={fresh}
								title={
									fresh
										? tr(
												"Conserva el chat actual y envía el pedido sin su historial. Tocá para seguir acá.",
											)
										: tr(
												"Abrir otro chat solo con el pedido y las preferencias del proyecto.",
											)
								}
								onClick={() => setSeparate(!fresh)}
							>
								{fresh
									? tr("Nuevo chat al enviar")
									: tr("Separar en otro chat")}
							</button>
						</div>
					)}
					{weight && !running && !fresh && (
						<div className="quote" data-kind="lean" data-on={compact}>
							<FoldVertical />
							<button
								type="button"
								className="clip"
								aria-pressed={compact}
								title={
									compact
										? tr(
												"Sigue con lo esencial: el pedido, los archivos y los últimos mensajes. Tocá para mandar todo.",
											)
										: trx`Contexto ${weight.estimated ? "estimado" : "actual"} de ${short(weight.held)} tokens. Se conserva el historial.`
								}
								onClick={() => setLean(!compact)}
							>
								{compact
									? trx`Compacta al enviar · ${weight.estimated ? "≈ " : ""}${short(weight.held)} en contexto`
									: tr("Compactar con este mensaje")}
							</button>
						</div>
					)}
					{reads && (
						<div
							className="quote"
							data-kind="reads"
							title={tr(
								"Para no pisar los cambios de la otra tarea. Cuando termine, esta rama puede editar.",
							)}
						>
							<Eye />
							<span className="clip">
								{tr("Solo lee mientras la otra trabaja")}
							</span>
						</div>
					)}
					{untouched && (
						<div className="quote" data-kind="starter">
							<PenLine />
							<button
								type="button"
								className="clip"
								title={tr("Cambiar el mensaje inicial")}
								onClick={() => openSettings("chat")}
							>
								{tr("Mensaje inicial")}
							</button>
							<button
								type="button"
								className="icon"
								aria-label={tr("Quitar el mensaje inicial de este chat")}
								title={tr("Quitarlo de este chat")}
								onClick={() => {
									setText("");
									box.current?.focus();
								}}
							>
								<X />
							</button>
						</div>
					)}
					{quote && (
						<div className="quote">
							<QuoteMark />
							<span className="clip" title={quote.text}>
								{quote.label}
							</span>
							<button
								type="button"
								className="icon"
								aria-label={tr("Quitar el fragmento")}
								onClick={dropQuote}
							>
								<X />
							</button>
						</div>
					)}
					{files.map((f) => (
						<div className="quote" key={f.id} data-kind={f.kind}>
							{f.kind === "image" ? (
								<img src={`data:${f.media};base64,${f.data}`} alt="" />
							) : (
								<FileText />
							)}
							<span className="clip" title={f.name}>
								{f.name}
							</span>
							<button
								type="button"
								className="icon"
								aria-label={trx`Quitar ${f.name}`}
								onClick={() =>
									setDraft((d) => ({
										...d,
										files: d.files.filter((o) => o.id !== f.id),
									}))
								}
							>
								<X />
							</button>
						</div>
					))}
					{carried.length > 0 && (
						<div className="quote" data-kind="rules">
							<Sparkle />
							<button
								type="button"
								className="clip"
								title={trx`Van con esta tarea:\n${carried.map((r) => `- ${r}`).join("\n")}`}
								onClick={() => openSettings("luma")}
							>
								{carried.length === 1
									? "1 preferencia"
									: `${carried.length} preferencias`}
							</button>
							<button
								type="button"
								className="icon"
								aria-label={tr("No usar las preferencias en esta tarea")}
								title={tr("No usarlas en esta tarea")}
								onClick={() => setPlain(true)}
							>
								<X />
							</button>
						</div>
					)}
				</div>
			)}
			{refused && (
				<p className="refused" role="alert">
					{refused}
				</p>
			)}
			<div className="writing">
				<textarea
					ref={box}
					rows={1}
					value={text}
					// What is typed while the message leaves would go with it.
					readOnly={busy}
					aria-label={tr("Tarea para Luma")}
					aria-autocomplete="list"
					aria-controls={mention.list ? "mention" : undefined}
					aria-activedescendant={mention.current}
					placeholder={
						next ||
						(fork
							? tr("Preguntá aparte con el contexto de la principal")
							: ask
								? tr("Contá qué querés: Luma pregunta lo que falte y lo hace")
								: home
									? tr("Pedile a Luma lo que necesites. @ nombra archivos")
									: running
										? tr("Escribí y bifurcá para preguntar aparte")
										: tr("Seguí con la tarea"))
					}
					onChange={(e) => {
						setText(e.target.value);
						stir();
						setRefused("");
						mention.look();
					}}
					onSelect={mention.look}
					onBlur={mention.close}
					onPaste={(e) => {
						const pasted = [...e.clipboardData.files];
						if (!pasted.length || e.clipboardData.types.includes("text/plain"))
							return;
						e.preventDefault();
						add(pasted);
					}}
					onKeyDown={(e) => {
						if (e.nativeEvent.isComposing) return;
						if (!e.shiftKey && !e.ctrlKey && mention.key(e.key)) {
							e.preventDefault();
							e.stopPropagation();
							return;
						}
						if (next && !e.shiftKey && !e.ctrlKey && !e.altKey) {
							if (e.key === "Tab") {
								e.preventDefault();
								setText(next);
								return;
							}
							if (e.key === "Escape") {
								e.preventDefault();
								refuseTip(next);
								return;
							}
						}
						const send =
							enter === "ctrl" ? e.ctrlKey || e.metaKey : !e.shiftKey;
						if (e.key === "Enter" && send) {
							e.preventDefault();
							void submit();
						}
					}}
				/>
				{next && (
					<button
						type="button"
						className="take"
						aria-label={trx`Escribir la sugerencia: ${next}`}
						title={tr("Escribir la sugerencia")}
						onClick={() => setText(next)}
					>
						<kbd>Tab</kbd>
					</button>
				)}
			</div>
			<LowQuota provider={provider} writing={!!text.trim()} />
			<div className="bar">
				<input
					ref={chooser}
					type="file"
					multiple
					hidden
					onChange={(e) => {
						add([...(e.target.files ?? [])]);
						e.target.value = "";
					}}
				/>
				<button
					type="button"
					className="icon"
					aria-label={tr("Adjuntar archivos o imágenes")}
					title={tr("Adjuntar archivos o imágenes")}
					onClick={() => chooser.current?.click()}
				>
					<Paperclip />
				</button>
				<button
					type="button"
					className="icon mention-button"
					aria-label={tr("Nombrar un archivo del proyecto")}
					title={tr("Nombrar un archivo (@)")}
					onMouseDown={(e) => e.preventDefault()}
					onClick={mention.start}
				>
					<AtSign />
				</button>
				<button
					type="button"
					className="icon ask-button"
					aria-pressed={ask}
					aria-label={tr("Preguntar antes de hacer")}
					title={
						ask
							? tr(
									"Preguntar antes: activado. Luma pregunta lo que falte y después lo hace completo.",
								)
							: tr(
									"Preguntar antes: Luma pregunta lo que falte y después lo hace completo.",
								)
					}
					onMouseDown={(e) => e.preventDefault()}
					onClick={() => setPrefs({ ask: !ask })}
				>
					<MessageCircleQuestionMark />
				</button>
				{thread && (
					<button
						type="button"
						className="icon branch-button"
						data-ready={running && !!text.trim()}
						aria-label={tr("Bifurcar la conversación")}
						title={`${running ? tr("Preguntar aparte sin interrumpir") : tr("Bifurcar: otra conversación con este contexto")} (${readable(comboOf("branch"))})`}
						onClick={() => {
							setDraft(() => null);
							branch(thread.id, text);
						}}
					>
						<Split />
					</button>
				)}
				<Gauge
					fresh={fresh}
					guide={choice.guide}
					provider={provider}
					draft={text.trim() ? whole().length : (quote?.text.length ?? 0)}
				/>
				<Models choice={choice} />
				{running && thread ? (
					<button
						type="button"
						className="button send"
						aria-label={tr("Detener")}
						title={tr("Detener")}
						onClick={() => void stop(thread.id)}
					>
						<Square />
					</button>
				) : (
					<button
						type="submit"
						className="button primary send"
						aria-label={tr("Enviar")}
						title={trx`Enviar (${enter === "ctrl" ? "Ctrl+Enter" : "Enter"})`}
						disabled={!can}
					>
						<ArrowUp />
					</button>
				)}
			</div>
		</form>
	);
}
