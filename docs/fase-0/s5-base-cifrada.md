# S5. Base cifrada

**Pregunta:** ¿la base cifrada aguanta 500.000 mensajes y sigue buscando rápido? La meta del plan es que una búsqueda sobre 500.000 mensajes responda en menos de 100 ms en el 95 % de los casos. También se mide el tamaño en disco.

**Si falla:** índice con tantivy, o menos historial por defecto (plan, fase 0).

**Resultado:** cumple. El p95 de todas las búsquedas es de 57 ms. Para llegar ahí hubo que cambiar dos cosas del índice, que ya están en `acoro-store`: sin ellas, buscar mientras se escribe tardaba hasta un segundo.

## Cómo está hecho

- La base es la de la app: `acoro-store` con SQLCipher 4.21.0 (SQLite 3.54.1), que en macOS cifra con CommonCrypto. La clave es de 32 bytes y entra sin derivar.
- Modo WAL, `synchronous = NORMAL` y 16 MB de caché, como en la app.
- El índice de búsqueda es FTS5 con `unicode61 remove_diacritics 2`: «revision» encuentra «revisión» y «manana» encuentra «mañana».
- La última palabra cuenta como prefijo mientras la persona la escribe, si tiene dos letras o más.
- La prueba guarda 500.000 mensajes con la misma función que usa la sincronización (`upsert_message`, que antes de insertar busca el id remoto para no guardar dos veces el mismo mensaje), en lotes de 10.000 por transacción.
- Datos: 12 cuentas (Mattermost, correo, WhatsApp y agentes), 8.000 conversaciones y 60 personas por cuenta. El 60 % de las conversaciones es en español y el resto en inglés, con tildes, eñes y diéresis. Los chats tienen de 3 a 30 palabras y los correos de 40 a 150. Las palabras siguen una distribución sesgada, como en un texto real, con una cola de 40.000 palabras raras y números. Todo es inventado.
- Las búsquedas son fijas y están escritas como las escribiría una persona, sin tildes:
  - palabras sin tilde: `revision`, `reunion`, `cotizacion`, `manana`, `telefono`, `pagina`, `pinguino`, `cafe`, `resume`, `garantia`;
  - prefijos: `factu`, `envi`, `propu`, `meet`, `deliv`, `presu`, `confi`, `contra`;
  - prefijos cortos, como llegan mientras se escribe: `co`, `con`, `re`, `pa`, `the`;
  - dos palabras: `factura pendiente`, `reunion manana`, `meeting tomorrow`, `envio pedido`, `invoice overdue`, `contrato firma`, `pruebas pasan`;
  - palabras muy comunes: `hola`, `gracias`, `thanks`;
  - nombres: `andres`, `sofia`, `nunez`.
- Cada búsqueda pide 50 resultados con su fragmento, como la app. Hay una ronda que no cuenta y después 20 rondas: 720 búsquedas.
- Se mide dos veces: con la base recién llena, y después de `optimize` del índice y de cerrar y abrir la base.
- Al terminar, la prueba borra la base.

El código está en `crates/acoro-store/examples/s5_bench.rs`.

## Resultados del 21 de diciembre de 2026

Apple M4 Pro con 14 núcleos y 24 GB de memoria, macOS 27.0.1, disco interno. Rust 1.100.1, compilación de lanzamiento. La prueba entera tardó 61 s.

| Qué | Resultado |
|---|---|
| Escritura | 500.000 mensajes en 24,9 s: 20.100 mensajes por segundo |
| Tamaño en disco | 337 MB tras el checkpoint (674 bytes por mensaje); 341 MB tras `optimize` |
| `optimize` del índice | 1,7 s |
| Abrir la base | 0,4 ms; la primera búsqueda, 23 ms |
| **Búsqueda, p95** | **57 ms** con la base recién llena; 56 ms tras `optimize` |
| Búsqueda, p50 | 20 ms |
| Búsqueda, p99 | 139 ms |

Por tipo de búsqueda, con la base recién llena:

