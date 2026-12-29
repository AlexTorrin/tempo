use serde::Serialize;

#[derive(Serialize, ts_rs::TS)]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
}

/// Read immutable build metadata without initializing a window.
/// ```
/// let info = desktop::app_info();
/// assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
/// assert_eq!(info.platform, std::env::consts::OS);
/// ```
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        platform: std::env::consts::OS.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn ipc_preserves_metadata_strings(version in ".*", platform in ".*") {
            let info = AppInfo { version, platform };
            let wire = serde_json::to_value(&info).unwrap();
            prop_assert_eq!(wire, serde_json::json!({
                "version": info.version, "platform": info.platform
            }));
        }
    }
}
