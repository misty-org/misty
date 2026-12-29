//! What workflows work with: tables, knowledge bases, files and conversations.

use base64::Engine as _;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::workflows::store::{new_id, now, parsed, text, Done, Store};

const MOST_FILE: usize = 50 * 1024 * 1024;
const MOST_ROWS: i64 = 10_000;
const PAGE: i64 = 200;
/// About how many characters a passage of a document has, and how many it shares with the next.
const PASSAGE: usize = 1600;
const SHARED: usize = 200;

fn said<'a>(asked: &'a Value, key: &str) -> Done<&'a str> {
    asked[key]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| format!("It needs a {key}."))
}

impl Store {
    /// What the blocks of a run ask for.
    pub(crate) fn act(&self, action: &str, asked: &Value) -> Done<Value> {
        let asked = &self.by_id(asked)?;
        match action {
            "table.query" => self.table_query(asked),
            "table.get" => self.table_get(asked),
            "table.insert" => {
                let row = self.add_row(said(asked, "table")?, &asked["data"])?;
                Ok(json!({ "row": row }))
            }
            "table.upsert" => self.table_upsert(asked),
            "table.update" => {
                let table = said(asked, "table")?;
                let rows = self.matching(table, &asked["filter"])?;
                for row in &rows {
                    self.set_row(table, row["id"].as_str().unwrap_or_default(), &asked["data"])?;
                }
                Ok(json!({ "count": rows.len() }))
            }
            "table.delete" => {
                let table = said(asked, "table")?;
                let rows = self.matching(table, &asked["filter"])?;
                for row in &rows {
                    self.run(
                        "DELETE FROM table_rows WHERE id = ?1",
                        params![row["id"].as_str()],
                    )?;
                }
                Ok(json!({ "count": rows.len() }))
            }
            "table.schema" => Ok(json!({ "columns": self.columns(said(asked, "table")?)? })),
            "knowledge.search" => self.search(asked),
            "knowledge.add" => self
                .add_document(said(asked, "base")?, said(asked, "name")?, said(asked, "content")?)
                .map(Value::String),
            "memory.get" => self.conversation(said(asked, "conversation")?, asked["limit"].as_i64()),
            "memory.add" => self.remember(asked),
            "memory.list" => self
                .rows(
                    "SELECT conversation, count(*), max(at) FROM messages GROUP BY conversation ORDER BY 3 DESC",
                    [],
                    |row| {
                        Ok(json!({
                            "conversation": row.get::<_, String>(0)?,
                            "messages": row.get::<_, i64>(1)?,
                            "updatedAt": row.get::<_, i64>(2)?,
                        }))
                    },
                )
                .map(Value::from),
            "memory.delete" => {
                self.run(
                    "DELETE FROM messages WHERE conversation = ?1",
                    [said(asked, "conversation")?],
                )?;
                Ok(Value::Null)
            }
            "file.list" => Ok(json!({ "files": self.files()? })),
            "file.read" => {
                let file = self.find_file(said(asked, "file")?)?;
                let bytes = self.file_bytes(file["id"].as_str().unwrap_or_default())?;
                let content = readable(&bytes)
                    .ok_or("Only files with text can be read here.")?
                    .to_owned();
                Ok(json!({ "name": file["name"], "content": content }))
            }
            "file.write" | "file.append" => {
                let name = said(asked, "name")?;
                let content = asked["content"].as_str().unwrap_or_default();
                let mut bytes = Vec::new();
                if let (true, Ok(file)) = (action == "file.append", self.find_file(name)) {
                    bytes = self.file_bytes(file["id"].as_str().unwrap_or_default())?;
                }
                bytes.extend_from_slice(content.as_bytes());
                self.write_file(name, &bytes)
            }
            _ => Err("Misty doesn't know how to do that.".into()),
        }
    }

