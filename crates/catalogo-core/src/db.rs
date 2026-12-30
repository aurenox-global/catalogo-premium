//! Persistencia SQLite del catálogo, pedidos y configuración.

use anyhow::Result;
use rusqlite::{params, Connection, Row};

#[derive(Debug, Clone)]
pub struct MediaItem {
    pub id: i64,
    pub titulo: String,
    pub ruta: String,
    pub imagen: Option<String>,
    pub categoria: String,
    pub genero: String,
    pub anio: Option<i32>,
    pub temporada: Option<i32>,
    pub subcategoria: Option<String>,
    pub peso: i64,
    pub sinopsis: String,
    pub elenco: String,
    pub puntuacion: String,
    pub duracion: String,
    pub creador: String,
    pub meta_estado: i64,
    pub agregado: f64,
    /// Marca de novedad puesta por el escaneo automático (0 = no es nuevo).
    pub nuevo: f64,
    /// 1 = finalizada, 0 = en transmisión (por defecto).
    pub finalizada: bool,
}

#[derive(Debug, Clone)]
pub struct Dispositivo {
    pub id: i64,
    pub huella: String,
    pub marca: String,
    pub modelo: String,
    pub user_agent: String,
    pub ip: String,
    pub veces: i64,
    pub primera: f64,
    pub ultima: f64,
}

#[derive(Debug, Clone)]
pub struct Cliente {
    pub id: i64,
    pub nombre: String,
    pub telefono: String,
    pub nota: String,
    pub creado: f64,
    pub ultima: f64,
    pub saldo: f64,
    pub movimientos: i64,
    /// Días que lleva con saldo pendiente desde el último abono.
    pub dias_sin_pagar: i64,
    /// Fecha de vencimiento de la deuda (epoch; 0 = sin vencimiento).
    pub vence: f64,
}

#[derive(Debug, Clone)]
pub struct MovimientoCliente {
    pub id: i64,
    pub cliente_id: i64,
    pub fecha: f64,
    pub tipo: String,
    pub monto: f64,
    pub nota: String,
}

#[derive(Debug, Clone)]
pub struct Root {
    pub id: i64,
    pub ruta: String,
    pub categoria: String,
    pub genero: Option<String>,
    /// Estado por defecto de los títulos nuevos de esta carpeta.
    pub finalizada: bool,
}

#[derive(Debug, Clone)]
pub struct PedidoItem {
    pub media_id: i64,
    pub titulo: String,
    pub ruta: String,
    pub peso: i64,
}

#[derive(Debug, Clone)]
pub struct Copia {
    pub id: i64,
    pub importe: f64,
    pub tipo: String,
    pub fecha: f64,
    pub usb: String,
    pub bytes: i64,
    pub articulos: i64,
    pub pedido_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct DispositivoHw {
    pub id: i64,
    pub huella: String,
    pub nombre: String,
    pub alias: String,
    pub tipo: String,
    pub capacidad: i64,
    pub primera: f64,
    pub ultima: f64,
    pub veces: i64,
    pub copias: i64,
    pub bytes: i64,
    pub importe: f64,
    pub conocido: bool,
    pub bloqueado: bool,
    pub ultima_copia: f64,
}

#[derive(Debug, Clone)]
pub struct DispositivoCopia {
    pub id: i64,
    pub huella: String,
    pub nombre: String,
    pub tipo: String,
    pub conocido: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StatsResumen {
    pub copias: i64,
    pub normales: i64,
    pub conocidas: i64,
    pub bytes: i64,
    pub importe: f64,
    pub dispositivos: i64,
    pub dias_activos: i64,
}

#[derive(Debug, Clone, Default)]
pub struct StatsDia {
    pub fecha: String,
    pub normales: i64,
    pub conocidas: i64,
    pub bytes: i64,
    pub dispositivos: i64,
}

#[derive(Debug, Clone, Default)]
pub struct StatsHora {
    pub hora: i64,
    pub normales: i64,
    pub conocidas: i64,
}

#[derive(Debug, Clone, Default)]
pub struct TopDispositivo {
    pub nombre: String,
    pub tipo: String,
    pub copias: i64,
    pub bytes: i64,
    pub importe: f64,
    pub conocido: bool,
}

#[derive(Debug, Clone)]
pub struct Pedido {
    pub id: i64,
    pub usuario: String,
    pub capacidad: i64,
    pub total: i64,
    pub creado: f64,
    pub estado: String,
    pub copiado_en: f64,
    pub items: Vec<PedidoItem>,
}

pub struct Db {
    pub conn: Connection,
}

impl Db {
    pub fn open(ruta: &str) -> Result<Self> {
        let conn = Connection::open(ruta)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;")?;
        let db = Db { conn };
        db.crear_tablas()?;
        // Bases antiguas: la columna del importe se añade sin perder datos.
        let _ = db
            .conn
            .execute("ALTER TABLE copias ADD COLUMN importe REAL NOT NULL DEFAULT 0", []);
        // Lo añadido en los últimos 3 días antes de existir la marca de novedad
        // se conserva como "Nuevo" al actualizar.
        if db.get_config("migracion_nuevo").ok().flatten().is_none() {
            let _ = db.conn.execute(
                "UPDATE media SET nuevo = agregado WHERE nuevo = 0 AND agregado > ?",
                params![now() - 3.0 * 86_400.0],
            );
            let _ = db.set_config("migracion_nuevo", "1");
        }
        // La música siempre pertenece a la categoría Música, aunque su carpeta
        // se haya añadido por error a otra categoría (Documentales, Infantil...).
        if let Ok(lista) = db.media() {
            for m in lista {
                if crate::parse::es_audio(&m.ruta) && !m.categoria.eq_ignore_ascii_case("Musica") {
                    let _ = db.conn.execute(
                        "UPDATE media SET categoria = 'Musica' WHERE id = ?",
                        params![m.id],
                    );
                }
            }
        }
        Ok(db)
    }

