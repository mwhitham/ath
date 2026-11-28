//! One small SQL client for the host's own data: a local SQLite file, or a database on
//! a server that speaks the libSQL protocol. The host uses it for its directory and,
//! in remote mode, to commit changesets to athletes' databases (D268). Record rules
//! never run here; the library runs them on a working copy.

use std::path::Path;
use std::sync::Arc;

use athleticstandard::store::replica::SqlValue;
use tokio::sync::{Mutex, OwnedMutexGuard};

pub type Row = Vec<SqlValue>;

#[derive(Debug)]
pub struct DbError(pub String);

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> DbError {
        DbError(error.to_string())
    }
}

impl From<libsql::Error> for DbError {
    fn from(error: libsql::Error) -> DbError {
        DbError(error.to_string())
    }
}

pub type DbResult<T> = Result<T, DbError>;

#[derive(Clone)]
pub enum Db {
    Local(Arc<Mutex<rusqlite::Connection>>),
    Remote(Arc<libsql::Database>),
}

impl Db {
    /// A local SQLite file, created if absent, with foreign keys on and WAL.
    pub fn open_local(path: &Path) -> DbResult<Db> {
        let connection = rusqlite::Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Ok(Db::Local(Arc::new(Mutex::new(connection))))
    }

    /// A database on a libSQL server.
    pub async fn open_remote(url: &str, token: &str) -> DbResult<Db> {
        let database = libsql::Builder::new_remote(url.to_string(), token.to_string()).build().await?;
        Ok(Db::Remote(Arc::new(database)))
    }

    pub async fn execute(&self, sql: &str, params: Vec<SqlValue>) -> DbResult<u64> {
        match self {
            Db::Local(connection) => {
                let connection = connection.lock().await;
                Ok(connection.execute(sql, rusqlite::params_from_iter(params.iter()))? as u64)
            }
            Db::Remote(database) => {
                let connection = database.connect()?;
                Ok(connection.execute(sql, libsql::params_from_iter(params.into_iter().map(to_libsql))).await?)
            }
        }
    }

    pub async fn execute_batch(&self, sql: &str) -> DbResult<()> {
        match self {
            Db::Local(connection) => Ok(connection.lock().await.execute_batch(sql)?),
            Db::Remote(database) => {
                database.connect()?.execute_batch(sql).await?;
                Ok(())
            }
        }
    }

    /// A script whose exact text must reach the server, such as the published
    /// migrations. The libSQL client prints a batch's statements again from its
    /// own parse, and that printing drops the comma in `STRICT, WITHOUT ROWID`,
    /// which the server then refuses. A request with one statement keeps its
    /// text, so a remote script is sent one statement at a time on one
    /// connection. A local script runs as one batch.
    pub async fn execute_script(&self, sql: &str) -> DbResult<()> {
        match self {
            Db::Local(connection) => Ok(connection.lock().await.execute_batch(sql)?),
            Db::Remote(database) => {
                let connection = database.connect()?;
                for statement in split_statements(sql)? {
                    connection.execute(&statement, ()).await?;
                }
                Ok(())
            }
        }
    }

    pub async fn query(&self, sql: &str, params: Vec<SqlValue>) -> DbResult<Vec<Row>> {
        match self {
            Db::Local(connection) => query_local(&*connection.lock().await, sql, &params),
            Db::Remote(database) => query_remote(&database.connect()?, sql, params).await,
        }
    }