    /// A block may say a table or knowledge base by its name.
    fn by_id(&self, asked: &Value) -> Done<Value> {
        let mut asked = asked.clone();
        for (key, from, called) in [
            ("table", "tables", "table"),
            ("base", "bases", "knowledge base"),
        ] {
            let Some(name) = asked[key]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
            else {
                continue;
            };
            let id: Option<String> = self
                .db()
                .query_row(
                    &format!(
                        "SELECT id FROM {from} WHERE id = ?1 OR name = ?1 COLLATE NOCASE ORDER BY id = ?1 DESC LIMIT 1"
                    ),
                    [name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(text)?;
            let id = id.ok_or_else(|| format!("There is no {called} called {name}."))?;
            asked[key] = json!(id);
        }
        Ok(asked)
    }

    // Tables

    pub(crate) fn tables(&self) -> Done<Vec<Value>> {
        self.rows(
            "SELECT id, name, columns, created_at, updated_at,
                    (SELECT count(*) FROM table_rows WHERE table_id = tables.id) FROM tables ORDER BY name",
            [],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "columns": parsed(&row.get::<_, String>(2)?),
                    "createdAt": row.get::<_, i64>(3)?,
                    "updatedAt": row.get::<_, i64>(4)?,
                    "rows": row.get::<_, i64>(5)?,
                }))
            },
        )
    }

    /// Makes a table or changes its name and columns.
    pub(crate) fn save_table(&self, asked: &Value) -> Done<Value> {
        let id = asked["id"].as_str().map_or_else(new_id, str::to_owned);
        let name = said(asked, "name")?.trim();
        self.run(
            "INSERT INTO tables (id, name, columns, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (id) DO UPDATE SET name = ?2, columns = ?3, updated_at = ?4",
            params![id, name, asked["columns"].to_string(), now()],
        )?;
        Ok(json!({ "id": id }))
    }

    fn columns(&self, table: &str) -> Done<Vec<Value>> {
        let columns: Option<String> = self
            .db()
            .query_row("SELECT columns FROM tables WHERE id = ?1", [table], |row| {
                row.get(0)
            })
            .optional()
            .map_err(text)?;
        let columns = columns.ok_or("That table is gone.")?;
        Ok(parsed(&columns).as_array().cloned().unwrap_or_default())
    }

    /// Keeps the values that have a column, as the kind of value the column holds.
    fn fitting(&self, table: &str, data: &Value) -> Done<Map<String, Value>> {
        let columns = self.columns(table)?;
        let mut row = Map::new();
        for (name, value) in data.as_object().into_iter().flatten() {
            let column = columns
                .iter()
                .find(|column| column["name"].as_str() == Some(name))
                .ok_or_else(|| format!("The table has no column {name}."))?;
            row.insert(name.clone(), as_kind(column["type"].as_str(), value)?);
        }
        Ok(row)
    }

    pub(crate) fn add_row(&self, table: &str, data: &Value) -> Done<Value> {
        let row = self.fitting(table, data)?;
        let id = new_id();
        let count: i64 = self
            .db()
            .query_row(
                "SELECT count(*) FROM table_rows WHERE table_id = ?1",
                [table],
                |row| row.get(0),
            )
            .map_err(text)?;
        if count >= MOST_ROWS {
            return Err(format!("A table can have at most {MOST_ROWS} rows."));
        }
        self.run(
            "INSERT INTO table_rows (id, table_id, position, body)
             VALUES (?1, ?2, (SELECT coalesce(max(position), 0) + 1 FROM table_rows WHERE table_id = ?2), ?3)",
            params![id, table, Value::Object(row.clone()).to_string()],
        )?;
        self.touch(table)?;
        Ok(with_id(&id, row))
    }

    pub(crate) fn set_row(&self, table: &str, id: &str, data: &Value) -> Done<Value> {
        let changed = self.fitting(table, data)?;
        let kept: Option<String> = self
            .db()
            .query_row("SELECT body FROM table_rows WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(text)?;
        let kept = parsed(&kept.ok_or("That row is gone.")?);
        let mut row = kept.as_object().cloned().unwrap_or_default();
        row.extend(changed);
        self.run(
            "UPDATE table_rows SET body = ?2 WHERE id = ?1",
            params![id, Value::Object(row.clone()).to_string()],
        )?;
        self.touch(table)?;
        Ok(with_id(id, row))
    }

    fn touch(&self, table: &str) -> Done<()> {
        self.run(
            "UPDATE tables SET updated_at = ?2 WHERE id = ?1",
            params![table, now()],
        )
        .map(drop)
    }

    pub(crate) fn table_rows(&self, table: &str) -> Done<Vec<Value>> {
        self.rows(
            "SELECT id, body FROM table_rows WHERE table_id = ?1 ORDER BY position",
            [table],
            |row| {
                let body = parsed(&row.get::<_, String>(1)?);
                Ok(with_id(
                    &row.get::<_, String>(0)?,
                    body.as_object().cloned().unwrap_or_default(),
                ))
            },
        )
    }

    /// Some of the rows, for showing them, with how many there are.
    pub(crate) fn table_page(&self, table: &str, from: i64) -> Done<Value> {
        let rows = self.rows(
            "SELECT id, body FROM table_rows WHERE table_id = ?1 ORDER BY position LIMIT ?2 OFFSET ?3",
            params![table, PAGE, from.max(0)],
            |row| {
                let body = parsed(&row.get::<_, String>(1)?);
                Ok(with_id(
                    &row.get::<_, String>(0)?,
                    body.as_object().cloned().unwrap_or_default(),
                ))
            },
        )?;
        let total: i64 = self
            .db()
            .query_row(
                "SELECT count(*) FROM table_rows WHERE table_id = ?1",
                [table],
                |row| row.get(0),
            )
            .map_err(text)?;
        Ok(json!({ "rows": rows, "total": total }))
    }

    fn matching(&self, table: &str, filter: &Value) -> Done<Vec<Value>> {
        self.columns(table)?;
        let rows = self.table_rows(table)?;
        Ok(rows.into_iter().filter(|row| fits(row, filter)).collect())
    }

    fn table_query(&self, asked: &Value) -> Done<Value> {
        let mut rows = self.matching(said(asked, "table")?, &asked["filter"])?;
        let sort = asked["sort"].as_str().unwrap_or_default().trim();
        if !sort.is_empty() {
            let name = sort.trim_start_matches('-');
            rows.sort_by(|a, b| order(&a[name], &b[name]).unwrap_or(std::cmp::Ordering::Equal));
            if sort.starts_with('-') {
                rows.reverse();
            }
        }
        let count = rows.len();
        rows.truncate(asked["limit"].as_u64().unwrap_or(100) as usize);
        Ok(json!({ "rows": rows, "count": count }))
    }

    fn table_get(&self, asked: &Value) -> Done<Value> {
        let id = said(asked, "row")?;
        let row = self
            .table_rows(said(asked, "table")?)?
            .into_iter()
            .find(|row| row["id"] == id)
            .ok_or("That row is gone.")?;
        Ok(json!({ "row": row }))
    }

    fn table_upsert(&self, asked: &Value) -> Done<Value> {
        let table = said(asked, "table")?;
        let column = said(asked, "match")?.trim();
        let row = self.fitting(table, &asked["data"])?;
        let wanted = row
            .get(column)
            .ok_or_else(|| format!("The values have no {column} to match by."))?;
        let same = self
            .table_rows(table)?
            .into_iter()
            .find(|each| &each[column] == wanted);
        let row = match same.as_ref().and_then(|each| each["id"].as_str()) {
            Some(id) => self.set_row(table, id, &asked["data"])?,
            None => self.add_row(table, &asked["data"])?,
        };
        Ok(json!({ "row": row }))
    }

    // Knowledge bases

    pub(crate) fn bases(&self) -> Done<Vec<Value>> {
        self.rows(
            "SELECT id, name, description, created_at, updated_at,
                    (SELECT count(*) FROM documents WHERE base_id = bases.id),
                    (SELECT coalesce(sum(size), 0) FROM documents WHERE base_id = bases.id) FROM bases ORDER BY name",
            [],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "description": row.get::<_, String>(2)?,
                    "createdAt": row.get::<_, i64>(3)?,
                    "updatedAt": row.get::<_, i64>(4)?,
                    "documents": row.get::<_, i64>(5)?,
                    "size": row.get::<_, i64>(6)?,
                }))
            },
        )
    }

    pub(crate) fn save_base(&self, asked: &Value) -> Done<Value> {
        let id = asked["id"].as_str().map_or_else(new_id, str::to_owned);
        self.run(
            "INSERT INTO bases (id, name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (id) DO UPDATE SET name = ?2, description = ?3, updated_at = ?4",
            params![
                id,
                said(asked, "name")?.trim(),
                asked["description"].as_str().unwrap_or_default(),
                now()
            ],
        )?;
        Ok(json!({ "id": id }))
    }

    pub(crate) fn delete_base(&self, id: &str) -> Done<()> {
        self.run("DELETE FROM passages WHERE base_id = ?1", [id])?;
        self.run("DELETE FROM bases WHERE id = ?1", [id]).map(drop)
    }

    pub(crate) fn documents(&self, base: &str) -> Done<Vec<Value>> {
        self.rows(
            "SELECT id, name, size, created_at FROM documents WHERE base_id = ?1 ORDER BY created_at DESC",
            [base],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "size": row.get::<_, i64>(2)?,
                    "createdAt": row.get::<_, i64>(3)?,
                }))
            },
        )
    }

    pub(crate) fn document(&self, id: &str) -> Done<Value> {
        self.db()
            .query_row(
                "SELECT id, name, content FROM documents WHERE id = ?1",
                [id],
                |row| {
                    Ok(json!({
                        "id": row.get::<_, String>(0)?,
                        "name": row.get::<_, String>(1)?,
                        "content": row.get::<_, String>(2)?,
                    }))
                },
            )
            .map_err(|_| "That document is gone.".into())
    }

    /// Adds a document, or replaces the one of that name.
    pub(crate) fn add_document(&self, base: &str, name: &str, content: &str) -> Done<String> {
        let id = new_id();
        let mut db = self.db();
        let change = db.transaction().map_err(text)?;
        let known: bool = change
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM bases WHERE id = ?1)",
                [base],
                |row| row.get(0),
            )
            .map_err(text)?;
        if !known {
            return Err("That knowledge base is gone.".into());
        }
        change
            .execute(
                "DELETE FROM passages WHERE document_id IN
                    (SELECT id FROM documents WHERE base_id = ?1 AND name = ?2)",
                params![base, name.trim()],
            )
            .map_err(text)?;
        change
            .execute(
                "DELETE FROM documents WHERE base_id = ?1 AND name = ?2",
                params![base, name.trim()],
            )
            .map_err(text)?;
        change
            .execute(
                "INSERT INTO documents (id, base_id, name, size, content, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, base, name.trim(), content.len() as i64, content, now()],
            )
            .map_err(text)?;
        for (part, passage) in passages(content).iter().enumerate() {
            change
                .execute(
                    "INSERT INTO passages (content, base_id, document_id, part) VALUES (?1, ?2, ?3, ?4)",
                    params![passage, base, id, part as i64],
                )
                .map_err(text)?;
        }
        change
            .execute(
                "UPDATE bases SET updated_at = ?2 WHERE id = ?1",
                params![base, now()],
            )
            .map_err(text)?;
        change.commit().map_err(text)?;
        Ok(id)
    }

    pub(crate) fn delete_document(&self, id: &str) -> Done<()> {
        self.run("DELETE FROM passages WHERE document_id = ?1", [id])?;
        self.run("DELETE FROM documents WHERE id = ?1", [id])
            .map(drop)
    }

    pub(crate) fn search(&self, asked: &Value) -> Done<Value> {
        let words: Vec<String> = asked["query"]
            .as_str()
            .unwrap_or_default()
            .split(|char: char| !char.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .take(64)
            .map(|word| format!("\"{word}\""))
            .collect();
        if words.is_empty() {
            return Ok(json!([]));
        }
        let rows = self.rows(
            "SELECT passages.content, documents.name, documents.id, bm25(passages) FROM passages
             JOIN documents ON documents.id = document_id
             WHERE passages MATCH ?1 AND passages.base_id = ?2 ORDER BY bm25(passages) LIMIT ?3",
            params![
                words.join(" OR "),
                said(asked, "base")?,
                asked["limit"].as_i64().unwrap_or(10).clamp(1, 100)
            ],
            |row| {
                Ok(json!({
                    "content": row.get::<_, String>(0)?,
                    "documentName": row.get::<_, String>(1)?,
                    "documentId": row.get::<_, String>(2)?,
                    "score": -row.get::<_, f64>(3)?,
                }))
            },
        )?;
        Ok(json!(rows))
    }

    // Conversations

    fn conversation(&self, id: &str, limit: Option<i64>) -> Done<Value> {
        let mut messages = self.rows(
            "SELECT role, content FROM messages WHERE conversation = ?1 ORDER BY position DESC LIMIT ?2",
            params![id, limit.unwrap_or(1000).clamp(1, 1000)],
            |row| Ok(json!({ "role": row.get::<_, String>(0)?, "content": row.get::<_, String>(1)? })),
        )?;
        messages.reverse();
        Ok(json!(messages))
    }

    fn remember(&self, asked: &Value) -> Done<Value> {
        let conversation = said(asked, "conversation")?;
        for message in asked["messages"].as_array().into_iter().flatten() {
            self.run(
                "INSERT INTO messages (conversation, position, role, content, at) VALUES
                    (?1, (SELECT coalesce(max(position), 0) + 1 FROM messages WHERE conversation = ?1), ?2, ?3, ?4)",
                params![
                    conversation,
                    message["role"].as_str().unwrap_or("user"),
                    message["content"].as_str().unwrap_or_default(),
                    now()
                ],
            )?;
        }
        Ok(Value::Null)
    }

    // Files

    pub(crate) fn files(&self) -> Done<Vec<Value>> {
        self.rows(
            "SELECT id, name, kind, size, created_at, updated_at FROM files ORDER BY name",
            [],
            file_row,
        )
    }

    fn find_file(&self, which: &str) -> Done<Value> {
        self.db()
            .query_row(
                "SELECT id, name, kind, size, created_at, updated_at FROM files WHERE id = ?1 OR name = ?1",
                [which.trim()],
                file_row,
            )
            .map_err(|_| format!("There is no file {which}."))
    }

    fn file_bytes(&self, id: &str) -> Done<Vec<u8>> {
        // The name on disk is one Misty made, so it never leads out of the folder.
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("That file is gone.".into());
        }
        std::fs::read(self.files.join(id)).map_err(|_| "That file is gone.".into())
    }

    pub(crate) fn read_file(&self, id: &str) -> Done<Value> {
        let mut file = self.find_file(id)?;
        let bytes = self.file_bytes(file["id"].as_str().unwrap_or_default())?;
        match readable(&bytes) {
            Some(content) => file["content"] = json!(content),
            None => {
                file["base64"] = json!(base64::engine::general_purpose::STANDARD.encode(&bytes));
            }
        }
        Ok(file)
    }

    /// Adds a file someone chose, in parts. Another file of its name stays.
    pub(crate) fn add_file(&self, name: &str, bytes: &[u8], more: bool) -> Done<Value> {
        if more {
            let file = self.find_file(name)?;
            let mut all = self.file_bytes(file["id"].as_str().unwrap_or_default())?;
            all.extend_from_slice(bytes);
            return self.write_file(name, &all);
        }
        let (stem, kind) = name
            .rsplit_once('.')
            .map_or((name, String::new()), |(stem, kind)| {
                (stem, format!(".{kind}"))
            });
        let mut free = name.to_owned();
        let mut copy = 2;
        while self.find_file(&free).is_ok() {
            free = format!("{stem} {copy}{kind}");
            copy += 1;
        }
        self.write_file(&free, bytes)
    }

    /// Writes a file, or replaces the one of that name.
    pub(crate) fn write_file(&self, name: &str, bytes: &[u8]) -> Done<Value> {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\', '\0']) || name.len() > 200 {
            return Err("That can't be the name of a file.".into());
        }
        if bytes.len() > MOST_FILE {
            return Err("A file can have at most 50 MB.".into());
        }
        let id = self
            .find_file(name)
            .ok()
            .and_then(|file| file["id"].as_str().map(str::to_owned))
            .unwrap_or_else(new_id);
        std::fs::write(self.files.join(&id), bytes).map_err(text)?;
        let kind = name
            .rsplit_once('.')
            .map_or(String::new(), |(_, kind)| kind.to_lowercase());
        self.run(
            "INSERT INTO files (id, name, kind, size, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT (id) DO UPDATE SET name = ?2, kind = ?3, size = ?4, updated_at = ?5",
            params![id, name, kind, bytes.len() as i64, now()],
        )?;
        Ok(json!({ "id": id, "name": name }))
    }

    pub(crate) fn rename_file(&self, id: &str, name: &str) -> Done<()> {
        if name.trim().is_empty() || name.contains(['/', '\\', '\0']) {
            return Err("That can't be the name of a file.".into());
        }
        self.run(
            "UPDATE files SET name = ?2 WHERE id = ?1",
            params![id, name.trim()],
        )
        .map(drop)
    }

    pub(crate) fn delete_file(&self, id: &str) -> Done<()> {
        let file = self.find_file(id)?;
        let id = file["id"].as_str().unwrap_or_default();
        self.run("DELETE FROM files WHERE id = ?1", [id])?;
        let _ = std::fs::remove_file(self.files.join(id));
        Ok(())
    }
}

