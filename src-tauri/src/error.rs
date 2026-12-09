use serde::Serialize;

/// Application error type. Every variant is converted into a short Japanese
/// message before it reaches the UI. Tokens are never included in messages.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("データベースエラー: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("通信エラー: {0}")]
    Http(#[from] reqwest::Error),
    #[error("ファイル操作に失敗しました: {0}")]
    Io(#[from] std::io::Error),
    #[error("応答の解析に失敗しました: {0}")]
    Json(#[from] serde_json::Error),
    #[error("資格情報の保存に失敗しました: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("{0}")]
    Message(String),
    #[error("GitHub APIのレート制限に達しました。{reset_at} 以降に再試行してください。")]
    RateLimited { reset_at: i64 },
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> Self {
        AppError::Message(format!("アプリケーションエラー: {error}"))
    }
}

impl AppError {
    pub fn msg(text: impl Into<String>) -> Self {
        AppError::Message(text.into())
    }

    pub fn rate_limited(reset_at: i64) -> Self {
        AppError::RateLimited { reset_at }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
