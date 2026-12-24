import { type InvokeArgs, invoke as send } from "@tauri-apps/api/core";
import { language } from "./i18n.ts";

// The host writes its messages in Spanish. Here they are matched and shown in English.
// A {name} marks a value that is carried over to the translation.
const messages: [string, string][] = [
	[
		"Ese formato de imagen no se puede adjuntar.",
		"That image format can't be attached.",
	],
	[
		"La imagen es muy grande. Usá una más chica.",
		"The image is too large. Use a smaller one.",
	],
	["No se pudo leer una imagen adjunta.", "Couldn't read an attached image."],
	["No se pudieron preparar las imágenes.", "Couldn't prepare the images."],
	[
		"Ese proveedor todavía no está disponible.",
		"That provider isn't available yet.",
	],
	[
		"No encontré {}. Instalalo e iniciá sesión en su CLI.",
		"I couldn't find {}. Install it and sign in from its CLI.",
	],
	[
		"No se pudo activar la revisión de Claude Code.",
		"Couldn't turn on Claude Code review.",
	],
	["No se pudo bifurcar la sesión.", "Couldn't branch the session."],
	[
		"Ese proveedor no puede bifurcar una sesión.",
		"That provider can't branch a session.",
	],
	[
		"Escribí una tarea de hasta 100.000 caracteres.",
		"Write a task of up to 100,000 characters.",
	],
	[
		"Un turno de solo lectura no admite cambios.",
		"A read-only turn doesn't allow changes.",
	],
	[
		"Ese modelo no es válido. Elegí otro de la lista.",
		"That model isn't valid. Choose another from the list.",
	],
	[
		"Se pueden adjuntar hasta {MAX_IMAGES} imágenes.",
		"Up to {MAX_IMAGES} images can be attached.",
	],
	[
		"Una conversación empezada no se puede volver a bifurcar en sí misma.",
		"A started conversation can't be branched into itself again.",
	],
	[
		"Luma todavía está trabajando en esta tarea.",
		"Luma is still working on this task.",
	],
	[
		"Otra tarea está editando este proyecto. Esperá a que termine o usá «Solo leer».",
		"Another task is editing this project. Wait for it to finish or use “Read only”.",
	],
	[
		"El agente de esta conversación cambió. Volvé a abrirla.",
		"This conversation's agent changed. Open it again.",
	],
	["No se pudo iniciar {} ({e}).", "Couldn't start {} ({e})."],
	[
		"Codex cerró el canal antes de terminar.",
		"Codex closed the channel before finishing.",
	],
	["Codex se cerró con un error.", "Codex closed with an error."],
	[
		"El proveedor no pudo recibir la tarea.",
		"The provider couldn't receive the task.",
	],
	["Esa tarea ya terminó.", "That task already finished."],
	[
		"Este permiso ya no está pendiente.",
		"This permission is no longer pending.",
	],
	["El turno ya terminó.", "The turn already finished."],
	["No hay un canal de permisos.", "There is no permission channel."],
	[
		"El proveedor devolvió un error con datos privados.",
		"The provider returned an error with private data.",
	],
	[
		"Codex no pudo iniciar o completar el turno con aprobación. Revisá la versión del CLI.",
		"Codex couldn't start or finish the turn with approval. Check the CLI version.",
	],
	[
		"Codex no confirmó la carpeta y los permisos de revisión. No se envió el pedido.",
		"Codex didn't confirm the folder and review permissions. The request wasn't sent.",
	],
	["Codex interrumpió el turno.", "Codex interrupted the turn."],
	["Codex no pudo completar el turno.", "Codex couldn't finish the turn."],
	[
		"La propuesta de Codex cambió durante la revisión. Se canceló el turno.",
		"Codex's proposal changed during review. The turn was canceled.",
	],
	["ejecutar un comando", "run a command"],
	[
		"Puede ejecutarse fuera del entorno restringido.\nCarpeta: {cwd}\n\n{cmd}",
		"It may run outside the restricted environment.\nFolder: {cwd}\n\n{cmd}",
	],
	[
		"El agente llegó al límite de tiempo de este turno. Se conserva lo que hizo. Podés continuar o cambiar el límite en Modelos y permisos.",
		"The agent reached this turn's time limit. What it did is kept. You can continue or change the limit in Models and permissions.",
	],
	["{path}: cambios cerca de {a}–{b}", "{path}: changes near {a}–{b}"],
	[
		"El agente no entregó una propuesta válida. Pedile un cambio por archivo, con el texto original y el reemplazo.",
		"The agent didn't deliver a valid proposal. Ask it for one change per file, with the original text and the replacement.",
	],
	["Se cerró la revisión.", "The review was closed."],
	["No se aplicaron cambios.", "No changes were applied."],
	["Se aplicó el cambio aprobado.", "The approved change was applied."],
	[
		"Se aplicaron {applied} de {total} cambios propuestos.",
		"Applied {applied} of {total} proposed changes.",
	],
	[
		"Este CLI solo admite texto. Quitá las imágenes o elegí Claude Code o Codex.",
		"This CLI only accepts text. Remove the images or choose Claude Code or Codex.",
	],
	[
		"Este CLI solo admite consultas de texto con su configuración local.",
		"This CLI only accepts text questions with its local configuration.",
	],
	[
		"El CLI debe estar disponible fuera del proyecto.",
		"The CLI must be available outside the project.",
	],
	["No se encontró Git.", "Git wasn't found."],
	["Git tardó demasiado en responder.", "Git took too long to respond."],
	["Ya hay una comprobación en curso.", "A check is already running."],
	[
		"Las dependencias no están instaladas. Corré {install} en la terminal.",
		"Dependencies aren't installed. Run {install} in the terminal.",
	],
	[
		"{name} no está instalado. Corré {install} en la terminal.",
		"{name} isn't installed. Run {install} in the terminal.",
	],
	[
		"Dos versiones de este fragmento esperan que elijas una.",
		"Two versions of this snippet are waiting for you to choose one.",
	],
	[
		"Git espera que resuelvas este archivo.",
		"Git is waiting for you to resolve this file.",
	],
	[
		"La carpeta ya no existe o no se puede leer.",
		"The folder no longer exists or can't be read.",
	],
	["Elegí una carpeta.", "Choose a folder."],
	[
		"El archivo cambió después de la edición. Conservé tu versión.",
		"The file changed after the edit. I kept your version.",
	],
	[
		"No encontré ese punto de restauración.",
		"I couldn't find that restore point.",
	],
	[
		"No se guardó una copia segura de este archivo.",
		"No safe copy of this file was saved.",
	],
	[
		"No se pudo guardar el punto de restauración. Revisá el espacio disponible.",
		"Couldn't save the restore point. Check the available space.",
	],
	[
		"No se pudo restaurar el archivo. Verificá sus permisos.",
		"Couldn't restore the file. Check its permissions.",
	],
	[
		"El turno superó el límite de restauración.",
		"The turn exceeded the restore limit.",
	],
	[
		"{} cambió después de este turno. No toqué ningún archivo.",
		"{} changed after this turn. I didn't touch any file.",
	],
	[
		"El archivo cambió durante la restauración. Conservé el original en {}.",
		"The file changed during the restore. I kept the original in {}.",
	],
	[
		"Seleccioná también la línea contigua para conservar el salto de línea.",
		"Select the adjacent line too to keep the line break.",
	],
	[
		"No se pudo verificar el cambio. Pedile un fragmento original que aparezca una sola vez.",
		"Couldn't verify the change. Ask it for an original snippet that appears only once.",
	],
	["Detené la tarea antes de borrarla.", "Stop the task before deleting it."],
	[
		"Esperá a que Luma termine de editar antes de restaurar.",
		"Wait for Luma to finish editing before restoring.",
	],
	[
		"El proveedor no entregó su lista de modelos.",
		"The provider didn't return its model list.",
	],
	[
		"{} no respondió. Revisá que tengas la sesión iniciada.",
		"{} didn't respond. Check that you're signed in.",
	],
	[
		"El agente cerró el canal de permisos.",
		"The agent closed the permission channel.",
	],
	[
		"Covalos rechazó esta acción. No la reintentes sin permiso.",
		"Covalos rejected this action. Don't retry it without permission.",
	],
	[
		"La solicitud de permiso está fuera de secuencia.",
		"The permission request is out of sequence.",
	],
	["No se pudo identificar el permiso.", "Couldn't identify the permission."],
	[
		"Claude Code no pudo iniciar el canal de permisos.",
		"Claude Code couldn't start the permission channel.",
	],
	[
		"Claude Code envió una solicitud sin identificador válido.",
		"Claude Code sent a request without a valid identifier.",
	],
	[
		"Revisá las respuestas. Evitá incluir claves o datos privados.",
		"Check the answers. Avoid including keys or private data.",
	],
	[
		"Esa respuesta no corresponde a esta solicitud.",
		"That answer doesn't match this request.",
	],
	[
		"El archivo o la ruta cambió. Se rechazó la acción.",
		"The file or path changed. The action was rejected.",
	],
	["Hay otra operación en curso.", "Another operation is running."],
	["No pude iniciar el programa: {e}", "I couldn't start the program: {e}"],
	["Tardó demasiado y lo detuve.", "It took too long and I stopped it."],
	["El programa terminó con un error.", "The program ended with an error."],
	[
		"Para usar GitHub instalá GitHub CLI (gh) y ejecutá «gh auth login».",
		"To use GitHub install GitHub CLI (gh) and run “gh auth login”.",
	],
	["Búsqueda cancelada.", "Search canceled."],
	["Esa búsqueda ya está en curso.", "That search is already running."],
	[
		"Escribí una búsqueda de una sola línea de hasta 1024 bytes.",
		"Type a single-line search of up to 1024 bytes.",
	],
	["No se pudo completar la búsqueda.", "Couldn't finish the search."],
	["No se pudo preparar la búsqueda.", "Couldn't prepare the search."],
	["No se pudo consultar Windows.", "Couldn't query Windows."],
	[
		"Spotify no respondió a los controles de Windows.",
		"Spotify didn't respond to the Windows controls.",
	],
	["Solo disponible en Windows.", "Only available on Windows."],
	["No se pudo generar un identificador.", "Couldn't generate an identifier."],
	[
		"La base local no respondió ({error}).",
		"The local database didn't respond ({error}).",
	],
	[
		"Estos datos son de una versión más nueva de Covalos.",
		"This data is from a newer version of Covalos.",
	],
	[
		"Ese proyecto ya no está en la lista.",
		"That project is no longer on the list.",
	],
	[
		"Esa tarea no pertenece a este proyecto.",
		"That task doesn't belong to this project.",
	],
	[
		"Esa tarea sigue en curso o ya no está.",
		"That task is still running or is gone.",
	],
	[
		"El turno llegó al tope de gasto y se detuvo. Lo que alcanzó a hacer sigue ahí: pedile que siga, o cambiá el tope en Ajustes › Modelos y permisos.",
		"The turn reached the spending limit and stopped. What it did is still there: ask it to continue, or change the limit in Settings › Models and permissions.",
	],
	["La terminal ya se cerró.", "The terminal is already closed."],
	["No se pudo ajustar la terminal.", "Couldn't resize the terminal."],
	[
		"No se pudo abrir la terminal: {error}",
		"Couldn't open the terminal: {error}",
	],
	["sin nombre", "unnamed"],
	["Últimos {} días", "Last {} days"],
	["Últimas {} horas", "Last {} hours"],
	[
		"Antigravity no respondió. Revisá su sesión.",
		"Antigravity didn't respond. Check its session.",
	],
	["El proveedor no informó límites.", "The provider didn't report limits."],
	[
		"Elegí un archivo de texto versionado de hasta 128 KB, sin datos privados.",
		"Choose a versioned text file of up to 128 KB, without private data.",
	],
	[
		"El proveedor devolvió una propuesta inválida o fuera del contrato.",
		"The provider returned an invalid proposal or one outside the contract.",
	],
	["Revisá el presupuesto de Claude Code.", "Check the Claude Code budget."],
	["Elegí dos proveedores distintos.", "Choose two different providers."],
	[
		"Arena solo acepta el objetivo y el archivo elegido.",
		"Arena only accepts the goal and the chosen file.",
	],
	["Los archivos de partida difieren.", "The starting files differ."],
	[
		"Arena no se envió. El archivo y el pedido superan el tope de texto por envío.",
		"Arena wasn't sent. The file and request exceed the text limit per send.",
	],
	["Se interrumpió la comparación.", "The comparison was interrupted."],
	[
		"Instalá los dos CLI fuera del proyecto antes de iniciar la comparación.",
		"Install both CLIs outside the project before starting the comparison.",
	],
	[
		"La propuesta llegó al límite de tiempo.",
		"The proposal reached the time limit.",
	],
	[
		"El CLI no devolvió una respuesta completa.",
		"The CLI didn't return a complete reply.",
	],
	["El CLI elegido no está disponible.", "The chosen CLI isn't available."],
	[
		"OpenCode no completó la sesión ACP.",
		"OpenCode didn't complete the ACP session.",
	],
	[
		"No se pudo identificar la versión de OpenCode para bloquear sus herramientas.",
		"Couldn't identify the OpenCode version to block its tools.",
	],
	["CLI de terminal", "Terminal CLI"],
	[
		"Se interrumpió la sesión de OpenCode.",
		"The OpenCode session was interrupted.",
	],
	[
		"El ejecutable y los datos locales deben estar fuera del proyecto.",
		"The executable and local data must be outside the project.",
	],
	["Versión de comando desconocida.", "Unknown command version."],
	["Indicá ruta:línea.", "Give path:line."],
	["Número de línea inválido.", "Invalid line number."],
	["El archivo no existe.", "The file doesn't exist."],
	[
		"El destino no es un archivo del proyecto.",
		"The destination isn't a file of the project.",
	],
	[
		"Solicitud de companion no autorizada o vencida.",
		"Unauthorized or expired companion request.",
	],
	[
		"Revisá .covalos/graveyard.json. Se esperaba la versión 1 y hasta 16 KB.",
		"Check .covalos/graveyard.json. Version 1 and up to 16 KB were expected.",
	],
	[
		"Revisá la longitud y quitá datos privados o caracteres invisibles.",
		"Check the length and remove private data or invisible characters.",
	],
	[
		"El contrato de la tarea no autoriza esta acción.",
		"The task contract doesn't allow this action.",
	],
	["El contrato venció o se revocó.", "The contract expired or was revoked."],
	[
		"La acción excede el límite acordado.",
		"The action exceeds the agreed limit.",
	],
	[
		"El contrato admite solo archivos de texto UTF-8.",
		"The contract only allows UTF-8 text files.",
	],
	[
		"La ruta no es un archivo permitido del proyecto.",
		"The path isn't an allowed file of the project.",
	],
	[
		"No se pudo acceder al archivo del proyecto.",
		"Couldn't access the project file.",
	],
	[
		"Esta operación no está habilitada en el perfil local.",
		"This operation isn't enabled in the local profile.",
	],
	[
		"El proceso local no respondió correctamente.",
		"The local process didn't respond correctly.",
	],
	[
		"No se pudo iniciar la herramienta local.",
		"Couldn't start the local tool.",
	],
	[
		"Se agotó el tiempo acordado para la ejecución.",
		"The agreed run time ran out.",
	],
	[
		"La herramienta no recibió el pedido completo.",
		"The tool didn't receive the whole request.",
	],
	["Elegí verificaciones distintas.", "Choose different checks."],
	[
		"No se detectó una herramienta compatible en la copia.",
		"No compatible tool was detected in the copy.",
	],
	["No hay ediciones para verificar.", "There are no edits to verify."],
	[
		"No se pudo aislar el proyecto para verificarlo.",
		"Couldn't isolate the project to verify it.",
	],
	[
		"El proyecto supera el límite de la copia de verificación.",
		"The project exceeds the verification copy limit.",
	],
	[
		"El proyecto cambió durante la copia. Volvé a verificar.",
		"The project changed during the copy. Verify again.",
	],
	[
		"La tarea no pertenece a este proyecto o su carpeta cambió.",
		"The task doesn't belong to this project or its folder changed.",
	],
	[
		"Se necesita un repositorio Git local con al menos un commit.",
		"A local Git repository with at least one commit is needed.",
	],
	[
		"No se pudo leer o guardar la bandeja local.",
		"Couldn't read or save the local inbox.",
	],
	[
		"No se encontró Git fuera del proyecto.",
		"Git wasn't found outside the project.",
	],
	["Git agotó el tiempo disponible.", "Git ran out of time."],
	[
		"Elegí un proyecto que no contenga los datos locales de Covalos.",
		"Choose a project that doesn't contain Covalos's local data.",
	],
	[
		"Los worktrees deben quedar fuera del repositorio de origen.",
		"Worktrees must be outside the source repository.",
	],
	[
		"No se pudo preparar la carpeta de tareas.",
		"Couldn't prepare the tasks folder.",
	],
	[
		"No se pudo preparar la tarea. {error}",
		"Couldn't prepare the task. {error}",
	],
	[
		"La tarea cambió. Actualizá la bandeja.",
		"The task changed. Refresh the inbox.",
	],
	["Ese cambio de estado no es válido.", "That status change isn't valid."],
	[
		"Primero activá Shadow en este proyecto.",
		"Turn on Shadow in this project first.",
	],
	["No se pudo presentar el resultado.", "Couldn't show the result."],
	[
		"Ya hay una ejecución del espacio de trabajo en curso.",
		"A workspace run is already in progress.",
	],
	["Ya se está guardando una tarea.", "A task is already being saved."],
	["Hay otro guardado en curso.", "Another save is in progress."],
	[
		" Claude Code tiene un límite de USD {top}.",
		" Claude Code has a USD {top} limit.",
	],
	[
		"Se interrumpió la operación del proyecto.",
		"The project operation was interrupted.",
	],
];