fn file_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "name": row.get::<_, String>(1)?,
        "kind": row.get::<_, String>(2)?,
        "size": row.get::<_, i64>(3)?,
        "createdAt": row.get::<_, i64>(4)?,
        "updatedAt": row.get::<_, i64>(5)?,
    }))
}

fn readable(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
}

fn with_id(id: &str, mut row: Map<String, Value>) -> Value {
    row.insert("id".into(), json!(id));
    Value::Object(row)
}

fn as_kind(kind: Option<&str>, value: &Value) -> Done<Value> {
    if value.is_null() {
        return Ok(Value::Null);
    }
    let words = value.as_str().map(str::trim);
    if words == Some("") && kind != Some("text") {
        return Ok(Value::Null);
    }
    match kind {
        Some("number") if !value.is_number() => words
            .and_then(|words| words.parse::<f64>().ok())
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| format!("{value} isn't a number.")),
        Some("boolean") if !value.is_boolean() => match words {
            Some("true") => Ok(json!(true)),
            Some("false") => Ok(json!(false)),
            _ => Err(format!("{value} isn't true or false.")),
        },
        Some("json") => Ok(words.map_or_else(
            || value.clone(),
            |words| serde_json::from_str(words).unwrap_or_else(|_| value.clone()),
        )),
        Some("number" | "boolean") => Ok(value.clone()),
        _ => Ok(match value {
            Value::String(_) => value.clone(),
            other => json!(other.to_string()),
        }),
    }
}

