use crate::error::{AppError, AppResult};

const SERVICE: &str = "dev.tonbiattack.commit-village";

fn entry(account_id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, account_id)
        .map_err(|error| AppError::msg(format!("Windowsの資格情報ストアを開けません: {error}")))
}

pub fn store(account_id: &str, token: &str) -> AppResult<()> {
    entry(account_id)?
        .set_password(token)
        .map_err(|error| AppError::msg(format!("トークンを保存できません: {error}")))
}

pub fn load(account_id: &str) -> AppResult<Option<String>> {
    match entry(account_id)?.get_password() {
        Ok(token) if token.trim().is_empty() => Ok(None),
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(AppError::msg(format!(
            "保存済みトークンを読み出せません: {error}"
        ))),
    }
}

pub fn exists(account_id: &str) -> bool {
    matches!(load(account_id), Ok(Some(_)))
}

pub fn delete(account_id: &str) -> AppResult<()> {
    match entry(account_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(AppError::msg(format!(
            "保存済みトークンを削除できません: {error}"
        ))),
    }
}
