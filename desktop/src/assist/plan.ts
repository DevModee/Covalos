import { tr } from "../i18n.ts";
import type { Message, Model, Thread } from "../ipc";
import type { Prefs } from "../prefs";

/** These decisions run locally. No classifier call, cross-provider fallback or paid retry. */
export type Profile = "save" | "balanced" | "quality";
export type Skill = "debug" | "test" | "verify" | "handoff" | "clarify";
export const skillNames: Record<Skill, string> = {
	debug: tr("Diagnóstico"),
	test: tr("Pruebas de comportamiento"),
	verify: tr("Verificación"),
	handoff: tr("Continuidad"),
	clarify: tr("Aclarar el pedido"),
};
export type Guide = {
	profile: Profile;
	skills: Skill[];
	manual?: { id: string; instructions: string };
	map: boolean;
	facts: string[];
	inputLimit: number;
	turnMinutes: number;
	tidy?: { trim: boolean; finalLine: boolean };
};
const fold = (s: string) =>
	s.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
const failure =
	/\b(error(es)?|bug|falla\w*|fallo\w*|romp\w*|crash\w*|broken|fails?|failed|no (funciona|anda|abre|guarda|carga|compila)|regresi\w*|depura\w*|debug\w*)\b/;
const complex =
	/\b(arquitectura|architecture|migr\w+|seguridad|security|autentic\w+|auth\w*|permiso\w*|pagos?|payment\w*|concurren\w*|race|deadlock|cifrad\w+|produccion|production|base de datos|database|refactor\w*|rendimiento|performance|vulnerab\w*|integracion|integrate|todo el proyecto)\b/;
const simple =
	/\b(textos?|labels?|etiqueta|color\w*|titulo|title|boton|button|ortografia|typo|comentario|comment|renombr\w+|rename|traduc\w+|resumi\w*|summari\w*|formato|format|explica\w*|explain|hola)\b/;
const change =
	/\b(crea\w*|agrega\w*|anadi\w*|implement\w*|arm[ae]\w*|construi\w*|correg\w*|arregl\w*|cambia\w*|modifica\w*|hac[eé]\w*|fix|build|add|create|update|write|edit\w*|remove|borr\w*|elimina\w*|guard\w*|proba\w*|test\w*)\b/;
const question =
	/^(?:¿|como\b|que\b|por que\b|cual\b|donde\b|explica\w*\b|consulta\b|how\b|why\b|what\b|where\b|explain\b)/;
const splitPrefix =
	/^(?:otra cosa|otro tema|nueva tarea|tarea (?:nueva|independiente)|cambiando de tema|consulta (?:aparte|independiente)|nuevo chat|new (?:task|topic|chat)|unrelated question)\b[\s,:.¡!–—-]*/;
const follows =
	/\b(eso|esto|anterior|mismo|mismo problema|segui|continua\w*|ademas|tambien|de nuevo|reintenta\w*|otra vez|previous|again|same|continue|that|also)\b/;
