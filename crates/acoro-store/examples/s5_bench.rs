// SPDX-License-Identifier: GPL-3.0-or-later

//! Phase 0, S5: does the encrypted database hold a large inbox and still
//! search fast?
//!
//! It fills an encrypted database with fictional messages in Spanish and
//! English, measures how fast they go in and how much room they take, and
//! times a fixed set of searches: words typed without their accents,
//! prefixes, two-word queries, very common words and names. The goal is a
//! p95 under 100 ms. The database is deleted at the end.
//!
//! ```sh
//! cargo run --release -p acoro-store --example s5-bench
//! cargo run --release -p acoro-store --example s5-bench -- --messages 100000 --rounds 10 --db /tmp/s5.db
//! ```
//!
//! Every name and text here is invented.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use acoro_store::{
    IdentityUpdate, NewAccount, NewConversation, NewMessage, Store, StoreError, TriageStatus,
};

/// Key of the benchmark database. Fictional, like everything else here.
const KEY: [u8; 32] = [0x5a; 32];

/// Messages per write transaction, as a large sync batch would save them.
const BATCH: usize = 10_000;

/// 18 December 2026, 15:24 UTC−5, in milliseconds.
const NOW: i64 = 1_797_625_440_000;

/// Three years, in milliseconds.
const SPAN: i64 = 3 * 365 * 24 * 60 * 60 * 1000;

/// SplitMix64, so every run writes the same data.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An index in `0..n` where the first items come far more often, as
    /// words do in real text.
    fn skewed(&mut self, n: usize) -> usize {
        ((self.unit().powf(2.6)) * n as f64) as usize % n.max(1)
    }
}

#[rustfmt::skip]
const SPANISH: &[&str] = &[
    "que", "de", "la", "el", "en", "y", "a", "los", "se", "del", "las", "un", "por", "con", "no",
    "una", "su", "para", "es", "al", "lo", "como", "más", "pero", "sus", "le", "ya", "o", "este",
    "sí", "porque", "esta", "entre", "cuando", "muy", "sin", "sobre", "también", "me", "hasta",
    "hay", "donde", "quien", "desde", "todo", "nos", "durante", "todos", "uno", "les", "ni",
    "contra", "otros", "ese", "eso", "ante", "ellos", "esto", "mí", "antes", "algunos", "qué",
    "unos", "yo", "otro", "otras", "otra", "él", "tanto", "esa", "estos", "mucho", "quienes",
    "nada", "muchos", "cual", "poco", "ella", "estar", "estas", "algunas", "algo", "nosotros",
    "hola", "gracias", "mañana", "después", "reunión", "revisión", "propuesta", "factura",
    "pendiente", "envío", "pedido", "cotización", "contrato", "firma", "documento", "adjunto",
    "versión", "cambios", "cliente", "proveedor", "presupuesto", "pago", "transferencia",
    "llamada", "teléfono", "correo", "mensaje", "respuesta", "pregunta", "duda", "semana", "lunes",
    "martes", "miércoles", "jueves", "viernes", "sábado", "domingo", "hoy", "ayer", "tarde",
    "noche", "temprano", "pronto", "listo", "revisar", "enviar", "confirmar", "aprobar",
    "rechazar", "subir", "bajar", "abrir", "cerrar", "terminar", "empezar", "pruebas", "pasan",
    "fallan", "error", "arreglo", "rama", "servidor", "despliegue", "página", "diseño", "texto",
    "imagen", "fotos", "video", "archivo", "carpeta", "enlace", "acceso", "contraseña", "usuario",
    "cuenta", "equipo", "proyecto", "tarea", "fecha", "plazo", "entrega", "calendario", "agenda",
    "oficina", "casa", "viaje", "vuelo", "hotel", "reserva", "mesa", "cena", "almuerzo", "café",
    "cumpleaños", "familia", "niños", "colegio", "médico", "cita", "farmacia", "compras",
    "mercado", "precio", "descuento", "oferta", "garantía", "devolución", "inventario", "bodega",
    "camión", "dirección", "ciudad", "información", "atención", "solución", "decisión", "opción",
    "situación", "razón", "corazón", "canción", "jamás", "quizás", "además", "aquí", "allí", "así",
    "según", "año", "años", "niño", "señal", "pequeño", "español", "compañía", "campaña",
    "montaña", "baño", "cariño", "sueño", "otoño", "pingüino", "vergüenza", "lingüística", "ñandú",
    "acción", "análisis", "público", "único", "rápido", "último", "crédito", "débito", "número",
    "teléfonos", "código", "técnico", "económico", "jurídico", "trámite", "nómina", "cálculo",
];