const HOLE = /\{[^{}]*\}/g;
const literal = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const exact = new Map<string, string>();
const shaped: [RegExp, string][] = [];
for (const [es, en] of messages)
	if (es.match(HOLE))
		shaped.push([
			new RegExp(`^${es.split(HOLE).map(literal).join("([\\s\\S]*?)")}$`),
			en,
		]);
	else exact.set(es, en);

/** A message from the host, in the window's language. Anything unknown is left as it came. */
export function fromHost(text: string): string {
	if (language === "es") return text;
	const known = exact.get(text);
	if (known !== undefined) return known;
	for (const [pattern, en] of shaped) {
		const found = pattern.exec(text);
		if (!found) continue;
		let next = 1;
		return en.replace(HOLE, () => found[next++] ?? "");
	}
	return text;
}

// Only answers made of the host's own labels are translated. Files and chats never are.
const labelled = new Set([
	"checks_list",
	"check_run",
	"usage_quota",
	"models_list",
	"web_targets",
]);
const walk = (value: unknown): unknown => {
	if (typeof value === "string") return fromHost(value);
	if (Array.isArray(value)) return value.map(walk);
	if (value && typeof value === "object")
		return Object.fromEntries(
			Object.entries(value).map(([key, item]) => [key, walk(item)]),
		);
	return value;
};

export async function invoke<T>(
	command: string,
	args?: InvokeArgs,
): Promise<T> {
	try {
		const answer = await send<T>(command, args);
		return language === "en" && labelled.has(command)
			? (walk(answer) as T)
			: answer;
	} catch (e) {
		throw typeof e === "string" ? fromHost(e) : e;
	}
}