    /// An immediate write transaction with foreign keys enforced and deferred to
    /// commit. Dropping it without `commit` rolls it back.
    pub async fn transaction(&self) -> DbResult<Tx> {
        match self {
            Db::Local(connection) => {
                let guard = connection.clone().lock_owned().await;
                guard.execute_batch("BEGIN IMMEDIATE; PRAGMA defer_foreign_keys = ON;")?;
                Ok(Tx::Local { guard: Some(guard), foreign_keys_off: false })
            }
            Db::Remote(database) => {
                let connection = database.connect()?;
                connection.execute("PRAGMA foreign_keys = ON", ()).await?;
                let enforced = query_remote(&connection, "PRAGMA foreign_keys", Vec::new()).await?;
                if enforced.first().and_then(|row| row.first()) != Some(&SqlValue::Integer(1)) {
                    return Err(DbError("The server does not enforce foreign keys on this connection (D258)".into()));
                }
                let transaction = connection.transaction_with_behavior(libsql::TransactionBehavior::Immediate).await?;
                transaction.execute("PRAGMA defer_foreign_keys = ON", ()).await?;
                Ok(Tx::Remote { transaction: Some(transaction), _connection: connection })
            }
        }
    }
}

impl Db {
    /// An immediate write transaction with foreign keys switched off, for a
    /// migration step that rebuilds a table (D292). The caller checks
    /// `PRAGMA foreign_key_check` before `commit`. Foreign keys are switched on
    /// again when the transaction ends.
    pub async fn rebuild_transaction(&self) -> DbResult<Tx> {
        match self {
            Db::Local(connection) => {
                let guard = connection.clone().lock_owned().await;
                guard.execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE;")?;
                Ok(Tx::Local { guard: Some(guard), foreign_keys_off: true })
            }
            Db::Remote(database) => {
                // A statement sent outside a transaction runs on a stream of
                // its own, so a pragma sent alone is lost. The pragma and the
                // BEGIN go in one batch, and the connection stays on that
                // stream until the transaction ends.
                let connection = database.connect()?;
                connection.execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE;").await?;
                let mut tx = Tx::RemoteManual { connection: Some(connection) };
                let enforced = tx.query("PRAGMA foreign_keys", Vec::new()).await?;
                if first_integer(&enforced) != Some(0) {
                    tx.rollback().await;
                    return Err(DbError(
                        "The server keeps foreign keys on, so a step that rebuilds a table cannot run".into(),
                    ));
                }
                Ok(tx)
            }
        }
    }
}

pub enum Tx {
    Local {
        guard: Option<OwnedMutexGuard<rusqlite::Connection>>,
        foreign_keys_off: bool,
    },
    Remote {
        transaction: Option<libsql::Transaction>,
        _connection: libsql::Connection,
    },
    /// A transaction begun with its own BEGIN, for a rebuild step.
    RemoteManual {
        connection: Option<libsql::Connection>,
    },
}

impl Tx {
    pub async fn execute(&mut self, sql: &str, params: Vec<SqlValue>) -> DbResult<u64> {
        match self {
            Tx::Local { guard, .. } => {
                let connection = guard.as_ref().expect("open transaction");
                Ok(connection.execute(sql, rusqlite::params_from_iter(params.iter()))? as u64)
            }
            Tx::Remote { transaction, .. } => {
                let transaction = transaction.as_ref().expect("open transaction");
                Ok(transaction.execute(sql, libsql::params_from_iter(params.into_iter().map(to_libsql))).await?)
            }
            Tx::RemoteManual { connection } => {
                let connection = connection.as_ref().expect("open transaction");
                Ok(connection.execute(sql, libsql::params_from_iter(params.into_iter().map(to_libsql))).await?)
            }
        }
    }

    pub async fn query(&mut self, sql: &str, params: Vec<SqlValue>) -> DbResult<Vec<Row>> {
        match self {
            Tx::Local { guard, .. } => query_local(guard.as_ref().expect("open transaction"), sql, &params),
            Tx::Remote { transaction, .. } => {
                let transaction = transaction.as_ref().expect("open transaction");
                let mut rows =
                    transaction.query(sql, libsql::params_from_iter(params.into_iter().map(to_libsql))).await?;
                collect_remote(&mut rows).await
            }
            Tx::RemoteManual { connection } => {
                query_remote(connection.as_ref().expect("open transaction"), sql, params).await
            }
        }
    }