#[rustfmt::skip]
const ENGLISH: &[&str] = &[
    "the", "be", "to", "of", "and", "a", "in", "that", "have", "it", "for", "not", "on", "with",
    "he", "as", "you", "do", "at", "this", "but", "his", "by", "from", "they", "we", "say", "her",
    "she", "or", "an", "will", "my", "one", "all", "would", "there", "their", "what", "so", "up",
    "out", "if", "about", "who", "get", "which", "go", "me", "when", "make", "can", "like", "time",
    "no", "just", "him", "know", "take", "people", "into", "year", "your", "good", "some", "could",
    "them", "see", "other", "than", "then", "now", "hi", "thanks", "tomorrow", "today",
    "yesterday", "meeting", "review", "proposal", "invoice", "overdue", "payment", "delivery",
    "shipping", "order", "quote", "contract", "signature", "document", "attached", "version",
    "changes", "customer", "supplier", "budget", "transfer", "call", "phone", "email", "message",
    "reply", "question", "issue", "week", "monday", "tuesday", "wednesday", "thursday", "friday",
    "weekend", "morning", "evening", "soon", "ready", "check", "send", "confirm", "approve",
    "reject", "push", "merge", "deploy", "tests", "passing", "failing", "error", "fix", "branch",
    "server", "release", "page", "design", "draft", "image", "photos", "file", "folder", "link",
    "access", "password", "user", "account", "team", "project", "task", "deadline", "schedule",
    "calendar", "office", "home", "trip", "flight", "hotel", "booking", "table", "dinner", "lunch",
    "coffee", "birthday", "family", "kids", "school", "doctor", "appointment", "shopping", "price",
    "discount", "warranty", "refund", "inventory", "warehouse", "truck", "address", "city", "café",
    "résumé", "naïve", "façade", "jalapeño", "piñata", "déjà", "fiancée", "coöperate", "über",
    "señor", "rendezvous", "crème", "brûlée",
];

/// First names for authors. Common names, not anyone in particular.
#[rustfmt::skip]
const NAMES: &[&str] = &[
    "Laura", "Andrés", "Sofía", "Camila", "Valentina", "Martín", "Inés", "Tomás", "Lucía", "Óscar",
    "Ramón", "Begoña", "Zoë", "Chloé", "Renée", "Noël", "Joaquín", "Mónica", "Íñigo", "Ángela",
    "Raúl", "Jesús", "Verónica", "Héctor", "Iván", "Adrián", "Rubén", "Nicolás", "Emma", "Oliver",
    "Grace", "Liam", "Nora", "Ethan", "Maya", "Lucas", "Isla", "Owen",
];

#[rustfmt::skip]
const SURNAMES: &[&str] = &[
    "Méndez", "Ruiz", "Ramírez", "Torres", "Ortiz", "Gómez", "Peña", "Núñez", "Muñoz", "Ibáñez",
    "Velásquez", "Suárez", "Domínguez", "Jiménez", "Castaño", "Ospina", "Prado", "Hale", "Moreau",
    "Brooks", "Lindqvist", "Okafor", "Novak", "Kowalski", "Abara", "Quinn",
];

#[rustfmt::skip]
const SYLLABLES: &[&str] = &[
    "ra", "mo", "ti", "lu", "ce", "pa", "ño", "sé", "tá", "ló", "bri", "gan", "der", "vel", "quin",
    "tor", "mar", "lin", "sú", "dú", "ki", "zo", "fe", "ga", "hu", "ji", "ver", "ción", "ría",
    "mún", "tri", "pla", "ston", "wick", "ley", "ton", "berg", "sky", "ell", "ash",
];

