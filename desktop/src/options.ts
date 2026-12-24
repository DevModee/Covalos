import { tr } from "./i18n";
import type { Prefs } from "./prefs";

// The single list of settings. The screen, the search, the checks of what was saved and the
// reset all come from here.
export type Category =
	| "general"
	| "look"
	| "editor"
	| "terminal"
	| "luma"
	| "chat"
	| "agents"
	| "usage"
	| "marketplace"
	| "alerts"
	| "keys"
	| "data"
	| "about";
type Base = { key: keyof Prefs; title: string; detail: string; group: string };
export type Option = Base &
	(
		| { kind: "switch" }
		| { kind: "choice"; choices: [string, string][] }
		| { kind: "number"; min: number; max: number; step: number; unit?: string }
	);

export const categories: [Category, string, string][] = [
	["general", "General", ""],
	["look", tr("Apariencia"), ""],
	["alerts", tr("Avisos"), ""],
	["keys", tr("Atajos de teclado"), ""],
	["editor", "Editor", tr("Código")],
	["terminal", "Terminal", tr("Código")],
	["luma", "Luma", tr("Agentes")],
	["chat", tr("Conversación"), tr("Agentes")],
	["agents", tr("Modelos y permisos"), tr("Agentes")],
	["usage", tr("Uso y límites"), tr("Agentes")],
	["marketplace", "Marketplace", "Covalos"],
	["data", tr("Datos y privacidad"), "Covalos"],
	["about", tr("Acerca de"), "Covalos"],
];

const on = (
	key: keyof Prefs,
	group: string,
	title: string,
	detail: string,
): Option => ({ kind: "switch", key, group, title, detail });
const pick = (
	key: keyof Prefs,
	group: string,
	title: string,
	detail: string,
	choices: [string, string][],
): Option => ({ kind: "choice", key, group, title, detail, choices });
const count = (
	key: keyof Prefs,
	group: string,
	title: string,
	detail: string,
	[min, max, step]: [number, number, number],
	unit?: string,
): Option => ({
	kind: "number",
	key,
	group,
	title,
	detail,
	min,
	max,
	step,
	unit,
});