| Tipo | p50 | p95 | p99 |
|---|---:|---:|---:|
| Palabra sin tilde | 21,6 ms | 46,8 ms | 47,1 ms |
| Prefijo | 21,6 ms | 138,5 ms | 139,1 ms |
| Prefijo corto, mientras se escribe | 5,5 ms | 6,5 ms | 7,0 ms |
| Dos palabras | 22,6 ms | 24,0 ms | 24,1 ms |
| Palabra muy común | 22,5 ms | 22,8 ms | 23,3 ms |
| Nombre | 11,2 ms | 19,4 ms | 19,4 ms |
| **Todas (720)** | **20,3 ms** | **57,0 ms** | **138,5 ms** |

Las más lentas, por p95: `contra` 139 ms, `envi` 58 ms, `telefono` 47 ms, `confi` 46 ms y `cafe` 26 ms. Las demás quedan por debajo de 25 ms.

## Lo que cambió en el índice

Con el índice como estaba, la meta se cumplía solo si nadie buscaba mientras escribía:

| Índice | Escritura | Tamaño | p95, todas | p95, prefijo corto |
|---|---:|---:|---:|---:|
| Como estaba | 33.800 mensajes/s | 239 MB | 747 ms | 1.006 ms |
| Relevancia solo entre las 2.000 coincidencias más nuevas | 32.900 mensajes/s | 239 MB | 712 ms | 961 ms |
| Lo anterior, más prefijos de 2 y 3 letras | 20.100 mensajes/s | 337 MB | 57 ms | 6,5 ms |

Sin contar los prefijos cortos, el p95 era de 65 ms. Pero `co`, `the` y `pa` tardaban entre 0,7 y 1 s, porque FTS5 junta en memoria la lista de cada palabra que empieza así antes de ordenar los resultados.

Por eso `acoro-store` quedó con dos cambios:

1. **Índice de prefijos de 2 y 3 letras** (`prefix = '2 3'` en `messages_fts`). Los prefijos cortos pasan de casi un segundo a menos de 10 ms. Cuesta un 41 % más de disco y escribir un 40 % más lento, que sigue sin limitar: la red no trae 20.000 mensajes por segundo.
2. **Relevancia entre las 2.000 coincidencias más nuevas** (`CANDIDATES` en `search.rs`). Una búsqueda que encuentra más que eso ordena por relevancia solo las más recientes; las que encuentran menos no cambian. En una bandeja pesa más lo reciente. Por sí solo ahorra un 5 %, pero sin él el índice de prefijos no serviría: ordenar cientos de miles de coincidencias costaría lo mismo que antes.

## Lo que queda abierto

- Un prefijo de 4 letras o más que empieza como una palabra muy frecuente sigue lento: `contra` junta «contra», «contrato», «contraseña» y «contract», y tarda 139 ms. Es casi el 3 % de las búsquedas de la prueba y es lo que sube el p99. Si molesta en uso real, hay dos salidas: cancelar la búsqueda anterior cuando la persona sigue escribiendo, o añadir prefijos de 4 letras, con más disco.
- Los datos son sintéticos. Sus palabras se repiten más que las de un buzón real, así que las palabras frecuentes pesan más que en la vida real.
- La prueba corrió en un solo Mac. En un equipo con disco o procesador más lentos, el margen hasta los 100 ms es menor.
- No se midió la escritura con la app abierta ni con búsquedas al mismo tiempo.

## Cómo repetir la prueba

Desde la raíz del repositorio, con Rust 1.100 o más nuevo:

```sh
cargo run --release -p acoro-store --example s5-bench
```

Tarda alrededor de un minuto, más la compilación. La base va a la carpeta temporal del sistema y se borra al terminar; hacen falta unos 400 MB libres. Se puede cambiar el número de mensajes, de rondas y la ruta de la base:

```sh
cargo run --release -p acoro-store --example s5-bench -- --messages 100000 --rounds 10 --db /ruta/a/s5.db
```