/// A long tail of rare words, as real text has: names of products,
/// places, codes.
fn long_tail(rng: &mut Rng, count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            let parts = 2 + rng.below(3);
            (0..parts)
                .map(|_| SYLLABLES[rng.below(SYLLABLES.len())])
                .collect::<String>()
        })
        .collect()
}

fn sentence(rng: &mut Rng, words: &[&str], tail: &[String], count: usize, out: &mut String) {
    out.clear();
    for index in 0..count {
        if index > 0 {
            out.push(' ');
        }
        let roll = rng.below(100);
        if roll < 12 {
            out.push_str(&tail[rng.skewed(tail.len())]);
        } else if roll < 14 {
            out.push_str(&(rng.below(90_000) + 10_000).to_string());
        } else {
            out.push_str(words[rng.skewed(words.len())]);
        }
        if rng.below(12) == 0 {
            out.push_str(if rng.below(3) == 0 { "?" } else { "." });
        }
    }
}

struct Account {
    key: i64,
    source: &'static str,
    authors: Vec<(i64, String)>,
}

struct Conversation {
    id: i64,
    account: usize,
    spanish: bool,
    mail: bool,
}

const SOURCES: &[(&str, &str)] = &[
    ("mattermost", "channel"),
    ("mail", "mail"),
    ("whatsapp", "direct"),
    ("agent", "agentSession"),
];

fn setup(
    store: &mut Store,
    rng: &mut Rng,
    accounts: usize,
    conversations: usize,
) -> Result<(Vec<Account>, Vec<Conversation>), StoreError> {
    store.write(|w| {
        let mut made = Vec::new();
        for index in 0..accounts {
            let (source, _) = SOURCES[index % SOURCES.len()];
            let id = format!("bench-{source}-{index}");
            let name = format!("Cuenta {index}");
            let account = w.upsert_account(&NewAccount {
                id: &id,
                connector: "bench",
                source,
                name: &name,
            })?;
            let mut authors = Vec::new();
            for person in 0..60 {
                let name = format!(
                    "{} {}",
                    NAMES[rng.below(NAMES.len())],
                    SURNAMES[rng.below(SURNAMES.len())]
                );
                let remote = format!("{id}-u-{person}");
                let identity = w.upsert_identity(
                    account.key,
                    &IdentityUpdate {
                        remote_id: &remote,
                        display_name: Some(&name),
                        address: None,
                        contact: Some(true),
                        is_me: Some(false),
                    },
                    NOW,
                )?;
                authors.push((identity.id, name));
            }
            made.push(Account {
                key: account.key,
                source,
                authors,
            });
        }
        let mut list = Vec::new();
        for index in 0..conversations {
            let account = index % made.len();
            let kind = SOURCES
                .iter()
                .find(|(source, _)| *source == made[account].source)
                .map_or("other", |(_, kind)| kind);
            let remote = format!("c-{index}");
            let title = format!("Conversación {index}");
            let conversation = w.insert_conversation(
                &NewConversation {
                    account_key: made[account].key,
                    remote_id: &remote,
                    kind,
                    title: &title,
                    folder: None,
                    counterpart_id: None,
                    muted: false,
                    following: false,
                    agent_state: None,
                    archived: None,
                    placeholder: false,
                    read_up_to: None,
                    state: TriageStatus::Open,
                },
                NOW,
            )?;
            list.push(Conversation {
                id: conversation.id,
                account,
                spanish: rng.below(10) < 6,
                mail: kind == "mail",
            });
        }
        Ok((made, list))
    })
}