export const options: Partial<Record<Category, Option[]>> = {
	general: [
		pick(
			"welcome",
			tr("Al abrir Covalos"),
			tr("Empezar con"),
			tr("Luma te saluda en Chat y tus archivos quedan listos detrás."),
			[
				["luma", "Luma"],
				["last", tr("Donde quedé")],
			],
		),
		pick(
			"startMode",
			tr("Al abrir un proyecto"),
			tr("Modo inicial"),
			tr(
				"Para los proyectos que abrís por primera vez. Los demás recuerdan el último que usaste.",
			),
			[
				["ade", "Chat"],
				["ide", "Code"],
			],
		),
		on(
			"restore",
			tr("Al abrir un proyecto"),
			tr("Retomar donde quedaste"),
			tr("Vuelve a abrir los archivos y la conversación de la última vez."),
		),
		on(
			"homeFiles",
			tr("Al abrir un proyecto"),
			tr("Archivos recientes en el inicio"),
			tr("Los muestra junto a las tareas pendientes."),
		),
		on(
			"nav",
			tr("Paneles"),
			tr("Lista de tareas en Chat"),
			tr(
				"Si la cerrás, tus conversaciones abiertas pasan arriba como pestañas.",
			),
		),
		on(
			"tree",
			tr("Paneles"),
			tr("Panel de archivos"),
			tr("Árbol, búsqueda y cambios junto al código."),
		),
		on(
			"others",
			tr("Lista de tareas"),
			tr("Tareas de otros proyectos"),
			tr("Aparecen mezcladas con las del proyecto abierto."),
		),
		on(
			"byProject",
			tr("Lista de tareas"),
			tr("Agrupar por proyecto"),
			tr("Cuando hay tareas de varios proyectos, cada uno con su encabezado."),
		),
		on(
			"settled",
			tr("Lista de tareas"),
			tr("Tareas resueltas"),
			tr("Muestra el grupo Resueltos al final de la lista."),
		),
		on(
			"confirmRemove",
			tr("Confirmaciones"),
			tr("Al borrar una conversación"),
			tr("Pregunta antes de eliminarla. No se puede deshacer."),
		),
		on(
			"confirmTerminal",
			tr("Confirmaciones"),
			tr("Al cerrar la terminal"),
			tr("Cerrar termina lo que esté corriendo. Ocultarla no."),
		),
	],
	look: [
		pick("theme", tr("Color"), tr("Tema"), tr("El color de toda la ventana."), [
			["dark", tr("Oscuro")],
			["dim", tr("Tenue")],
			["light", tr("Claro")],
			["system", tr("Sistema")],
		]),
		pick(
			"accent",
			tr("Color"),
			tr("Acento"),
			tr("Marca lo que está activo y la acción principal."),
			[
				["lime", tr("Lima")],
				["ice", tr("Hielo")],
				["peach", tr("Durazno")],
			],
		),
		on(
			"contrast",
			tr("Color"),
			tr("Más contraste"),
			tr("Refuerza textos secundarios y bordes."),
		),
		pick("text", tr("Forma"), tr("Texto"), tr("El tamaño de la interfaz."), [
			["normal", tr("Normal")],
			["large", tr("Grande")],
		]),
		pick(
			"density",
			tr("Forma"),
			tr("Densidad"),
			tr("El espacio entre los elementos de las listas y la conversación."),
			[
				["compact", tr("Compacta")],
				["normal", tr("Normal")],
				["relaxed", tr("Amplia")],
			],
		),
		pick(
			"round",
			tr("Forma"),
			tr("Esquinas"),
			tr("Cuánto se redondean paneles, pestañas y botones."),
			[
				["less", tr("Firmes")],
				["normal", tr("Normales")],
				["more", tr("Suaves")],
			],
		),
		on(
			"glass",
			tr("Forma"),
			tr("Vidrio"),
			tr(
				"Transparencia y desenfoque en lo que flota. Apagarlo alivia la placa de video.",
			),
		),
		pick(
			"motion",
			tr("Movimiento"),
			tr("Animaciones"),
			tr("Transiciones entre modos, menús y paneles."),
			[
				["normal", tr("Normales")],
				["quick", tr("Rápidas")],
				["off", tr("Apagadas")],
			],
		),
		on(
			"icons",
			tr("Movimiento"),
			tr("Íconos animados"),
			tr("Un gesto corto al pasar por un botón."),
		),
	],
	alerts: [
		on(
			"cliUpdates",
			tr("Versiones"),
			tr("Avisar versiones nuevas de los CLI"),
			tr(
				"Consulta a npm la última versión publicada. Actualizar siempre lo decidís vos.",
			),
		),
		on(
			"toast",
			tr("Cuando otra tarea te necesita"),
			tr("Aviso en la ventana"),
			tr("Si termina, falla o pide permiso una tarea que no estás viendo."),
		),
		on(
			"flash",
			tr("Cuando otra tarea te necesita"),
			tr("Barra de tareas de Windows"),
			tr("Covalos titila si está en segundo plano. Nunca toma el foco."),
		),
		on(
			"sound",
			tr("Cuando otra tarea te necesita"),
			tr("Sonido"),
			tr("Dos notas cortas cuando Luma termina o pide permiso."),
		),
	],
	editor: [
		count(
			"codeSize",
			tr("Texto"),
			tr("Tamaño"),
			tr("El de la letra del código."),
			[10, 24, 1],
			"px",
		),
		pick(
			"codeFont",
			tr("Texto"),
			tr("Tipografía"),
			tr("Cascadia y Consolas dependen de que estén instaladas en Windows."),
			[
				["jetbrains", "JetBrains Mono"],
				["cascadia", "Cascadia Code"],
				["consolas", "Consolas"],
			],
		),
		pick(
			"codeLine",
			tr("Texto"),
			tr("Interlineado"),
			tr("El aire entre una línea y la siguiente."),
			[
				["tight", tr("Compacto")],
				["normal", tr("Normal")],
				["loose", tr("Amplio")],
			],
		),
		on(
			"ligatures",
			tr("Texto"),
			tr("Ligaduras"),
			tr("Une signos como => o !== en un solo dibujo."),
		),
		on(
			"wrap",
			tr("Vista"),
			tr("Ajustar líneas largas"),
			tr("Continúan abajo en vez de salirse del panel."),
		),
		on(
			"lineNumbers",
			tr("Vista"),
			tr("Números de línea"),
			tr("En el margen izquierdo del código."),
		),
		on(
			"activeLine",
			tr("Vista"),
			tr("Resaltar la línea actual"),
			tr("La línea en la que está el cursor."),
		),
		on(
			"matches",
			tr("Vista"),
			tr("Resaltar coincidencias"),
			tr("Marca las otras apariciones de lo que seleccionás."),
		),
		on(
			"crumbs",
			tr("Vista"),
			tr("Ruta y símbolo"),
			tr("La línea bajo las pestañas con el archivo y la función actual."),
		),
		pick(
			"indent",
			tr("Escritura"),
			tr("Sangría"),
			tr("Lo que agrega Tab. Automática usa la del propio archivo."),
			[
				["auto", tr("Automática")],
				["tab", tr("Tabulación")],
				["2", "2 espacios"],
				["4", "4 espacios"],
			],
		),
		count(
			"tabSize",
			tr("Escritura"),
			tr("Ancho de la tabulación"),
			tr("Cuántas columnas ocupa en pantalla. No cambia el archivo."),
			[2, 8, 1],
		),
		on(
			"brackets",
			tr("Escritura"),
			tr("Cerrar paréntesis y comillas"),
			tr("Agrega el signo de cierre al escribir el de apertura."),
		),
		on(
			"ghost",
			tr("Ayuda"),
			tr("Sugerencias al escribir"),
			tr("Salen del propio archivo. No usan tu cuenta."),
		),
		count(
			"ghostDelay",
			tr("Ayuda"),
			tr("Espera de la sugerencia"),
			tr("El tiempo sin escribir antes de mostrarla."),
			[80, 1000, 40],
			"ms",
		),
		on(
			"lint",
			tr("Ayuda"),
			tr("Errores de sintaxis"),
			tr("Subraya y cuenta los de JSON, JavaScript y TypeScript."),
		),
		on(
			"askLuma",
			tr("Ayuda"),
			tr("Botón «Pedir a Luma»"),
			tr("Aparece al seleccionar código. El atajo funciona igual."),
		),
		pick(
			"autosave",
			tr("Guardado"),
			tr("Guardado automático"),
			tr(
				"Nunca guarda sobre un conflicto ni mientras Luma escribe ese archivo.",
			),
			[
				["off", tr("Apagado")],
				["blur", tr("Al salir del editor")],
				["delay", tr("Al dejar de escribir")],
			],
		),
		on(
			"trim",
			tr("Guardado"),
			tr("Quitar espacios al final"),
			tr("Al guardar. En Markdown no, porque ahí significan un salto."),
		),
		on(
			"finalLine",
			tr("Guardado"),
			tr("Terminar con una línea vacía"),
			tr("La agrega al guardar si falta."),
		),
		on(
			"tidyAgent",
			tr("Guardado"),
			tr("Aplicar también al terminar una edición de Luma"),
			tr(
				"Respeta las opciones de espacios y línea final de arriba en los archivos que cambió el agente. Omite los cambios ajenos y los turnos interrumpidos.",
			),
		),
		on(
			"diffFold",
			tr("Comparación"),
			tr("Plegar lo que no cambió"),
			tr(
				"Al comparar con el último commit muestra solo los cambios y su contexto.",
			),
		),
	],
	terminal: [
		count(
			"termSize",
			tr("Texto"),
			tr("Tamaño"),
			tr("El de la letra de la terminal."),
			[10, 24, 1],
			"px",
		),
		pick(
			"termCursor",
			tr("Cursor"),
			tr("Forma"),
			tr("El cursor de la terminal."),
			[
				["bar", tr("Barra")],
				["block", tr("Bloque")],
				["underline", tr("Subrayado")],
			],
		),
		on(
			"termBlink",
			tr("Cursor"),
			tr("Parpadeo"),
			tr("Se detiene si apagás las animaciones."),
		),
		pick(
			"termScroll",
			tr("Comportamiento"),
			tr("Líneas que recuerda"),
			tr("Hasta dónde podés subir. Más líneas ocupan más memoria."),
			[
				["1000", "1.000"],
				["4000", "4.000"],
				["10000", "10.000"],
				["50000", "50.000"],
			],
		),
		on(
			"termCopy",
			tr("Comportamiento"),
			tr("Copiar al seleccionar"),
			tr("Lo seleccionado queda en el portapapeles."),
		),
	],
	luma: [
		on(
			"follow",
			tr("En el código"),
			tr("Seguir a Luma"),
			tr(
				"Abre el archivo que está escribiendo, salvo que estés escribiendo vos.",
			),
		),
		pick(
			"pace",
			tr("En el código"),
			tr("Escritura en vivo"),
			tr(
				"Fluida reparte el texto para que se lea. Inmediata lo muestra apenas llega.",
			),
			[
				["flow", tr("Fluida")],
				["instant", tr("Inmediata")],
			],
		),
		pick(
			"dock",
			tr("En el código"),
			tr("Panel en Code"),
			tr("Cómo aparece en los proyectos que abrís por primera vez."),
			[
				["folded", tr("Plegado")],
				["open", tr("Abierto")],
				["wide", tr("Grande")],
			],
		),
		on(
			"presence",
			tr("Presencia"),
			tr("Avisar lo que nota"),
			tr(
				"Señala errores, comprobaciones que fallan y pedidos que repetís. Usa lo que ya está en tu computadora, sin gastar tokens, y calla mientras escribís.",
			),
		),
		on(
			"gaze",
			tr("Presencia"),
			tr("Seguir el puntero"),
			tr("Los ojos miran hacia donde vas."),
		),
		on(
			"float",
			tr("Presencia"),
			tr("Flotar"),
			tr("Un vaivén suave cuando está quieta."),
		),
	],
	chat: [
		pick(
			"profile",
			tr("Ahorro"),
			tr("Perfil del agente"),
			tr(
				"Ajusta cuánto contexto conservar y cómo elegir el modelo automático. Los tres perfiles mantienen las comprobaciones.",
			),
			[
				["save", tr("Ahorro")],
				["balanced", tr("Equilibrado")],
				["quality", tr("Máxima calidad")],
			],
		),
		on(
			"splitTasks",
			tr("Ahorro"),
			tr("Separar tareas independientes"),
			tr(
				"Al cambiar de tema, ofrece otro chat. Si lo pedís o la tarea ya está resuelta, lo elige antes de enviar. Podés deshacer la elección.",
			),
		),
		on(
			"projectHints",
			tr("Ahorro"),
			tr("Ubicar el código con el mapa"),
			tr(
				"Incluye solo rutas, símbolos, líneas que cambiaron y comprobaciones útiles. El agente puede ampliar la búsqueda.",
			),
		),
		on(
			"textHints",
			tr("Ahorro"),
			tr("Compartir el mapa con agentes de texto"),
			tr(
				"También permite enviar las pistas del mapa y los diagnósticos a OpenCode y al CLI de terminal. Requiere activar el mapa.",
			),
		),
		on(
			"guideSkills",
			tr("Ahorro"),
			tr("Buenas prácticas integradas"),
			tr(
				"Activa solo las guías necesarias para aclarar, diagnosticar, probar, verificar o retomar una tarea. No instala nada en el proyecto.",
			),
		),
		pick(
			"inputLimit",
			tr("Ahorro"),
			tr("Tope de texto por envío"),
			tr(
				"Frena antes de enviar si el texto preparado supera esta estimación de tokens. Incluye el resumen y los adjuntos de texto. No cubre imágenes, historial interno, herramientas ni respuesta.",
			),
			[
				["0", tr("Sin tope")],
				["4000", "4.000"],
				["8000", "8.000"],
				["16000", "16.000"],
				["32000", "32.000"],
			],
		),
		on(
			"brief",
			tr("Respuestas"),
			tr("Cortas y directas"),
			tr(
				"Primero el resultado, sin introducciones ni nada que no hayas pedido. Si querés detalle, pedilo.",
			),
		),
		on(
			"hints",
			tr("Respuestas"),
			tr("Sugerir el próximo paso"),
			tr(
				"Aparece transparente en el cuadro, según tu objetivo. Tab lo escribe. Suma unas pocas palabras a cada respuesta.",
			),
		),
		pick(
			"compact",
			tr("Respuestas"),
			tr("Compactar chats largos"),
			tr(
				"Retoma el objetivo, las decisiones, los archivos y los pendientes en una sesión breve. Tu historial queda disponible. El resumen se arma en tu computadora.",
			),
			[
				["auto", tr("Automático")],
				["ask", tr("Preguntar")],
				["off", tr("Nunca")],
			],
		),
		pick(
			"enter",
			tr("Escribir"),
			tr("Enviar con"),
			tr("La otra combinación agrega una línea."),
			[
				["enter", "Enter"],
				["ctrl", "Ctrl+Enter"],
			],
		),
		pick(
			"chatWidth",
			tr("Leer"),
			tr("Ancho de la conversación"),
			tr("En Chat, con el editor cerrado."),
			[
				["normal", tr("Normal")],
				["wide", tr("Amplio")],
			],
		),
		on(
			"grouped",
			tr("Leer"),
			tr("Agrupar acciones"),
			tr("Junta lecturas y comandos seguidos en una línea."),
		),
		on(
			"usage",
			tr("Leer"),
			tr("Consumo de cada turno"),
			tr("Tokens y costo equivalente, cuando el proveedor los informa."),
		),
		on(
			"rail",
			tr("Leer"),
			tr("Marcas de navegación"),
			tr("Un trazo por mensaje al costado para saltar a cualquiera."),
		),
	],
	agents: [
		on(
			"edits",
			tr("Permisos"),
			tr("Permitir que edite archivos"),
			tr(
				"Apagado, Luma solo lee y responde. Para revisar cada cambio elegí «Aprobar» junto al mensaje.",
			),
		),
		pick(
			"turnMinutes",
			tr("Gasto"),
			tr("Tiempo máximo por turno"),
			tr(
				"Detiene el proceso del agente al cumplirse el plazo. Se conserva lo que ya alcanzó a hacer. Cada proveedor puede tener su propio límite menor.",
			),
			[
				["0", tr("Sin tope")],
				["2", "2 min"],
				["5", "5 min"],
				["15", "15 min"],
				["30", "30 min"],
			],
		),
		pick(
			"budget",
			tr("Gasto"),
			tr("Tope por turno"),
			tr(
				"Al llegar, termina la respuesta en curso y se detiene: puede pasarse un poco. Solo con Claude. Si usás un plan, es el costo equivalente.",
			),
			[
				["0", tr("Sin tope")],
				["0.5", "US$ 0,50"],
				["1", "US$ 1"],
				["3", "US$ 3"],
				["10", "US$ 10"],
			],
		),
	],
};
export const all = Object.values(options).flat();