export function intent(text: string, retry = false, extra = false) {
	const value = fold(text.trim());
	const task = value.replace(splitPrefix, "");
	const debug = failure.test(task);
	const critical = complex.test(task) || retry || extra || task.length > 1200;
	const light =
		!critical &&
		!debug &&
		task.length < 220 &&
		!follows.test(task) &&
		simple.test(task);
	const explicitRead =
		/\b(solo (leer|lee|lectura|consulta|analiza|revisa)|sin (editar|modificar|cambiar|escribir|tocar|hacer cambios)|no (edites|toques|modifiques|cambies|escribas|hagas cambios)|read[ -]only|(?:do not|don't) (edit|modify|change|write))\b/.test(
			task,
		);
	const read = explicitRead || (question.test(task) && !change.test(task));
	const edit = !read && (change.test(task) || debug);
	return { debug, critical, light, read, edit, explicitRead };
}

/** Stay with the selected provider. A manual choice always takes priority over heuristics. */
export function route(
	prefs: Prefs,
	provider: string,
	models: Model[] | undefined,
	request: ReturnType<typeof intent>,
	low = false,
) {
	const selected = models?.find((m) => m.id === prefs.models[provider]);
	const normal = models?.find((m) => m.isDefault) ?? models?.[0];
	const fixed = models?.length
		? !!selected || !!normal?.efforts.includes(prefs.efforts[provider])
		: !!(prefs.models[provider] || prefs.efforts[provider]);
	let model = selected ?? normal;
	let effort = prefs.efforts[provider];
	if (!fixed && models?.length) {
		const allowed = models.filter((m) => !m.more);
		const find = (r: RegExp) =>
			allowed.find((m) => r.test(fold(`${m.id} ${m.name}`)));
		const small = find(/\b(haiku|mini|nano|flash|sol)\b/);
		const medium = find(/\bsonnet\b/);
		const strong = allowed.find(
			(m) =>
				/\b(opus|pro|astra)\b/.test(fold(`${m.id} ${m.name}`)) && m !== small,
		);
		const hard = request.critical || prefs.profile === "quality";
		const light = request.light && !hard;
		if (hard) model = strong ?? normal;
		else if (light) model = small ?? medium ?? normal;
		else if (!request.debug && (low || prefs.profile === "save"))
			model = medium ?? normal;
		const prefer = hard
			? ["high", "xhigh", "max", "ultra", "medium"]
			: light
				? ["low", "minimal", "medium"]
				: ["medium", "high"];
		effort = prefer.find((e) => model?.efforts.includes(e)) ?? "";
	}
	return {
		model,
		id: (models?.length ? model?.id : prefs.models[provider]) || null,
		effort:
			(!model || model.efforts.includes(effort) ? effort : "") ||
			model?.defaultEffort ||
			null,
		auto: !fixed,
	};
}

export function skills(
	enabled: boolean,
	request: ReturnType<typeof intent>,
	ask: boolean,
	edits: boolean,
	handoff: boolean,
): Skill[] {
	if (!enabled) return [];
	const selected: Skill[] = [];
	if (handoff) selected.push("handoff");
	if (ask) selected.push("clarify");
	if (request.debug) selected.push("debug");
	if (edits && request.edit) {
		if (!request.light && !request.read) selected.push("test");
		selected.push("verify");
	}
	return selected;
}

export type Pressure = {
	held: number;
	size: number;
	estimated: boolean;
	reused?: boolean;
};
export const recentCache = 5 * 60_000;
/** Never count aggregate billing or cached input as the active window. Old records have 3 or 5 fields. */
export function pressure(messages: Message[]): Pressure {
	let bytes = 0;
	for (let i = messages.length - 1; i >= 0; --i) {
		const m = messages[i];
		if (m.role === "usage") {
			const [, , , held, size, estimate, , cached] = m.body
				.split("\n")
				.map(Number);
			if (held > 0 || estimate > 0)
				return {
					held: (held || estimate) + Math.ceil(bytes / 3),
					size: size || 0,
					estimated: !held || bytes > 0,
					...(held && size && cached > 0 ? { reused: true } : {}),
				};
		} else if (m.role !== "error") bytes += m.body.length;
	}
	return { held: Math.ceil(bytes / 3), size: 0, estimated: true };
}
const thresholds = {
	save: [32000, 0.42, 18000],
	balanced: [80000, 0.6, 36000],
	quality: [120000, 0.75, 60000],
} as const;
export function heavy(
	p: Pressure,
	profile: Profile,
	updated: number,
	now = Date.now(),
) {
	const [absolute, ratio, cold] = thresholds[profile];
	// Delay only the soft threshold after observed cache reuse. Never relax window pressure.
	const warm = p.reused && now - updated < recentCache;
	return (
		p.held >= absolute * (warm ? 1.25 : 1) ||
		(p.size > 0 && p.held >= p.size * ratio) ||
		(now - updated > 3600000 && p.held >= cold)
	);
}
const words = (s: string) =>
	new Set(
		(fold(s).match(/[a-z0-9_]{4,}/g) ?? []).filter(
			(w) =>
				!/^(para|quiero|como|esta|este|donde|cuando|puedes|podes|with|from|that|this|hace|cambia|hacer|ahora|necesito|dame|agrega|crea|build|create|implementa)$/.test(
					w,
				),
		),
	);
// Independent feature areas are only a signal after the previous work is finished.
const areas = [
	/\b(carrito|pedido\w*|coupon\w*|cupon\w*|precio\w*|devoluc\w*|checkout|factura\w*|cart)\b/,
	/\b(login|sesion|registro|auth\w*|autentic\w*|contrasena\w*)\b/,
	/\b(mapa\w*|geolocaliz\w*|ubicacion\w*|maps?)\b/,
	/\b(chat\w*|mensaj\w*|notific\w*|inbox)\b/,
	/\b(colores?|paleta|tema\w*|theme|tipografia)\b/,
	/\b(despliegue|deploy\w*|docker\w*|pipeline\w*|ci)\b/,
	/\b(estadistic\w*|metric\w*|analitica|dashboard|graficos?)\b/,
];
function unrelated(a: string, b: string) {
	const before = areas.filter((r) => r.test(a)),
		after = areas.filter((r) => r.test(b));
	return before.length === 1 && after.length === 1 && before[0] !== after[0];
}
/** Clear separation is automatic. For weaker signals offer the switch and leave it off. */
export function splitTask(
	thread: Thread | undefined,
	text: string,
	previous: string,
	enabled: boolean,
	finished = false,
) {
	if (!thread || !enabled || thread.status !== "done" || !previous) return null;
	const value = fold(text.trim());
	if (!value || value.length > 1800) return null;
	if (splitPrefix.test(value) && value.replace(splitPrefix, "").length > 3)
		return { auto: true };
	if (follows.test(value)) return null;
	const before = words(previous),
		next = words(value);
	if (next.size < 2 || before.size < 2 || [...next].some((w) => before.has(w)))
		return null;
	if (change.test(value) || question.test(value))
		return {
			auto: thread.settled || (finished && unrelated(fold(previous), value)),
		};
	return null;
}