    /// Several statements as one script, in one round trip.
    pub async fn execute_batch(&mut self, sql: &str) -> DbResult<()> {
        match self {
            Tx::Local { guard, .. } => Ok(guard.as_ref().expect("open transaction").execute_batch(sql)?),
            Tx::Remote { transaction, .. } => {
                transaction.as_ref().expect("open transaction").execute_batch(sql).await?;
                Ok(())
            }
            Tx::RemoteManual { connection } => {
                connection.as_ref().expect("open transaction").execute_batch(sql).await?;
                Ok(())
            }
        }
    }

    pub async fn commit(mut self) -> DbResult<()> {
        match &mut self {
            Tx::Local { guard, foreign_keys_off } => {
                let connection = guard.take().expect("open transaction");
                let committed = connection.execute_batch("COMMIT");
                if committed.is_err() {
                    let _ = connection.execute_batch("ROLLBACK");
                }
                if *foreign_keys_off {
                    connection.execute_batch("PRAGMA foreign_keys = ON")?;
                }
                Ok(committed?)
            }
            Tx::Remote { transaction, .. } => {
                transaction.take().expect("open transaction").commit().await?;
                Ok(())
            }
            Tx::RemoteManual { connection } => {
                let connection = connection.take().expect("open transaction");
                if let Err(error) = connection.execute("COMMIT", ()).await {
                    let _ = connection.execute("ROLLBACK", ()).await;
                    return Err(error.into());
                }
                Ok(())
            }
        }
    }

    /// End the transaction without its changes. A local or client-managed
    /// transaction also rolls back when dropped; a rebuild step's remote
    /// transaction needs this call, or the server ends it when its stream
    /// expires.
    pub async fn rollback(mut self) {
        if let Tx::RemoteManual { connection } = &mut self {
            if let Some(connection) = connection.take() {
                let _ = connection.execute("ROLLBACK", ()).await;
            }
        }
    }
}

impl Drop for Tx {
    fn drop(&mut self) {
        if let Tx::Local { guard: Some(connection), foreign_keys_off } = self {
            let _ = connection.execute_batch("ROLLBACK");
            if *foreign_keys_off {
                let _ = connection.execute_batch("PRAGMA foreign_keys = ON");
            }
        }
        // A libSQL transaction dropped without commit is rolled back by the client.
    }
}

/// Split a script into complete statements, each with its own text. A
/// semicolon ends a statement only where SQLite says the text so far is
/// complete, so semicolons inside strings, comments, and trigger bodies stay
/// inside their statement. Text after the last statement that holds only
/// comments and spaces is dropped.
pub fn split_statements(sql: &str) -> DbResult<Vec<String>> {
    let mut statements = Vec::new();
    let mut start = 0;
    for (index, _) in sql.match_indices(';') {
        let candidate = &sql[start..=index];
        let text = std::ffi::CString::new(candidate).map_err(|_| DbError("A script holds a NUL character".into()))?;
        // SAFETY: the pointer is a NUL-terminated string that lives for the call.
        if unsafe { rusqlite::ffi::sqlite3_complete(text.as_ptr()) } == 1 {
            statements.push(candidate.trim().to_string());
            start = index + 1;
        }
    }
    let rest = &sql[start..];
    let only_comments = rest.lines().all(|line| {
        let line = line.trim();
        line.is_empty() || line.starts_with("--")
    });
    if !only_comments {
        return Err(DbError("A script ends with an incomplete statement".into()));
    }
    Ok(statements)
}

/// The first value of the first row as an integer.
pub fn first_integer(rows: &[Row]) -> Option<i64> {
    match rows.first().and_then(|row| row.first()) {
        Some(SqlValue::Integer(value)) => Some(*value),
        _ => None,
    }
}

pub fn text(value: &SqlValue) -> Option<&str> {
    match value {
        SqlValue::Text(text) => Some(text),
        _ => None,
    }
}