    fn crear_tablas(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS media (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                titulo TEXT,
                ruta TEXT UNIQUE,
                imagen TEXT,
                categoria TEXT,
                genero TEXT,
                anio INTEGER,
                temporada INTEGER,
                subcategoria TEXT,
                agregado REAL,
                peso INTEGER DEFAULT 0,
                sinopsis TEXT DEFAULT '',
                elenco TEXT DEFAULT '',
                meta_estado INTEGER DEFAULT 0,
                meta_buscado REAL DEFAULT 0,
                finalizada INTEGER DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS raices (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ruta TEXT UNIQUE,
                categoria TEXT,
                genero TEXT,
                agregado REAL,
                finalizada INTEGER DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_media_titulo ON media(titulo);
            CREATE INDEX IF NOT EXISTS idx_media_genero ON media(genero);
            CREATE INDEX IF NOT EXISTS idx_media_categoria ON media(categoria);
            CREATE INDEX IF NOT EXISTS idx_media_agregado ON media(agregado);
            CREATE INDEX IF NOT EXISTS idx_media_temporada ON media(temporada);
            CREATE TABLE IF NOT EXISTS config (clave TEXT PRIMARY KEY, valor TEXT);
            CREATE TABLE IF NOT EXISTS copia_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                copia_id INTEGER,
                titulo TEXT,
                peso INTEGER
            );
            CREATE TABLE IF NOT EXISTS copias (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                fecha REAL,
                usb TEXT,
                bytes INTEGER,
                articulos INTEGER,
                pedido_id INTEGER,
                tipo TEXT DEFAULT 'copia',
                importe REAL NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS pedidos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                usuario TEXT,
                capacidad INTEGER,
                total INTEGER,
                creado REAL,
                estado TEXT
            );
            CREATE TABLE IF NOT EXISTS pedido_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                pedido_id INTEGER,
                media_id INTEGER,
                titulo TEXT,
                ruta TEXT,
                peso INTEGER
            );",
        )?;
        let _ = self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS dispositivos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                huella TEXT UNIQUE,
                marca TEXT DEFAULT '',
                modelo TEXT DEFAULT '',
                user_agent TEXT DEFAULT '',
                ip TEXT DEFAULT '',
                veces INTEGER DEFAULT 0,
                primera REAL DEFAULT 0,
                ultima REAL DEFAULT 0
            );",
        );
        let _ = self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS dispositivos_hw (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                huella TEXT UNIQUE,
                nombre TEXT DEFAULT '',
                alias TEXT DEFAULT '',
                tipo TEXT DEFAULT '',
                capacidad INTEGER DEFAULT 0,
                primera REAL DEFAULT 0,
                ultima REAL DEFAULT 0,
                veces INTEGER DEFAULT 0,
                copias INTEGER DEFAULT 0,
                bytes INTEGER DEFAULT 0,
                importe REAL DEFAULT 0,
                conocido INTEGER DEFAULT 0,
                bloqueado INTEGER DEFAULT 0,
                ultima_copia REAL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS eventos_dispositivo (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                epoch REAL DEFAULT 0,
                huella TEXT DEFAULT '',
                nombre TEXT DEFAULT '',
                tipo TEXT DEFAULT '',
                evento TEXT DEFAULT '',
                detalle TEXT DEFAULT '',
                UNIQUE(epoch, huella, evento)
            );
            CREATE INDEX IF NOT EXISTS idx_copias_fecha ON copias(fecha);
            CREATE INDEX IF NOT EXISTS idx_eventos_dispositivo_epoch ON eventos_dispositivo(epoch);
            CREATE TABLE IF NOT EXISTS clientes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                telefono TEXT DEFAULT '',
                nota TEXT DEFAULT '',
                creado REAL DEFAULT 0,
                ultima REAL DEFAULT 0,
                vence REAL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS movimientos_cliente (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                cliente_id INTEGER NOT NULL,
                fecha REAL DEFAULT 0,
                tipo TEXT DEFAULT 'fiado',
                monto REAL DEFAULT 0,
                nota TEXT DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS idx_mov_cliente ON movimientos_cliente(cliente_id);
            CREATE TABLE IF NOT EXISTS excluidas (
                ruta TEXT PRIMARY KEY,
                agregado REAL DEFAULT 0
            );",
        );
        let columnas = [
            ("peso", "INTEGER DEFAULT 0"),
            ("sinopsis", "TEXT DEFAULT ''"),
            ("elenco", "TEXT DEFAULT ''"),
            ("puntuacion", "TEXT DEFAULT ''"),
            ("duracion", "TEXT DEFAULT ''"),
            ("creador", "TEXT DEFAULT ''"),
            ("meta_estado", "INTEGER DEFAULT 0"),
            ("meta_buscado", "REAL DEFAULT 0"),
            ("nuevo", "REAL DEFAULT 0"),
            ("finalizada", "INTEGER DEFAULT 0"),
        ];
        let existentes: Vec<String> = self
            .conn
            .prepare("PRAGMA table_info(media)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (nombre, tipo) in columnas {
            if !existentes.iter().any(|c| c == nombre) {
                self.conn
                    .execute(&format!("ALTER TABLE media ADD COLUMN {} {}", nombre, tipo), [])?;
            }
        }
        let cols_cli: Vec<String> = self
            .conn
            .prepare("PRAGMA table_info(clientes)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let cols_raices: Vec<String> = self
            .conn
            .prepare("PRAGMA table_info(raices)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !cols_raices.iter().any(|c| c == "finalizada") {
            let _ = self
                .conn
                .execute("ALTER TABLE raices ADD COLUMN finalizada INTEGER DEFAULT 0", []);
        }
        if !cols_cli.iter().any(|c| c == "vence") {
            let _ = self
                .conn
                .execute("ALTER TABLE clientes ADD COLUMN vence REAL DEFAULT 0", []);
        }
        let cols_ped: Vec<String> = self
            .conn
            .prepare("PRAGMA table_info(pedidos)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let cols_cop: Vec<String> = self
            .conn
            .prepare("PRAGMA table_info(copias)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !cols_cop.is_empty() && !cols_cop.iter().any(|c| c == "tipo") {
            self.conn
                .execute("ALTER TABLE copias ADD COLUMN tipo TEXT DEFAULT 'copia'", [])?;
        }
        for (nombre, tipo) in [
            ("dispositivo_id", "INTEGER DEFAULT 0"),
            ("dispositivo_nombre", "TEXT DEFAULT ''"),
            ("dispositivo_tipo", "TEXT DEFAULT ''"),
            ("dispositivo_huella", "TEXT DEFAULT ''"),
            ("conocido", "INTEGER DEFAULT 0"),
        ] {
            if !cols_cop.iter().any(|c| c == nombre) {
                self.conn
                    .execute(&format!("ALTER TABLE copias ADD COLUMN {} {}", nombre, tipo), [])?;
            }
        }
        if !cols_ped.iter().any(|c| c == "copiado_en") {
            self.conn
                .execute("ALTER TABLE pedidos ADD COLUMN copiado_en REAL DEFAULT 0", [])?;
        }
        let _ = self.conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_copias_dispositivo ON copias(dispositivo_id);",
        );
        Ok(())
    }

    pub fn agregar_media(
        &self,
        titulo: &str,
        ruta: &str,
        imagen: Option<&str>,
        categoria: &str,
        genero: &str,
        anio: Option<i32>,
        temporada: Option<i32>,
        subcategoria: Option<&str>,
        peso: i64,
    ) -> Result<bool> {
        self.agregar_media_estado(
            titulo,
            ruta,
            imagen,
            categoria,
            genero,
            anio,
            temporada,
            subcategoria,
            peso,
            false,
        )
    }

    /// Igual que `agregar_media`, pero permite fijar de una vez si el título
    /// nuevo se marca como finalizado (estado elegido al añadir la carpeta).
    #[allow(clippy::too_many_arguments)]
    pub fn agregar_media_estado(
        &self,
        titulo: &str,
        ruta: &str,
        imagen: Option<&str>,
        categoria: &str,
        genero: &str,
        anio: Option<i32>,
        temporada: Option<i32>,
        subcategoria: Option<&str>,
        peso: i64,
        finalizada: bool,
    ) -> Result<bool> {
        let existente: Option<(i64, i64)> = self
            .conn
            .query_row("SELECT id, peso FROM media WHERE ruta = ?", params![ruta], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .ok();
        if let Some((id, peso_actual)) = existente {
            if peso > 0 && peso != peso_actual {
                self.conn
                    .execute("UPDATE media SET peso = ? WHERE id = ?", params![peso, id])?;
            }
            return Ok(false);
        }
        self.conn.execute(
            "INSERT INTO media (titulo, ruta, imagen, categoria, genero, anio, temporada, subcategoria, agregado, peso, finalizada)
             VALUES (?,?,?,?,?,?,?,?,?,?,?)",
            params![titulo, ruta, imagen, categoria, genero, anio, temporada, subcategoria, now(), peso, if finalizada { 1 } else { 0 }],
        )?;
        Ok(true)
    }

    pub fn set_categoria(&self, ruta: &str, categoria: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE media SET categoria = ? WHERE ruta = ?",
            params![categoria, ruta],
        )?;
        Ok(())
    }

    /// Marca un título como novedad detectada por el escaneo automático.
    pub fn marcar_nuevo(&self, ruta: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE media SET nuevo = ? WHERE ruta = ?",
            params![now(), ruta],
        )?;
        Ok(())
    }