fn fill(
    store: &mut Store,
    rng: &mut Rng,
    total: usize,
    accounts: &[Account],
    conversations: &[Conversation],
    tail: &[String],
) -> Result<Duration, StoreError> {
    let started = Instant::now();
    let mut body = String::new();
    let mut written = 0;
    while written < total {
        let batch = BATCH.min(total - written);
        store.write(|w| {
            for offset in 0..batch {
                let number = written + offset;
                let conversation = &conversations[rng.skewed(conversations.len())];
                let account = &accounts[conversation.account];
                let words = if conversation.spanish {
                    SPANISH
                } else {
                    ENGLISH
                };
                let length = if conversation.mail {
                    40 + rng.below(110)
                } else {
                    3 + rng.below(28)
                };
                sentence(rng, words, tail, length, &mut body);
                let (author_id, author_name) = &account.authors[rng.below(account.authors.len())];
                let remote = format!("m-{number}");
                let sent_at = NOW - SPAN + (number as i64 * (SPAN / total as i64));
                w.upsert_message(&NewMessage {
                    account_key: account.key,
                    conversation_id: conversation.id,
                    remote_id: Some(&remote),
                    client_id: None,
                    author_id: Some(*author_id),
                    author_name,
                    from_me: rng.below(5) == 0,
                    sent_at,
                    body_format: "plain",
                    body: &body,
                    mentions_me: false,
                    to_me: conversation.mail,
                    recipient_count: None,
                    bulk: false,
                    reply_to: None,
                    edited_at: None,
                })?;
            }
            Ok::<_, StoreError>(())
        })?;
        written += batch;
        if written % 100_000 == 0 || written == total {
            println!(
                "  {written:>7} messages, {:.1} s",
                started.elapsed().as_secs_f64()
            );
        }
    }
    Ok(started.elapsed())
}

/// The fixed queries, by kind. Typed as a person would: without accents.
const QUERIES: &[(&str, &[&str])] = &[
    (
        "word typed without accents",
        &[
            "revision",
            "reunion",
            "cotizacion",
            "manana",
            "telefono",
            "pagina",
            "pinguino",
            "cafe",
            "resume",
            "garantia",
        ],
    ),
    (
        "prefix",
        &[
            "factu", "envi", "propu", "meet", "deliv", "presu", "confi", "contra",
        ],
    ),
    (
        "short prefix, while typing",
        &["co", "con", "re", "pa", "the"],
    ),
    (
        "two words",
        &[
            "factura pendiente",
            "reunion manana",
            "meeting tomorrow",
            "envio pedido",
            "invoice overdue",
            "contrato firma",
            "pruebas pasan",
        ],
    ),
    ("very common word", &["hola", "gracias", "thanks"]),
    ("name", &["andres", "sofia", "nunez"]),
];

/// Results per search, as the app asks for them.
const LIMIT: u32 = 50;

fn percentile(sorted: &[Duration], fraction: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let index = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Times every query `rounds` times, after one round that is not counted.
fn measure(store: &Store, rounds: usize) -> Result<(), StoreError> {
    let reader = store.reader();
    for (_, queries) in QUERIES {
        for query in *queries {
            reader.search(query, LIMIT)?;
        }
    }
    let mut all = Vec::new();
    let mut by_query: Vec<(&str, Duration)> = Vec::new();
    println!("  | Kind | p50 | p95 | p99 | Max | Results (mean) |");
    println!("  |---|---:|---:|---:|---:|---:|");
    for (kind, queries) in QUERIES {
        let mut times = Vec::new();
        let mut hits = 0usize;
        let mut per_query: Vec<Vec<Duration>> = vec![Vec::new(); queries.len()];
        for _ in 0..rounds {
            for (index, query) in queries.iter().enumerate() {
                let started = Instant::now();
                let found = reader.search(query, LIMIT)?;
                let took = started.elapsed();
                times.push(took);
                per_query[index].push(took);
                hits += found.len();
            }
        }
        for (query, mut times) in queries.iter().zip(per_query) {
            times.sort();
            by_query.push((query, percentile(&times, 0.95)));
        }
        times.sort();
        println!(
            "  | {kind} | {:.1} ms | {:.1} ms | {:.1} ms | {:.1} ms | {:.0} |",
            ms(percentile(&times, 0.50)),
            ms(percentile(&times, 0.95)),
            ms(percentile(&times, 0.99)),
            ms(*times.last().unwrap_or(&Duration::ZERO)),
            hits as f64 / times.len().max(1) as f64,
        );
        all.extend(times);
    }
    all.sort();
    println!(
        "  | **All** ({} searches) | **{:.1} ms** | **{:.1} ms** | **{:.1} ms** | {:.1} ms | |",
        all.len(),
        ms(percentile(&all, 0.50)),
        ms(percentile(&all, 0.95)),
        ms(percentile(&all, 0.99)),
        ms(*all.last().unwrap_or(&Duration::ZERO)),
    );
    by_query.sort_by_key(|(_, p95)| std::cmp::Reverse(*p95));
    let slowest: Vec<String> = by_query
        .iter()
        .take(5)
        .map(|(query, p95)| format!("\"{query}\" {:.1} ms", ms(*p95)))
        .collect();
    println!("  Slowest queries (p95): {}", slowest.join(", "));
    Ok(())
}

fn size_of(path: &Path) -> u64 {
    ["", "-wal", "-shm"]
        .iter()
        .filter_map(|suffix| {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            std::fs::metadata(PathBuf::from(name)).ok()
        })
        .map(|meta| meta.len())
        .sum()
}

fn remove(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(name));
    }
}

