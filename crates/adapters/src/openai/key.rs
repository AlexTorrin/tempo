use llm::Error;
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

const TOOL: &str = "/usr/bin/secret-tool";

/// Intentionally no Debug, serialization or public accessor.
pub struct ApiKey(pub(super) String);

impl ApiKey {
    pub fn session(value: String) -> Result<Self, Error> {
        if !(1..=512).contains(&value.len()) || !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::SecretUnavailable);
        }
        Ok(Self(value))
    }

    pub async fn save(&self) -> Result<(), Error> {
        secret(TOOL, "store", Some(self)).await.map(|_| ())
    }

    pub async fn load() -> Result<Self, Error> {
        secret(TOOL, "lookup", None)
            .await
            .and_then(|bytes| String::from_utf8(bytes).map_err(|_| Error::SecretUnavailable))
            .and_then(Self::session)
    }

    pub async fn forget() -> Result<(), Error> {
        secret(TOOL, "clear", None).await.map(|_| ())
    }
}

async fn secret(tool: &str, action: &str, input: Option<&ApiKey>) -> Result<Vec<u8>, Error> {
    tokio::time::timeout(Duration::from_secs(30), async {
        let mut command = Command::new(tool);
        command.arg(action);
        if input.is_some() {
            command.arg("--label=Tempo OpenAI");
        }
        let mut child = command
            .args(["application", "tempo", "provider", "openai"])
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        if let Some(key) = input {
            stdin.write_all(key.0.as_bytes()).await?;
        }
        drop(stdin);
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .unwrap()
            .take(514)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() > 513 || !child.wait().await?.success() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        Ok::<_, std::io::Error>(bytes)
    })
    .await
    .map_err(|_| Error::SecretUnavailable)?
    .map_err(|_| Error::SecretUnavailable)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn secret_service_uses_stdin_and_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper");
        let tool = path.to_str().unwrap();
        assert_eq!(
            secret(tool, "lookup", None).await,
            Err(Error::SecretUnavailable)
        );
        assert!(ApiKey::session("bad\nheader".into()).is_err());
        let key = ApiKey::session("fixture".into()).unwrap();
        std::fs::write(
            &path,
            r#"#!/bin/sh
case "$*" in
 "store --label=Tempo OpenAI application tempo provider openai") cat > "$0.data";;
 "lookup application tempo provider openai") cat "$0.data";;
 "clear application tempo provider openai") rm "$0.data";;
 *) exit 1;;
esac
"#,
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        secret(tool, "store", Some(&key)).await.unwrap();
        assert_eq!(secret(tool, "lookup", None).await.unwrap(), b"fixture");
        secret(tool, "clear", None).await.unwrap();
        assert!(secret(tool, "lookup", None).await.is_err());
    }
}