    pub fn agregar_raiz(
        &self,
        ruta: &str,
        categoria: &str,
        genero: Option<&str>,
        finalizada: bool,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO raices (ruta, categoria, genero, agregado, finalizada) VALUES (?,?,?,?,?)
             ON CONFLICT(ruta) DO UPDATE SET categoria=excluded.categoria, genero=excluded.genero, finalizada=excluded.finalizada",
            params![ruta, categoria, genero, now(), if finalizada { 1 } else { 0 }],
        )?;
        Ok(())
    }

    fn fila_media(row: &Row) -> rusqlite::Result<MediaItem> {
        Ok(MediaItem {
            id: row.get(0)?,
            titulo: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ruta: row.get(2)?,
            imagen: row.get(3)?,
            categoria: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            genero: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
            anio: row.get(6)?,
            temporada: row.get(7)?,
            subcategoria: row.get(8)?,
            peso: row.get::<_, Option<i64>>(9)?.unwrap_or(0),
            sinopsis: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
            elenco: row.get::<_, Option<String>>(11)?.unwrap_or_default(),
            puntuacion: row.get::<_, Option<String>>(16)?.unwrap_or_default(),
            duracion: row.get::<_, Option<String>>(17)?.unwrap_or_default(),
            creador: row.get::<_, Option<String>>(18)?.unwrap_or_default(),
            meta_estado: row.get::<_, Option<i64>>(12)?.unwrap_or(0),
            agregado: row.get::<_, Option<f64>>(13)?.unwrap_or(0.0),
            nuevo: row.get::<_, Option<f64>>(14)?.unwrap_or(0.0),
            finalizada: row.get::<_, Option<i64>>(15)?.unwrap_or(0) != 0,
        })
    }

    pub fn media(&self) -> Result<Vec<MediaItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, titulo, ruta, imagen, categoria, genero, anio, temporada, subcategoria, peso, sinopsis, elenco, meta_estado, agregado, nuevo, finalizada, puntuacion, duracion, creador
             FROM media ORDER BY titulo COLLATE NOCASE",
        )?;
        let items = stmt
            .query_map([], Self::fila_media)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(items)
    }

    pub fn raices(&self) -> Result<Vec<Root>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, ruta, categoria, genero, finalizada FROM raices ORDER BY id")?;
        let items = stmt
            .query_map([], |r| {
                Ok(Root {
                    id: r.get(0)?,
                    ruta: r.get(1)?,
                    categoria: r.get(2)?,
                    genero: r.get(3)?,
                    finalizada: r.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(items)
    }

    pub fn get_config(&self, clave: &str) -> Result<Option<String>> {
        let v = self
            .conn
            .query_row("SELECT valor FROM config WHERE clave = ?", params![clave], |r| r.get(0))
            .ok();
        Ok(v)
    }

    pub fn set_config(&self, clave: &str, valor: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO config (clave, valor) VALUES (?,?) ON CONFLICT(clave) DO UPDATE SET valor=excluded.valor",
            params![clave, valor],
        )?;
        Ok(())
    }

    /// true si esa ruta ya está en el catálogo.
    pub fn ruta_existe(&self, ruta: &str) -> bool {
        self.conn
            .query_row("SELECT 1 FROM media WHERE ruta = ?", params![ruta], |_| Ok(()))
            .is_ok()
    }

    pub fn borrar_media(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM media WHERE id = ?", params![id])?;
        Ok(())
    }

    /// Actualiza la ruta de una carpeta raíz cuando se renombra en disco.
    pub fn set_raiz_por_ruta(&self, vieja: &str, nueva: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE raices SET ruta = ? WHERE ruta = ?",
            params![nueva, vieja],
        )?;
        Ok(())
    }

    /// Reemplaza el prefijo de unidad (p. ej. "D:" -> "L:") en todas las
    /// rutas guardadas: raíces, títulos, portadas, pedidos y exclusiones.
    pub fn remapa_prefijo_letra(&self, viejo: &str, nuevo: &str) -> Result<usize> {
        let vl = viejo.to_lowercase();
        let nl = nuevo.to_uppercase();
        let n = viejo.chars().count();
        let mut total = 0usize;
        for (tabla, col, upsert) in [
            ("raices", "ruta", true),
            ("media", "ruta", true),
            ("media", "imagen", false),
            ("pedido_items", "ruta", false),
            ("excluidas", "ruta", true),
        ] {
            let orden = if upsert { " OR REPLACE" } else { "" };
            let consulta = format!(
                "UPDATE{} {} SET {}=?1 || substr({}, ?2) WHERE {} IS NOT NULL AND lower(substr({},1,?3))=?4",
                orden, tabla, col, col, col, col
            );
            total += self.conn.execute(&consulta, params![nl, (n + 1) as i64, n as i64, vl])?;
        }
        Ok(total)
    }

    /// Marca un título como finalizado o en transmisión.
    pub fn set_finalizada(&self, id: i64, finalizada: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE media SET finalizada = ? WHERE id = ?",
            params![if finalizada { 1 } else { 0 }, id],
        )?;
        Ok(())
    }

    /// Aplica el estado a todos los títulos que cuelgan de una carpeta raíz.
    pub fn set_finalizada_ruta(&self, raiz: &str, finalizada: bool) -> Result<()> {
        let base = raiz.trim().trim_end_matches(['\\', '/']).to_lowercase();
        if base.is_empty() {
            return Ok(());
        }
        let barra = format!("{}\\", base);
        let barra_unix = format!("{}/", base);
        for m in self.media()? {
            let r = m.ruta.trim().trim_end_matches(['\\', '/']).to_lowercase();
            if r == base || r.starts_with(&barra) || r.starts_with(&barra_unix) {
                self.set_finalizada(m.id, finalizada)?;
            }
        }
        Ok(())
    }

    /// Guarda una carpeta para que el escaneo no la vuelva a añadir.
    pub fn excluir(&self, ruta: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO excluidas (ruta, agregado) VALUES (?,?)",
            params![ruta.trim(), now()],
        )?;
        Ok(())
    }

    pub fn quitar_exclusion(&self, ruta: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM excluidas WHERE lower(ruta) = lower(?)",
            params![ruta.trim()],
        )?;
        Ok(())
    }

    pub fn excluidas(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT ruta FROM excluidas ORDER BY ruta COLLATE NOCASE")?;
        let filas = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    /// Guarda una conexión de teléfono. Cuenta una vez por sesión (60 s).
    pub fn registrar_conexion(
        &self,
        huella: &str,
        marca: &str,
        modelo: &str,
        user_agent: &str,
        ip: &str,
    ) -> Result<()> {
        let ahora = now();
        let existente: Option<(i64, f64, i64)> = self
            .conn
            .query_row(
                "SELECT id, COALESCE(ultima,0), COALESCE(veces,0) FROM dispositivos WHERE huella = ?",
                params![huella],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok();
        if let Some((id, ultima, veces)) = existente {
            let nuevas = if ahora - ultima > 60.0 { veces + 1 } else { veces };
            self.conn.execute(
                "UPDATE dispositivos SET marca=?, modelo=?, user_agent=?, ip=?, veces=?, ultima=? WHERE id=?",
                params![marca, modelo, user_agent, ip, nuevas, ahora, id],
            )?;
        } else {
            self.conn.execute(
                "INSERT INTO dispositivos (huella, marca, modelo, user_agent, ip, veces, primera, ultima)
                 VALUES (?,?,?,?,?,1,?,?)",
                params![huella, marca, modelo, user_agent, ip, ahora, ahora],
            )?;
        }
        Ok(())
    }

    /// Crea o actualiza un dispositivo hardware (USB, teléfono, WiFi) y devuelve su id.
    pub fn asegurar_dispositivo_hw(
        &self,
        huella: &str,
        nombre: &str,
        tipo_disp: &str,
        capacidad: i64,
    ) -> Result<i64> {
        let ahora = now();
        if let Ok(id) = self.conn.query_row(
            "SELECT id FROM dispositivos_hw WHERE huella = ?",
            params![huella],
            |r| r.get::<_, i64>(0),
        ) {
            let _ = self.conn.execute(
                "UPDATE dispositivos_hw SET
                    nombre = CASE WHEN ? <> '' THEN ? ELSE nombre END,
                    tipo = CASE WHEN ? <> '' THEN ? ELSE tipo END,
                    capacidad = CASE WHEN ? > 0 THEN ? ELSE capacidad END,
                    ultima = CASE WHEN ultima = 0 THEN ? ELSE ultima END
                 WHERE id = ?",
                params![nombre, nombre, tipo_disp, tipo_disp, capacidad, capacidad, ahora, id],
            );
            return Ok(id);
        }
        let _ = self.conn.execute(
            "INSERT OR IGNORE INTO dispositivos_hw (huella, nombre, tipo, capacidad, primera, ultima, veces)
             VALUES (?,?,?,?,?,?,0)",
            params![huella, nombre, tipo_disp, capacidad, ahora, ahora],
        );
        let id: i64 = self.conn.query_row(
            "SELECT id FROM dispositivos_hw WHERE huella = ?",
            params![huella],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    /// Registra un evento de conexión/desconexión. Devuelve (id, era_nuevo).
    #[allow(clippy::too_many_arguments)]
    pub fn registrar_evento_hw(
        &self,
        epoch: f64,
        huella: &str,
        nombre: &str,
        tipo_disp: &str,
        evento: &str,
        detalle: &str,
        capacidad: i64,
    ) -> Result<(i64, bool)> {
        let existia = self
            .conn
            .query_row(
                "SELECT id FROM dispositivos_hw WHERE huella = ?",
                params![huella],
                |r| r.get::<_, i64>(0),
            )
            .ok();
        let nuevo = existia.is_none();
        let id = match existia {
            Some(id) => id,
            None => self.asegurar_dispositivo_hw(huella, nombre, tipo_disp, capacidad)?,
        };
        let insertado = self.conn.execute(
            "INSERT OR IGNORE INTO eventos_dispositivo (epoch, huella, nombre, tipo, evento, detalle)
             VALUES (?,?,?,?,?,?)",
            params![epoch, huella, nombre, tipo_disp, evento, detalle],
        )?;
        if insertado > 0 {
            self.conn.execute(
                "UPDATE dispositivos_hw SET
                    ultima = MAX(ultima, ?),
                    veces = veces + CASE WHEN ? = 'conectado' THEN 1 ELSE 0 END,
                    nombre = CASE WHEN ? <> '' THEN ? ELSE nombre END,
                    tipo = CASE WHEN ? <> '' THEN ? ELSE tipo END,
                    capacidad = CASE WHEN ? > 0 THEN ? ELSE capacidad END
                 WHERE id = ?",
                params![
                    epoch,
                    evento,
                    nombre,
                    nombre,
                    tipo_disp,
                    tipo_disp,
                    capacidad,
                    capacidad,
                    id
                ],
            )?;
        }
        Ok((id, nuevo))
    }

    pub fn dispositivos_hw(&self) -> Result<Vec<DispositivoHw>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, COALESCE(huella,''), COALESCE(nombre,''), COALESCE(alias,''),
                    COALESCE(tipo,''), COALESCE(capacidad,0), COALESCE(primera,0), COALESCE(ultima,0),
                    COALESCE(veces,0), COALESCE(copias,0), COALESCE(bytes,0),
                    CAST(COALESCE(importe,0) AS REAL), COALESCE(conocido,0), COALESCE(bloqueado,0),
                    COALESCE(ultima_copia,0)
             FROM dispositivos_hw
             ORDER BY COALESCE(conocido,0) DESC, COALESCE(ultima,0) DESC",
        )?;
        let filas = stmt
            .query_map([], |r| {
                Ok(DispositivoHw {
                    id: r.get(0)?,
                    huella: r.get(1)?,
                    nombre: r.get(2)?,
                    alias: r.get(3)?,
                    tipo: r.get(4)?,
                    capacidad: r.get(5)?,
                    primera: r.get(6)?,
                    ultima: r.get(7)?,
                    veces: r.get(8)?,
                    copias: r.get(9)?,
                    bytes: r.get(10)?,
                    importe: r.get(11)?,
                    conocido: r.get::<_, i64>(12)? != 0,
                    bloqueado: r.get::<_, i64>(13)? != 0,
                    ultima_copia: r.get(14)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn dispositivo_por_huella(&self, huella: &str) -> Result<Option<DispositivoHw>> {
        Ok(self
            .dispositivos_hw()?
            .into_iter()
            .find(|d| d.huella == huella))
    }

    pub fn actualizar_dispositivo_hw(
        &self,
        id: i64,
        alias: Option<&str>,
        conocido: Option<bool>,
        bloqueado: Option<bool>,
    ) -> Result<()> {
        if let Some(a) = alias {
            self.conn
                .execute("UPDATE dispositivos_hw SET alias = ? WHERE id = ?", params![a, id])?;
        }
        if let Some(c) = conocido {
            self.conn.execute(
                "UPDATE dispositivos_hw SET conocido = ? WHERE id = ?",
                params![if c { 1 } else { 0 }, id],
            )?;
        }
        if let Some(b) = bloqueado {
            self.conn.execute(
                "UPDATE dispositivos_hw SET bloqueado = ? WHERE id = ?",
                params![if b { 1 } else { 0 }, id],
            )?;
        }
        Ok(())
    }

    pub fn dispositivos(&self) -> Result<Vec<Dispositivo>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, huella, COALESCE(marca,''), COALESCE(modelo,''), COALESCE(user_agent,''),
                    COALESCE(ip,''), COALESCE(veces,0), COALESCE(primera,0), COALESCE(ultima,0)
             FROM dispositivos ORDER BY ultima DESC",
        )?;
        let filas = stmt
            .query_map([], |r| {
                Ok(Dispositivo {
                    id: r.get(0)?,
                    huella: r.get(1)?,
                    marca: r.get(2)?,
                    modelo: r.get(3)?,
                    user_agent: r.get(4)?,
                    ip: r.get(5)?,
                    veces: r.get(6)?,
                    primera: r.get(7)?,
                    ultima: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    /// Renombra un género en todo el catálogo (y en las carpetas raíz).
    pub fn renombrar_genero(&self, viejo: &str, nuevo: &str) -> Result<usize> {
        let n = self.conn.execute(
            "UPDATE media SET genero = ? WHERE lower(genero) = lower(?)",
            params![nuevo, viejo],
        )?;
        let _ = self.conn.execute(
            "UPDATE raices SET genero = ? WHERE lower(COALESCE(genero,'')) = lower(?)",
            params![nuevo, viejo],
        );
        Ok(n)
    }

    /// Asigna un género a todos los títulos cuya ruta empieza por el prefijo
    /// (p. ej. una subcarpeta de género dentro de una carpeta de películas).
    pub fn set_genero_prefijo(&self, prefijo: &str, genero: &str) -> Result<usize> {
        let n = self.conn.execute(
            "UPDATE media SET genero = ?1 WHERE substr(ruta, 1, length(?2)) = ?2",
            params![genero, prefijo],
        )?;
        Ok(n)
    }

    /// Borra una carpeta raíz (sin tocar los archivos del disco).
    pub fn borrar_raiz(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM raices WHERE id = ?", params![id])?;
        Ok(())
    }

    /// Quita del catálogo todo lo que esté dentro de esa ruta.
    /// Devuelve cuántos títulos se quitaron; los archivos no se tocan.
    /// Borra del catálogo todos los títulos de una categoría (no toca archivos).
    pub fn borrar_media_categoria(&self, categoria: &str) -> Result<usize> {
        let n = self.conn.execute(
            "DELETE FROM media WHERE lower(trim(categoria)) = lower(trim(?))",
            params![categoria],
        )?;
        Ok(n)
    }

    /// Borra las carpetas de origen registradas para una categoría.
    pub fn borrar_raices_categoria(&self, categoria: &str) -> Result<usize> {
        let n = self.conn.execute(
            "DELETE FROM raices WHERE lower(trim(categoria)) = lower(trim(?))",
            params![categoria],
        )?;
        Ok(n)
    }

    /// Borra todo el catálogo (títulos y carpetas de origen), sin tocar archivos.
    pub fn borrar_todo_catalogo(&self) -> Result<usize> {
        let n = self.conn.execute("DELETE FROM media", [])?;
        let _ = self.conn.execute("DELETE FROM raices", []);
        Ok(n)
    }

    pub fn borrar_media_de_ruta(&self, raiz: &str) -> Result<usize> {
        let base = raiz
            .trim()
            .trim_end_matches(['\\', '/'])
            .to_lowercase();
        if base.is_empty() {
            return Ok(0);
        }
        let barra = format!("{}\\", base);
        let barra_unix = format!("{}/", base);
        let mut stmt = self.conn.prepare("SELECT id, ruta FROM media")?;
        let filas = stmt
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        let mut quitados = 0usize;
        for (id, ruta) in filas {
            let r = ruta.to_lowercase();
            if r == base || r.starts_with(&barra) || r.starts_with(&barra_unix) {
                self.conn
                    .execute("DELETE FROM media WHERE id = ?", params![id])?;
                quitados += 1;
            }
        }
        Ok(quitados)
    }

    /// items: (media_id, titulo, ruta, peso)
    pub fn crear_pedido(
        &self,
        usuario: &str,
        capacidad: i64,
        items: &[(i64, String, String, i64)],
    ) -> Result<i64> {
        let total: i64 = items.iter().map(|i| i.3).sum();
        self.conn.execute(
            "INSERT INTO pedidos (usuario, capacidad, total, creado, estado) VALUES (?,?,?,?,?)",
            params![usuario, capacidad, total, now(), "pendiente"],
        )?;
        let id = self.conn.last_insert_rowid();
        for (media_id, titulo, ruta, peso) in items {
            self.conn.execute(
                "INSERT INTO pedido_items (pedido_id, media_id, titulo, ruta, peso) VALUES (?,?,?,?,?)",
                params![id, media_id, titulo, ruta, peso],
            )?;
        }
        Ok(id)
    }

    pub fn pedidos(&self) -> Result<Vec<Pedido>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, usuario, capacidad, total, creado, estado, copiado_en FROM pedidos ORDER BY id DESC",
        )?;
        let base: Vec<Pedido> = stmt
            .query_map([], |r| {
                Ok(Pedido {
                    id: r.get(0)?,
                    usuario: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    capacidad: r.get(2)?,
                    total: r.get(3)?,
                    creado: r.get(4)?,
                    estado: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    copiado_en: r.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
                    items: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut salida = Vec::with_capacity(base.len());
        let mut items_stmt = self.conn.prepare(
            "SELECT media_id, titulo, ruta, peso FROM pedido_items WHERE pedido_id = ? ORDER BY id",
        )?;
        for mut p in base {
            let items = items_stmt
                .query_map(params![p.id], |r| {
                    Ok(PedidoItem {
                        media_id: r.get(0)?,
                        titulo: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        ruta: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        peso: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            p.items = items;
            salida.push(p);
        }
        Ok(salida)
    }

    pub fn set_ruta(&self, id: i64, ruta: &str) -> Result<()> {
        self.conn
            .execute("UPDATE media SET ruta = ? WHERE id = ?", params![ruta, id])?;
        Ok(())
    }

    pub fn set_raiz_ruta(&self, id: i64, ruta: &str) -> Result<()> {
        self.conn
            .execute("UPDATE raices SET ruta = ? WHERE id = ?", params![ruta, id])?;
        Ok(())
    }

    pub fn set_imagen(&self, id: i64, imagen: &str) -> Result<()> {
        self.conn
            .execute("UPDATE media SET imagen = ? WHERE id = ?", params![imagen, id])?;
        Ok(())
    }

    /// Deja el título sin portada (tras borrar la imagen elegida).
    pub fn borrar_imagen(&self, id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE media SET imagen = NULL WHERE id = ?", params![id])?;
        Ok(())
    }

    /// Restaura el programa de fábrica: vacía catálogo, clientes, historial,
    /// exclusiones y configuración. No toca la licencia (está fuera de la BD).
    pub fn restaurar_fabrica(&self) -> Result<()> {
        self.conn.execute_batch(
            "DELETE FROM media;
             DELETE FROM raices;
             DELETE FROM pedidos;
             DELETE FROM pedido_items;
             DELETE FROM copias;
             DELETE FROM copia_items;
             DELETE FROM clientes;
             DELETE FROM movimientos_cliente;
             DELETE FROM excluidas;
             DELETE FROM config;
             DELETE FROM sqlite_sequence WHERE name IN ('media','raices','pedidos','pedido_items','copias','copia_items','clientes','movimientos_cliente');",
        )?;
        Ok(())
    }

    /// Guarda la reseña y el elenco obtenidos de internet.
    /// Borra reseñas/elenco y las portadas descargadas de internet para que
    /// se vuelvan a buscar con la versión corregida del buscador. Las
    /// portadas locales del usuario se conservan.
    pub fn limpiar_meta(&self) -> Result<usize> {
        let n = self.conn.execute(
            "UPDATE media SET sinopsis = '', elenco = '', meta_estado = 0,
             imagen = CASE WHEN imagen LIKE '%portadas_web%' THEN NULL ELSE imagen END
             WHERE lower(categoria) <> 'musica'",
            [],
        )?;
        Ok(n)
    }

    pub fn set_meta(&self, id: i64, sinopsis: &str, elenco: &str, estado: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE media SET sinopsis = ?, elenco = ?, meta_estado = ?, meta_buscado = ? WHERE id = ?",
            params![sinopsis, elenco, estado, now(), id],
        )?;
        Ok(())
    }

    /// Quita del catalogo las portadas descargadas de internet (carpeta
    /// portadas_web) para que se vuelvan a buscar cuando haga falta.
    pub fn limpiar_portadas_descargadas(&self) -> Result<usize> {
        let n = self.conn.execute(
            "UPDATE media SET imagen = NULL, meta_estado = 0 WHERE imagen LIKE '%portadas_web%'",
            [],
        )?;
        Ok(n)
    }

    /// Datos que se muestran en la ficha al publicar en WhatsApp/Telegram.
    pub fn set_publicacion(
        &self,
        id: i64,
        puntuacion: &str,
        duracion: &str,
        creador: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE media SET puntuacion = ?, duracion = ?, creador = ? WHERE id = ?",
            params![puntuacion, duracion, creador, id],
        )?;
        Ok(())
    }

    pub fn set_peso(&self, id: i64, peso: i64) -> Result<()> {
        self.conn
            .execute("UPDATE media SET peso = ? WHERE id = ?", params![peso, id])?;
        Ok(())
    }

    pub fn marcar_pedido(&self, id: i64, estado: &str) -> Result<()> {
        if estado == "copiado" {
            self.conn.execute(
                "UPDATE pedidos SET estado = ?, copiado_en = ? WHERE id = ?",
                params![estado, now(), id],
            )?;
        } else {
            self.conn
                .execute("UPDATE pedidos SET estado = ? WHERE id = ?", params![estado, id])?;
        }
        Ok(())
    }

    pub fn registrar_copia(
        &self,
        fecha: f64,
        usb: &str,
        bytes: i64,
        articulos: i64,
        pedido_id: Option<i64>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO copias (fecha, usb, bytes, articulos, pedido_id) VALUES (?,?,?,?,?)",
            params![fecha, usb, bytes, articulos, pedido_id],
        )?;
        Ok(())
    }

    pub fn migrar_copias_desde_pedidos(&self) -> Result<()> {
        self.conn.execute(
            "INSERT INTO copias (fecha, usb, bytes, articulos, pedido_id)
             SELECT p.copiado_en, 'USB', p.total,
                    (SELECT COUNT(*) FROM pedido_items i WHERE i.pedido_id = p.id),
                    p.id
             FROM pedidos p
             WHERE p.estado = 'copiado' AND COALESCE(p.copiado_en,0) > 0
               AND NOT EXISTS (SELECT 1 FROM copias c WHERE c.pedido_id = p.id)",
            [],
        )?;
        Ok(())
    }

    pub fn copia_items(&self, copia_id: i64) -> Result<Vec<(String, i64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT titulo, peso FROM copia_items WHERE copia_id = ? ORDER BY id")?;
        let filas = stmt
            .query_map(params![copia_id], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn registrar_copia_detalle(
        &self,
        fecha: f64,
        usb: &str,
        bytes: i64,
        articulos: i64,
        pedido_id: Option<i64>,
        items: &[(String, i64)],
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO copias (fecha, usb, bytes, articulos, pedido_id, tipo) VALUES (?,?,?,?,?,'copia')",
            params![fecha, usb, bytes, articulos, pedido_id],
        )?;
        let id = self.conn.last_insert_rowid();
        for (titulo, peso) in items {
            self.conn.execute(
                "INSERT INTO copia_items (copia_id, titulo, peso) VALUES (?,?,?)",
                params![id, titulo, peso],
            )?;
        }
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn registrar_copia_tipo(
        &self,
        fecha: f64,
        usb: &str,
        bytes: i64,
        articulos: i64,
        pedido_id: Option<i64>,
        tipo: &str,
        importe: f64,
        items: &[(String, i64)],
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO copias (fecha, usb, bytes, articulos, pedido_id, tipo, importe) VALUES (?,?,?,?,?,?,?)",
            params![fecha, usb, bytes, articulos, pedido_id, tipo, importe],
        )?;
        let id = self.conn.last_insert_rowid();
        for (titulo, peso) in items {
            self.conn.execute(
                "INSERT INTO copia_items (copia_id, titulo, peso) VALUES (?,?,?)",
                params![id, titulo, peso],
            )?;
        }
        Ok(id)
    }

    pub fn registrar_copia_explorador(
        &self,
        fecha: f64,
        usb: &str,
        bytes: i64,
        importe: f64,
        items: &[(String, i64)],
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO copias (fecha, usb, bytes, articulos, pedido_id, tipo, importe) VALUES (?,?,?,?,NULL,'explorador',?)",
            params![fecha, usb, bytes, items.len() as i64, importe],
        )?;
        let id = self.conn.last_insert_rowid();
        for (titulo, peso) in items {
            self.conn.execute(
                "INSERT INTO copia_items (copia_id, titulo, peso) VALUES (?,?,?)",
                params![id, titulo, peso],
            )?;
        }
        Ok(id)
    }

    /// Registra una copia asociada a un dispositivo (USB, teléfono...) y actualiza
    /// los acumulados del dispositivo. Mantiene las copias antiguas intactas.
    #[allow(clippy::too_many_arguments)]
    pub fn registrar_copia_disp(
        &self,
        fecha: f64,
        usb: &str,
        bytes: i64,
        articulos: i64,
        pedido_id: Option<i64>,
        tipo: &str,
        importe: f64,
        items: &[(String, i64)],
        disp: Option<&DispositivoCopia>,
        conocido: bool,
    ) -> Result<i64> {
        let (disp_id, disp_nombre, disp_tipo, disp_huella) = match disp {
            Some(d) => (
                if d.id > 0 { d.id } else { 0 },
                d.nombre.as_str(),
                d.tipo.as_str(),
                d.huella.as_str(),
            ),
            None => (0, "", "", ""),
        };
        let es_conocido = conocido || disp.map(|d| d.conocido).unwrap_or(false) || tipo == "conocido";
        self.conn.execute(
            "INSERT INTO copias (fecha, usb, bytes, articulos, pedido_id, tipo, importe,
                                dispositivo_id, dispositivo_nombre, dispositivo_tipo,
                                dispositivo_huella, conocido)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
            params![
                fecha,
                usb,
                bytes,
                articulos,
                pedido_id,
                tipo,
                importe,
                disp_id,
                disp_nombre,
                disp_tipo,
                disp_huella,
                if es_conocido { 1 } else { 0 }
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        for (titulo, peso) in items {
            self.conn.execute(
                "INSERT INTO copia_items (copia_id, titulo, peso) VALUES (?,?,?)",
                params![id, titulo, peso],
            )?;
        }
        if let Some(d) = disp {
            if d.id > 0 {
                self.conn.execute(
                    "UPDATE dispositivos_hw SET copias = copias + 1, bytes = bytes + ?,
                        importe = importe + ?, ultima = MAX(ultima, ?), ultima_copia = ?
                     WHERE id = ?",
                    params![bytes, importe, fecha, fecha, d.id],
                )?;
            }
        }
        Ok(id)
    }

    pub fn agregar_cliente(&self, nombre: &str, telefono: &str, nota: &str) -> Result<i64> {
        let ahora = now();
        self.conn.execute(
            "INSERT INTO clientes (nombre, telefono, nota, creado, ultima) VALUES (?,?,?,?,?)",
            params![nombre.trim(), telefono.trim(), nota.trim(), ahora, ahora],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Fija la fecha de vencimiento de la deuda (0 = sin vencimiento).
    pub fn set_cliente_vence(&self, id: i64, vence: f64) -> Result<()> {
        self.conn.execute(
            "UPDATE clientes SET vence = ? WHERE id = ?",
            params![vence, id],
        )?;
        Ok(())
    }

    pub fn actualizar_cliente(
        &self,
        id: i64,
        nombre: &str,
        telefono: &str,
        nota: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE clientes SET nombre = ?, telefono = ?, nota = ? WHERE id = ?",
            params![nombre.trim(), telefono.trim(), nota.trim(), id],
        )?;
        Ok(())
    }

    pub fn clientes(&self) -> Result<Vec<Cliente>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.nombre, COALESCE(c.telefono,''), COALESCE(c.nota,''),
                    COALESCE(c.creado,0), COALESCE(c.ultima,0),
                    CAST(COALESCE((SELECT SUM(CASE WHEN m.tipo = 'abono' THEN -m.monto ELSE m.monto END)
                        FROM movimientos_cliente m WHERE m.cliente_id = c.id), 0) AS REAL),
                    (SELECT COUNT(*) FROM movimientos_cliente m WHERE m.cliente_id = c.id),
                    CAST(COALESCE((SELECT MIN(m.fecha) FROM movimientos_cliente m
                        WHERE m.cliente_id = c.id AND m.tipo = 'fiado'
                        AND m.fecha > COALESCE((SELECT MAX(a.fecha) FROM movimientos_cliente a
                            WHERE a.cliente_id = c.id AND a.tipo = 'abono'), 0)), 0) AS REAL),
                    CAST(COALESCE(c.vence, 0) AS REAL)
             FROM clientes c
             ORDER BY CASE WHEN (SELECT COALESCE(SUM(CASE WHEN m.tipo = 'abono' THEN -m.monto ELSE m.monto END), 0)
                        FROM movimientos_cliente m WHERE m.cliente_id = c.id) > 0 THEN 0 ELSE 1 END,
                      lower(c.nombre)",
        )?;
        let filas = stmt
            .query_map([], |r| {
                Ok(Cliente {
                    id: r.get(0)?,
                    nombre: r.get(1)?,
                    telefono: r.get(2)?,
                    nota: r.get(3)?,
                    creado: r.get(4)?,
                    ultima: r.get(5)?,
                    saldo: r.get(6)?,
                    movimientos: r.get(7)?,
                    dias_sin_pagar: {
                        let inicio: f64 = r.get(8)?;
                        let saldo: f64 = r.get(6)?;
                        if saldo > 0.0 && inicio > 0.0 {
                            ((now() - inicio) / 86_400.0).max(0.0) as i64
                        } else {
                            0
                        }
                    },
                    vence: r.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn movimientos_cliente(&self, cliente_id: i64) -> Result<Vec<MovimientoCliente>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, cliente_id, COALESCE(fecha,0), COALESCE(tipo,'fiado'),
                    CAST(COALESCE(monto,0) AS REAL), COALESCE(nota,'')
             FROM movimientos_cliente WHERE cliente_id = ? ORDER BY fecha DESC, id DESC",
        )?;
        let filas = stmt
            .query_map(params![cliente_id], |r| {
                Ok(MovimientoCliente {
                    id: r.get(0)?,
                    cliente_id: r.get(1)?,
                    fecha: r.get(2)?,
                    tipo: r.get(3)?,
                    monto: r.get(4)?,
                    nota: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn registrar_movimiento_cliente(
        &self,
        cliente_id: i64,
        tipo: &str,
        monto: f64,
        nota: &str,
    ) -> Result<i64> {
        let tipo = if tipo.eq_ignore_ascii_case("abono") { "abono" } else { "fiado" };
        if monto <= 0.0 {
            anyhow::bail!("el importe debe ser mayor que 0");
        }
        let ahora = now();
        self.conn.execute(
            "INSERT INTO movimientos_cliente (cliente_id, fecha, tipo, monto, nota) VALUES (?,?,?,?,?)",
            params![cliente_id, ahora, tipo, monto, nota.trim()],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "UPDATE clientes SET ultima = ? WHERE id = ?",
            params![ahora, cliente_id],
        )?;
        Ok(id)
    }

    pub fn stats_resumen(&self) -> Result<StatsResumen> {
        let (copias, normales, conocidas, bytes, importe) = self.conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN COALESCE(conocido,0)=1 OR COALESCE(tipo,'')='conocido' THEN 0 ELSE 1 END),0),
                    COALESCE(SUM(CASE WHEN COALESCE(conocido,0)=1 OR COALESCE(tipo,'')='conocido' THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(bytes),0),
                    CAST(COALESCE(SUM(importe),0) AS REAL)
             FROM copias WHERE COALESCE(tipo,'') <> 'externo'",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, f64>(4)?,
                ))
            },
        )?;
        let dispositivos: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM dispositivos_hw", [], |r| r.get(0))
            .unwrap_or(0);
        let dias_activos: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(DISTINCT date(fecha,'unixepoch','localtime')) FROM copias
                 WHERE fecha > 0 AND COALESCE(tipo,'') <> 'externo'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        Ok(StatsResumen {
            copias,
            normales,
            conocidas,
            bytes,
            importe,
            dispositivos,
            dias_activos,
        })
    }

    pub fn stats_por_dia(&self, desde: f64) -> Result<Vec<StatsDia>> {
        let mut stmt = self.conn.prepare(
            "SELECT date(fecha,'unixepoch','localtime') AS d,
                    COALESCE(SUM(CASE WHEN COALESCE(conocido,0)=1 OR COALESCE(tipo,'')='conocido' THEN 0 ELSE 1 END),0),
                    COALESCE(SUM(CASE WHEN COALESCE(conocido,0)=1 OR COALESCE(tipo,'')='conocido' THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(bytes),0),
                    COUNT(DISTINCT CASE WHEN COALESCE(dispositivo_id,0) > 0 THEN dispositivo_id ELSE NULL END)
             FROM copias
             WHERE fecha >= ? AND COALESCE(tipo,'') <> 'externo'
             GROUP BY d ORDER BY d",
        )?;
        let filas = stmt
            .query_map(params![desde], |r| {
                Ok(StatsDia {
                    fecha: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    normales: r.get(1)?,
                    conocidas: r.get(2)?,
                    bytes: r.get(3)?,
                    dispositivos: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn stats_por_hora(&self, desde: f64) -> Result<Vec<StatsHora>> {
        let mut stmt = self.conn.prepare(
            "SELECT CAST(strftime('%H', fecha,'unixepoch','localtime') AS INTEGER) AS h,
                    COALESCE(SUM(CASE WHEN COALESCE(conocido,0)=1 OR COALESCE(tipo,'')='conocido' THEN 0 ELSE 1 END),0),
                    COALESCE(SUM(CASE WHEN COALESCE(conocido,0)=1 OR COALESCE(tipo,'')='conocido' THEN 1 ELSE 0 END),0)
             FROM copias
             WHERE fecha >= ? AND COALESCE(tipo,'') <> 'externo'
             GROUP BY h ORDER BY h",
        )?;
        let filas = stmt
            .query_map(params![desde], |r| {
                Ok(StatsHora {
                    hora: r.get(0)?,
                    normales: r.get(1)?,
                    conocidas: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn top_dispositivos(&self, limite: i64) -> Result<Vec<TopDispositivo>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                COALESCE(NULLIF(d.alias,''), NULLIF(d.nombre,''), NULLIF(c.dispositivo_nombre,''), NULLIF(c.usb,''), 'Desconocido') AS nombre,
                COALESCE(NULLIF(d.tipo,''), NULLIF(c.dispositivo_tipo,''), '') AS tipo,
                COUNT(*) AS copias,
                COALESCE(SUM(c.bytes),0) AS bytes,
                CAST(COALESCE(SUM(c.importe),0) AS REAL) AS importe,
                MAX(CASE WHEN COALESCE(c.conocido,0)=1 OR COALESCE(c.tipo,'')='conocido' OR COALESCE(d.conocido,0)=1 THEN 1 ELSE 0 END) AS conocido
             FROM copias c
             LEFT JOIN dispositivos_hw d ON d.id = c.dispositivo_id
             WHERE COALESCE(c.tipo,'') <> 'externo'
             GROUP BY COALESCE(NULLIF(c.dispositivo_huella,''), NULLIF(c.usb,''), '')
             ORDER BY copias DESC, bytes DESC
             LIMIT ?",
        )?;
        let filas = stmt
            .query_map(params![limite], |r| {
                Ok(TopDispositivo {
                    nombre: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    tipo: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    copias: r.get(2)?,
                    bytes: r.get(3)?,
                    importe: r.get(4)?,
                    conocido: r.get::<_, i64>(5)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    /// Contenido más copiado: (título, veces, bytes).
    pub fn top_titulos_copiados(&self, limite: i64) -> Result<Vec<(String, i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(NULLIF(titulo,''), 'Sin título') AS t, COUNT(*) AS veces, COALESCE(SUM(peso),0) AS bytes
             FROM copia_items GROUP BY t ORDER BY veces DESC, bytes DESC LIMIT ?",
        )?;
        let filas = stmt
            .query_map(params![limite], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    /// Títulos del catálogo sin ninguna copia registrada, de mayor a menor peso.
    pub fn titulos_sin_copias(&self, limite: i64) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT titulo, COALESCE(peso,0) FROM media
             WHERE COALESCE(titulo,'') <> '' AND titulo NOT IN (SELECT COALESCE(titulo,'') FROM copia_items)
             ORDER BY COALESCE(peso,0) DESC LIMIT ?",
        )?;
        let filas = stmt
            .query_map(params![limite], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get::<_, i64>(1)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn copias(&self) -> Result<Vec<Copia>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, fecha, usb, bytes, articulos, pedido_id, COALESCE(tipo,'copia'), COALESCE(importe,0) FROM copias ORDER BY id DESC",
        )?;
        let filas = stmt
            .query_map([], |r| {
                Ok(Copia {
                    id: r.get(0)?,
                    tipo: r.get::<_, Option<String>>(6)?.unwrap_or_else(|| "copia".into()),
                    fecha: r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                    usb: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    bytes: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    articulos: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    pedido_id: r.get(5)?,
                    importe: r.get::<_, Option<f64>>(7)?.unwrap_or(0.0),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(filas)
    }

    pub fn eliminar_pedido(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM pedido_items WHERE pedido_id = ?", params![id])?;
        self.conn
            .execute("DELETE FROM pedidos WHERE id = ?", params![id])?;
        Ok(())
    }

    pub fn pedidos_pendientes(&self) -> Result<Vec<Pedido>> {
        Ok(self
            .pedidos()?
            .into_iter()
            .filter(|p| p.estado == "pendiente")
            .collect())
    }

    /// Pedidos que aún no se han entregado (pendientes, copiados o en camino).
    pub fn pedidos_activos(&self) -> Result<Vec<Pedido>> {
        Ok(self
            .pedidos()?
            .into_iter()
            .filter(|p| p.estado != "entregado")
            .collect())
    }

    pub fn pedidos_copiados(&self) -> Result<Vec<Pedido>> {
        Ok(self
            .pedidos()?
            .into_iter()
            .filter(|p| p.estado == "copiado")
            .collect())
    }
}


#[cfg(test)]
mod pruebas_clientes {
    use super::*;

    #[test]
    fn clientes_saldo_y_movimientos() {
        let base = std::env::temp_dir().join(format!("catalogo_clientes_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let ruta = base.join("test.db");
        let db = Db::open(ruta.to_str().unwrap()).unwrap();
        let id = db.agregar_cliente("Juan Perez", "5555", "cliente de prueba").unwrap();
        db.registrar_movimiento_cliente(id, "fiado", 100.0, "copia").unwrap();
        db.registrar_movimiento_cliente(id, "abono", 40.0, "efectivo").unwrap();
        let lista = db.clientes().unwrap();
        assert_eq!(lista.len(), 1);
        assert!((lista[0].saldo - 60.0).abs() < 0.01);
        assert_eq!(lista[0].movimientos, 2);
        let movs = db.movimientos_cliente(id).unwrap();
        assert_eq!(movs.len(), 2);
        db.actualizar_cliente(id, "Juan P.", "5556", "nota").unwrap();
        let lista = db.clientes().unwrap();
        assert_eq!(lista[0].nombre, "Juan P.");
        let _ = std::fs::remove_dir_all(&base);
    }
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}
