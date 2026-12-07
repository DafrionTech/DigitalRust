//! Request-scoped SQLite transactions for standalone SeaORM repositories.

mod graph_store;

pub use graph_store::GraphStore;

use digitalrust_runtime::persistence::StorageFailure;
use std::fmt;
use std::future::Future;
use std::pin::Pin;

use sea_orm::{
    ConnectOptions, Database, DatabaseConnection, DatabaseTransaction, DbErr, RuntimeErr,
    TransactionError, TransactionTrait,
};

/// The portable failure category is safe to expose. The database cause is for diagnostics.
#[derive(Debug)]
pub struct StoreError(DbErr);

impl StoreError {
    /// Return the runtime classification without exposing SQL or connection details.
    pub fn kind(&self) -> StorageFailure {
        let runtime_error = match &self.0 {
            DbErr::Conn(err) | DbErr::Exec(err) | DbErr::Query(err) => err,
            // With one connection per pool, a request that waits out the acquire timeout met a busy store.
            DbErr::ConnectionAcquire(sea_orm::ConnAcquireErr::Timeout) => {
                return StorageFailure::Busy;
            }
            _ => return StorageFailure::Failed,
        };
        if let RuntimeErr::SqlxError(sea_orm::sqlx::Error::Database(error)) = runtime_error {
            // SQLite's extended result codes keep the primary code in the low byte.
            let primary = error
                .code()
                .and_then(|code| code.parse::<i32>().ok())
                .map(|code| code & 0xff);
            if matches!(primary, Some(5 | 6)) {
                return StorageFailure::Busy;
            }
        }
        StorageFailure::Failed
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind() {
            StorageFailure::Busy => "storage is busy",
            StorageFailure::Failed => "storage request failed",
        })
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// An application repository uses this handle in its infrastructure layer.
/// A single request can run multiple entity operations in the same transaction.
#[derive(Clone)]
pub struct SqliteStore {
    connection: DatabaseConnection,
}

impl SqliteStore {
    /// Connect to a SQLite database. Configure file creation or in-memory mode in the URL.
    pub async fn connect(url: &str) -> Result<Self, StoreError> {
        let mut options = ConnectOptions::new(url);
        // One connection: a private in-memory database belongs to it, and concurrent file writers otherwise fail as busy.
        options.max_connections(1);
        Ok(Self {
            connection: Database::connect(options).await.map_err(StoreError)?,
        })
    }

    /// Open a request transaction. Dropping it without `commit` rolls it back.
    pub async fn begin(&self) -> Result<DatabaseTransaction, StoreError> {
        self.connection.begin().await.map_err(StoreError)
    }

    /// Commit a successful request and roll back a failed one.
    /// Keep generated mappers inside the callback so all of them use the same transaction.
    pub async fn transaction<T, F>(&self, work: F) -> Result<T, StoreError>
    where
        T: Send,
        F: for<'a> FnOnce(
                &'a DatabaseTransaction,
            )
                -> Pin<Box<dyn Future<Output = Result<T, DbErr>> + Send + 'a>>
            + Send,
    {
        self.connection
            .transaction(work)
            .await
            .map_err(|error| match error {
                TransactionError::Connection(error) | TransactionError::Transaction(error) => {
                    StoreError(error)
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_acquire_timeout_is_busy() {
        let timeout = DbErr::ConnectionAcquire(sea_orm::ConnAcquireErr::Timeout);
        assert_eq!(StoreError(timeout).kind(), StorageFailure::Busy);
    }
}