struct Options {
    messages: usize,
    rounds: usize,
    db: PathBuf,
}

fn options() -> Options {
    let mut options = Options {
        messages: 500_000,
        rounds: 20,
        db: std::env::temp_dir().join(format!("acoro-s5-{}.db", std::process::id())),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next();
        match (arg.as_str(), value) {
            ("--messages", Some(value)) => {
                options.messages = value.parse().expect("--messages takes a number");
            }
            ("--rounds", Some(value)) => {
                options.rounds = value.parse().expect("--rounds takes a number");
            }
            ("--db", Some(value)) => options.db = PathBuf::from(value),
            _ => panic!("usage: s5-bench [--messages N] [--rounds N] [--db PATH]"),
        }
    }
    options
}

fn run(options: &Options) -> Result<(), StoreError> {
    let path = &options.db;
    let mut rng = Rng(0x5eed_2026);
    let tail = long_tail(&mut rng, 40_000);
    println!(
        "S5: {} fictional messages in {}",
        options.messages,
        path.display()
    );

    let mut store = Store::open(path, &KEY)?;
    let (accounts, conversations) = setup(&mut store, &mut rng, 12, 8_000)?;
    println!(
        "Accounts: {}, conversations: {}",
        accounts.len(),
        conversations.len()
    );
    let took = fill(
        &mut store,
        &mut rng,
        options.messages,
        &accounts,
        &conversations,
        &tail,
    )?;
    println!(
        "Insert: {:.1} s, {:.0} messages/s (batches of {BATCH} per transaction)",
        took.as_secs_f64(),
        options.messages as f64 / took.as_secs_f64()
    );
    store.checkpoint()?;
    let bytes = size_of(path);
    println!(
        "Size after checkpoint: {:.1} MB ({:.0} bytes per message)",
        bytes as f64 / 1_000_000.0,
        bytes as f64 / options.messages as f64
    );

    println!("Search right after filling, {} rounds:", options.rounds);
    measure(&store, options.rounds)?;

    let started = Instant::now();
    store.optimize_search()?;
    store.checkpoint()?;
    println!(
        "Index optimize: {:.1} s; size: {:.1} MB",
        started.elapsed().as_secs_f64(),
        size_of(path) as f64 / 1_000_000.0
    );
    drop(store);

    let started = Instant::now();
    let store = Store::open(path, &KEY)?;
    let opened = started.elapsed();
    let started = Instant::now();
    store.reader().search("reunion manana", LIMIT)?;
    println!(
        "Opening the database: {:.1} ms; first search: {:.1} ms",
        ms(opened),
        ms(started.elapsed())
    );
    println!(
        "Search after optimize and reopening, {} rounds:",
        options.rounds
    );
    measure(&store, options.rounds)?;
    drop(store);
    Ok(())
}

fn main() {
    let options = options();
    remove(&options.db);
    let result = run(&options);
    remove(&options.db);
    println!("Benchmark database deleted: {}", options.db.display());
    if let Err(error) = result {
        eprintln!("S5 failed: {error}");
        std::process::exit(1);
    }
}
