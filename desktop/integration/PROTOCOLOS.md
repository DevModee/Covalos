# Luma, companion y Enterprise

## Una conversación, varios transportes

El selector de la conversación sigue siendo el de Desktop. Se anuncia la disponibilidad de cada CLI instalado. El nombre de proveedor se guarda en el hilo y se respeta al retomarlo. Una credencial de la sesión de Desktop nunca se entrega a la página. Los adaptadores usan el CLI y las cuentas que configuró la persona.

| Transporte | Qué admite |
| --- | --- |
| Claude Code | En Aprobar usa `stream-json`, modo `default` y el canal de [permisos y preguntas](https://code.claude.com/docs/en/agent-sdk/user-input) por stdio. En Arena se usan [opciones de CLI](https://code.claude.com/docs/en/cli-reference) de texto, sin herramientas y con el límite de gasto configurado cuando existe |
| Codex | En Aprobar usa [App Server](https://learn.chatgpt.com/docs/app-server) por stdio. Comprueba el directorio, el aislamiento de lectura, la política `on-request` y el revisor `user` antes de enviar el pedido. Habilita la opción experimental de preguntas solo en la sesión. Los otros modos conservan `exec`. Arena exige una respuesta completa en modo de lectura |
| OpenCode | ACP por stdio mediante `covalos-acp`. El cliente cancela las solicitudes de permiso y solo recoge texto de la sesión correcta. Antes de enviar el pedido se configura la denegación de herramientas según el formato de [V1](https://opencode.ai/v1/docs/permissions/) o [V2](https://opencode.ai/docs/permissions/) |
| CLI de terminal | Filtro de texto que configura la persona mediante `COVALOS_TERMINAL_BIN` como ruta absoluta a un ejecutable de confianza fuera del proyecto. En Windows requiere un `.exe`. Lee texto de stdin hasta EOF, devuelve texto UTF-8 por stdout y termina con código cero. No acepta una línea de shell como configuración |

Los dos últimos transportes reciben solo texto y devuelven su respuesta al finalizar. Si el borrador contiene imágenes, la interfaz avisa y conserva el borrador con sus adjuntos. Rust también rechaza esas solicitudes antes de lanzar un proceso o guardar un mensaje. En Claude Code y Codex se mantiene el envío de imágenes del host. Al continuar un hilo de texto se incluyen como máximo ocho mensajes recientes, hasta 12.000 bytes. La interfaz conserva las preferencias de modelo, razonamiento y presupuesto y las retira al enviar a un CLI de texto. En Aprobar, Rust valida el formato [`covalos_changes`](1.3.1.md#propuestas-de-opencode-y-del-cli-de-terminal), conserva el contenido original y aplica los cambios autorizados de a uno. El CLI de texto nunca recibe la decisión como permiso para ejecutar herramientas.

Cada solicitud tiene un identificador local de un solo uso ligado al proyecto abierto y al turno. El host conserva los identificadores del proveedor, los datos de la acción y las versiones de los archivos. Antes de autorizar vuelve a comprobarlos. Las preguntas se responden por separado. La interfaz envía las respuestas en el orden original y Rust reconstruye la respuesta del protocolo. Las preguntas finales de texto usan el prefijo `Pregunta:`.

## Comandos del editor

El modelo conoce el formato mediante instrucciones que se agregan al preparar el turno y se omiten del historial de Desktop. El proveedor procesa estas instrucciones y el contexto agregado como parte de la entrada del turno. La aplicación ofrece un botón por bloque Markdown cerrado etiquetado `covalos`. El texto normal y los bloques inválidos se muestran como texto. Las referencias en línea como `src/total.ts:12` también permiten navegar.

```covalos
{"version":1,"command":{"kind":"open","target":"src/total.ts:12"}}
```

| Solicitud `command` | Efecto tras un clic |
| --- | --- |
| `{"kind":"open","target":"src/total.ts:12"}` | Validar la ruta relativa en Rust y abrir el archivo en la línea indicada |
| `{"kind":"mode","mode":"ide"}` | Activar `ide` o `ade` en la misma ventana |
| `{"kind":"terminal"}` | Mostrar la terminal existente o abrirla, sin escribir comandos |
| `{"kind":"verify","check":"lint"}` | Solicitar confirmación nativa para `typecheck`, `lint` o `test` en copia |

La versión, la forma exacta del mensaje, el estado actual del proyecto y los destinos se validan independientemente de la UI. El protocolo carece de órdenes para guardar, inyectar stdin, abrir otro proyecto, autorizar permisos, cambiar el perfil o llamar a otro proveedor. Solo se ejecuta una operación por gesto.

## Companion de CovalosApp

**Implementado en memoria** en `src-tauri/src/workspace/companion.rs`, con tipos equivalentes en `src/workspace/companion.ts`. Se trata de la API local del futuro transporte. El protocolo permanece dentro del proceso, sin puertos abiertos, credenciales publicadas ni conexión con la aplicación móvil. No hay cambios en Expo.

1. Un gesto explícito en Desktop y una identidad de dispositivo previamente autenticada permitirán a Rust crear una concesión para un dispositivo, cuenta, proyecto, apertura y turno concretos. La credencial aleatoria se entrega una vez por un canal de emparejamiento futuro. En el controlador se conserva su resumen. Caduca como máximo en 900 segundos y se puede revocar.
2. El permiso predeterminado es consultar estado. La capacidad de decidir una vez y la de responder se conceden por separado. `publish` actualiza el estado del turno y reemplaza el ticket efímero de la pregunta anterior.
3. `receive` comprueba la identidad viva suministrada por el host, credencial, vencimiento, versión, turno, secuencia consecutiva desde 1 y cuerpo de hasta 8192 bytes. La credencial viaja aparte del JSON. Los únicos mensajes admitidos tienen las siguientes formas. Los valores entre ángulos representan identificadores efímeros.

```json
{"version":1,"turn":"<turno>","sequence":1,"action":{"kind":"status"}}
```

```json
{"version":1,"turn":"<turno>","sequence":2,"action":{"kind":"permission","ticket":"<ticket-vigente>","allow":false}}
```

```json
{"version":1,"turn":"<turno>","sequence":3,"action":{"kind":"reply","ticket":"<ticket-de-pregunta>","text":"Revisá la segunda alternativa"}}
```

4. La respuesta incluye `turn`, `status` y una pregunta pendiente opcional, con ticket y descripción acotada. Los estados son `running`, `waiting`, `done`, `failed` y `stopped`. Se contemplan lectura, edición, comprobación y respuesta textual. No se envían buffers, historial, claves, salida de terminal ni id interno de permiso.
5. Un ticket se consume antes de entregar el efecto a Rust. Un reintento o una entrega ambigua no genera otra autorización. El futuro adaptador deberá comprobar bajo el mismo bloqueo que usa la aprobación local la solicitud pendiente, la apertura, el turno y el contrato vigente. Una decisión remota nunca crea reglas permanentes.

**Pendiente de producto**. Diseñar emparejamiento, transporte autenticado y cifrado, custodia de credenciales por dispositivo, revocación visible, límites de tráfico y confirmación local del alcance. Conectar el efecto a las aprobaciones reales del host después de esa revisión. La prueba actual comprueba la máquina de estados con dispositivos y turnos de prueba.

## Enterprise

`src/workspace/enterprise.ts` es el contrato de datos versionado por organización, repositorio y revisión. `EnterpriseFeature` se deriva de las claves reales de `EnterpriseContract`. El catálogo de Rust separa la inclusión en el plan del estado de ejecución. Los seis contratos están desactivados. Ninguno publica datos, altera permisos ni presenta un botón de compra.

| Capacidad | Tipo TS | Semántica propuesta para la futura integración |
| --- | --- | --- |
| AI Provenance Strip por línea · experimental | `ProvenanceStrip` | Rangos del blob exacto con evidencia humana, IA, mixta o desconocida. Perder la correspondencia deja el origen desconocido. Evitar inferir autoría por estilo |
| Org Blast-Radius Leases · experimental | `OrgLease` | Intersección de política vigente y contrato local. La denegación prevalece. Usar los mínimos de tiempo, archivos, bytes y ejecuciones. Exigir revisores cuando corresponda. Sin identidad o revisión verificadas no se emiten permisos de organización |
| Grafo causal forense de equipo · experimental | `CausalGraph` | Eventos con id, actor, turno y padres explícitos para aprobaciones, cambios, verificaciones y recuperación. Impedir ciclos y referencias entre organizaciones. Consultar con acceso limitado y retención definida por el equipo |
| Shadow Policy Dry-Run · experimental | `PolicyDryRun` | Comparar por evento la decisión vigente con la política candidata. Devolver motivos y efecto `reportOnly`. Una simulación nunca equivale a una aprobación |
| SSO, RBAC y Audit Log · estándar | `IdentityAudit` | Verificar emisor, identidad, protocolo, expiración y roles en el futuro servicio. Registrar secuencia, recurso, resultado y versión de política sin guardar secretos ni contenido de mensajes |
| Marketplace privado y sincronización · estándar | `PrivateMarketplaceSync` | Verificar digest, identidad de firmante y permisos antes de instalar. Sincronizar únicamente preferencias permitidas y decisiones de Graveyard con revisión base. Exigir revisión ante conflictos. Excluir credenciales, tokens, rutas locales y permisos de ejecución |

Estos modelos describen entradas, salidas y reglas de integración. Aún faltan autenticación organizativa real, persistencia y autorización del servicio, distribución de políticas, registro de auditoría, transporte de sincronización y revisión de privacidad. El editor local y el perfil Core funcionan sin esos servicios.
