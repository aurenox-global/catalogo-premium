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
    pub meta_estado: i64,
    pub agregado: f64,
    /// Marca de novedad puesta por el escaneo automático (0 = no es nuevo).
    pub nuevo: f64,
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
pub struct Root {
    pub id: i64,
    pub ruta: String,
    pub categoria: String,
    pub genero: Option<String>,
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
                meta_buscado REAL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS raices (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ruta TEXT UNIQUE,
                categoria TEXT,
                genero TEXT,
                agregado REAL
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
        let columnas = [
            ("peso", "INTEGER DEFAULT 0"),
            ("sinopsis", "TEXT DEFAULT ''"),
            ("elenco", "TEXT DEFAULT ''"),
            ("meta_estado", "INTEGER DEFAULT 0"),
            ("meta_buscado", "REAL DEFAULT 0"),
            ("nuevo", "REAL DEFAULT 0"),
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
        if !cols_ped.iter().any(|c| c == "copiado_en") {
            self.conn
                .execute("ALTER TABLE pedidos ADD COLUMN copiado_en REAL DEFAULT 0", [])?;
        }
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
            "INSERT INTO media (titulo, ruta, imagen, categoria, genero, anio, temporada, subcategoria, agregado, peso)
             VALUES (?,?,?,?,?,?,?,?,?,?)",
            params![titulo, ruta, imagen, categoria, genero, anio, temporada, subcategoria, now(), peso],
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

    pub fn agregar_raiz(&self, ruta: &str, categoria: &str, genero: Option<&str>) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO raices (ruta, categoria, genero, agregado) VALUES (?,?,?,?)",
            params![ruta, categoria, genero, now()],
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
            meta_estado: row.get::<_, Option<i64>>(12)?.unwrap_or(0),
            agregado: row.get::<_, Option<f64>>(13)?.unwrap_or(0.0),
            nuevo: row.get::<_, Option<f64>>(14)?.unwrap_or(0.0),
        })
    }

    pub fn media(&self) -> Result<Vec<MediaItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, titulo, ruta, imagen, categoria, genero, anio, temporada, subcategoria, peso, sinopsis, elenco, meta_estado, agregado, nuevo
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
            .prepare("SELECT id, ruta, categoria, genero FROM raices ORDER BY id")?;
        let items = stmt
            .query_map([], |r| {
                Ok(Root {
                    id: r.get(0)?,
                    ruta: r.get(1)?,
                    categoria: r.get(2)?,
                    genero: r.get(3)?,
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

    /// Borra una carpeta raíz (sin tocar los archivos del disco).
    pub fn borrar_raiz(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM raices WHERE id = ?", params![id])?;
        Ok(())
    }

    /// Quita del catálogo todo lo que esté dentro de esa ruta.
    /// Devuelve cuántos títulos se quitaron; los archivos no se tocan.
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
            .filter(|p| p.estado != "copiado")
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

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}