fn order(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64()?.partial_cmp(&b.as_f64()?),
        (Value::String(a), Value::String(b)) => Some(a.to_lowercase().cmp(&b.to_lowercase())),
        (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(b)),
        (Value::Null, Value::Null) => Some(std::cmp::Ordering::Equal),
        (Value::Null, _) => Some(std::cmp::Ordering::Less),
        (_, Value::Null) => Some(std::cmp::Ordering::Greater),
        _ => None,
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

/// `{"status": "open", "amount": {"$gt": 10}, "$or": [{…}, {…}]}`
fn fits(row: &Value, filter: &Value) -> bool {
    use std::cmp::Ordering::{Greater, Less};
    let Some(filter) = filter.as_object() else {
        return true;
    };
    filter.iter().all(|(name, wanted)| {
        let list = || wanted.as_array().into_iter().flatten();
        match name.as_str() {
            "$or" => return list().any(|each| fits(row, each)),
            "$and" => return list().all(|each| fits(row, each)),
            _ => {}
        }
        let have = &row[name];
        let Some(tests) = wanted
            .as_object()
            .filter(|tests| tests.keys().any(|key| key.starts_with('$')))
        else {
            return same(have, wanted);
        };
        tests.iter().all(|(test, value)| {
            let compared = order(have, value).filter(|_| !have.is_null());
            let contains = || {
                let part = value.as_str().unwrap_or_default().to_lowercase();
                have.as_str()
                    .is_some_and(|have| have.to_lowercase().contains(&part))
            };
            match test.as_str() {
                "$eq" => same(have, value),
                "$ne" => !same(have, value),
                "$gt" => compared == Some(Greater),
                "$gte" => compared.is_some_and(|order| order != Less),
                "$lt" => compared == Some(Less),
                "$lte" => compared.is_some_and(|order| order != Greater),
                "$in" => value
                    .as_array()
                    .is_some_and(|all| all.iter().any(|each| same(have, each))),
                "$nin" => value
                    .as_array()
                    .is_some_and(|all| !all.iter().any(|each| same(have, each))),
                "$contains" => contains(),
                "$empty" => {
                    let empty = have.is_null() || have.as_str() == Some("");
                    empty == value.as_bool().unwrap_or(true)
                }
                _ => false,
            }
        })
    })
}

/// Cuts a document into passages at its paragraphs, lines or sentences.
fn passages(content: &str) -> Vec<String> {
    let chars: Vec<char> = content.trim().chars().collect();
    let mut found = Vec::new();
    let mut from = 0;
    while from < chars.len() {
        let mut to = (from + PASSAGE).min(chars.len());
        if to < chars.len() {
            let least = from + PASSAGE / 2;
            let at = |test: &dyn Fn(usize) -> bool| (least..to).rev().find(|&at| test(at));
            to = at(&|at| chars[at] == '\n' && chars[at - 1] == '\n')
                .or_else(|| at(&|at| chars[at] == '\n'))
                .or_else(|| at(&|at| chars[at] == ' ' && matches!(chars[at - 1], '.' | '!' | '?')))
                .or_else(|| at(&|at| chars[at] == ' '))
                .unwrap_or(to);
        }
        let passage: String = chars[from..to].iter().collect();
        if !passage.trim().is_empty() {
            found.push(passage.trim().to_owned());
        }
        if to == chars.len() {
            break;
        }
        from = to.saturating_sub(SHARED).max(from + 1);
    }
    found
}