pub fn integer(value: &SqlValue) -> Option<i64> {
    match value {
        SqlValue::Integer(value) => Some(*value),
        _ => None,
    }
}

fn query_local(connection: &rusqlite::Connection, sql: &str, params: &[SqlValue]) -> DbResult<Vec<Row>> {
    let mut statement = connection.prepare(sql)?;
    let width = statement.column_count();
    let rows = statement
        .query_map(rusqlite::params_from_iter(params.iter()), |row| {
            (0..width)
                .map(|column| {
                    Ok(match row.get_ref(column)? {
                        rusqlite::types::ValueRef::Null => SqlValue::Null,
                        rusqlite::types::ValueRef::Integer(value) => SqlValue::Integer(value),
                        rusqlite::types::ValueRef::Real(value) => SqlValue::Real(value),
                        rusqlite::types::ValueRef::Text(bytes) => {
                            SqlValue::Text(String::from_utf8_lossy(bytes).into_owned())
                        }
                        rusqlite::types::ValueRef::Blob(_) => {
                            return Err(rusqlite::Error::InvalidColumnType(
                                column,
                                "binary value".into(),
                                rusqlite::types::Type::Blob,
                            ))
                        }
                    })
                })
                .collect()
        })?
        .collect::<rusqlite::Result<Vec<Row>>>()?;
    Ok(rows)
}

async fn query_remote(connection: &libsql::Connection, sql: &str, params: Vec<SqlValue>) -> DbResult<Vec<Row>> {
    let mut rows = connection.query(sql, libsql::params_from_iter(params.into_iter().map(to_libsql))).await?;
    collect_remote(&mut rows).await
}

async fn collect_remote(rows: &mut libsql::Rows) -> DbResult<Vec<Row>> {
    let width = rows.column_count();
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let mut values = Vec::with_capacity(width as usize);
        for column in 0..width {
            values.push(match row.get_value(column)? {
                libsql::Value::Null => SqlValue::Null,
                libsql::Value::Integer(value) => SqlValue::Integer(value),
                libsql::Value::Real(value) => SqlValue::Real(value),
                libsql::Value::Text(value) => SqlValue::Text(value),
                libsql::Value::Blob(_) => return Err(DbError("A host query returned a binary value".into())),
            });
        }
        out.push(values);
    }
    Ok(out)
}

fn to_libsql(value: SqlValue) -> libsql::Value {
    match value {
        SqlValue::Null => libsql::Value::Null,
        SqlValue::Integer(value) => libsql::Value::Integer(value),
        SqlValue::Real(value) => libsql::Value::Real(value),
        SqlValue::Text(value) => libsql::Value::Text(value),
    }
}

#[cfg(test)]
mod tests {
    use super::split_statements;

    #[test]
    fn a_script_splits_only_where_a_statement_is_complete() {
        let script = "-- a comment; with a semicolon\nCREATE TABLE t (a TEXT) STRICT, WITHOUT ROWID;\n\
                      INSERT INTO t VALUES ('x;y');\nCREATE TRIGGER g AFTER INSERT ON t BEGIN\n  SELECT 1;\n  SELECT 2;\nEND;\n-- the end\n";
        let statements = split_statements(script).unwrap();
        assert_eq!(statements.len(), 3, "{statements:?}");
        assert!(statements[0].ends_with("STRICT, WITHOUT ROWID;"));
        assert_eq!(statements[1], "INSERT INTO t VALUES ('x;y');");
        assert!(statements[2].starts_with("CREATE TRIGGER g") && statements[2].ends_with("END;"));
        assert!(split_statements("SELECT 1").is_err());
    }

    #[test]
    fn every_published_migration_splits_into_statements() {
        for step in athleticstandard::store::migrate::MIGRATION_CHAIN {
            let statements = split_statements(step.sql).unwrap();
            assert!(!statements.is_empty(), "{}", step.file);
        }
    }
}
