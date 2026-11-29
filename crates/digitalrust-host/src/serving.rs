//! Main for a served host: typed settings from the command line, checked before anything is
//! served (Aphrodites 2.11), and a shutdown signal that lets requests in flight finish.
//!
//! ```text
//! let settings = settings_from_args(&SETTINGS, std::env::args().skip(1))?;
//! let addr = address(&settings, "address")?;
//! axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()?).await?;
//! ```

use digitalrust_runtime::configuration::{Setting, SettingError, SettingsRegistry};
use std::fmt;
use std::future::Future;
use std::net::SocketAddr;

/// A setting of the right type whose value still cannot be used. It names the setting.
#[derive(Debug)]
pub struct StartError {
    pub setting: &'static str,
    pub reason: String,
}

impl StartError {
    pub fn new(setting: &'static str, reason: impl fmt::Display) -> Self {
        Self {
            setting,
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "setting `{}`: {}", self.setting, self.reason)
    }
}

impl std::error::Error for StartError {}

/// Loads `declared` from `name=value` arguments; a setting not given takes its default.
/// An argument without `=` is refused as a setting of that name.
pub fn settings_from_args(
    declared: &'static [Setting],
    args: impl IntoIterator<Item = String>,
) -> Result<SettingsRegistry, SettingError> {
    let pairs = args.into_iter().map(|arg| match arg.split_once('=') {
        Some((name, value)) => (name.to_owned(), value.to_owned()),
        None => (arg, String::new()),
    });
    SettingsRegistry::load(declared, pairs)
}

/// The text setting `name` read as a socket address, such as `127.0.0.1:8080`.
pub fn address(settings: &SettingsRegistry, name: &'static str) -> Result<SocketAddr, StartError> {
    settings
        .text(name)
        .parse()
        .map_err(|_| StartError::new(name, "must be an address such as `127.0.0.1:8080`"))
}

/// Resolves on the first Ctrl-C or SIGTERM. The handlers are installed by this call, so call it
/// before serving: a signal that arrives later is caught, not fatal. A second signal while the
/// requests in flight drain ends the process at once. Needs a Tokio runtime.
pub fn shutdown_signal() -> std::io::Result<impl Future<Output = ()> + Send + 'static> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut interrupt = signal(SignalKind::interrupt())?;
        let mut terminate = signal(SignalKind::terminate())?;
        Ok(async move {
            either(&mut interrupt, &mut terminate).await;
            tokio::spawn(async move {
                either(&mut interrupt, &mut terminate).await;
                std::process::exit(130);
            });
        })
    }
    #[cfg(not(unix))]
    {
        Ok(async {
            let _ = tokio::signal::ctrl_c().await;
            tokio::spawn(async {
                let _ = tokio::signal::ctrl_c().await;
                std::process::exit(130);
            });
        })
    }
}

#[cfg(unix)]
async fn either(a: &mut tokio::signal::unix::Signal, b: &mut tokio::signal::unix::Signal) {
    std::future::poll_fn(|cx| {
        if a.poll_recv(cx).is_ready() || b.poll_recv(cx).is_ready() {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_runtime::configuration::SettingType;

    static DECLARED: [Setting; 2] = [
        Setting::new("address", SettingType::Text, "127.0.0.1:8080"),
        Setting::new("workers", SettingType::Integer, "1"),
    ];

    fn load(args: &[&str]) -> Result<SettingsRegistry, SettingError> {
        settings_from_args(&DECLARED, args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn arguments_override_defaults() {
        let settings = load(&["address=0.0.0.0:9000"]).unwrap();
        assert_eq!(address(&settings, "address").unwrap().port(), 9000);
        assert_eq!(settings.integer("workers"), 1);
    }

    #[test]
    fn a_bad_address_is_refused_naming_the_setting() {
        let settings = load(&["address=localhost"]).unwrap();
        let refused = address(&settings, "address").unwrap_err();
        assert_eq!(refused.setting, "address");
        assert!(refused.to_string().starts_with("setting `address`"));
    }

    #[test]
    fn a_bare_or_unknown_argument_is_refused() {
        assert_eq!(
            load(&["127.0.0.1:1"]).unwrap_err(),
            SettingError::Unknown("127.0.0.1:1".into())
        );
        assert_eq!(
            load(&["adress=x"]).unwrap_err(),
            SettingError::Unknown("adress".into())
        );
        assert!(matches!(
            load(&["workers=many"]).unwrap_err(),
            SettingError::WrongType {
                setting: "workers",
                ..
            }
        ));
    }
}
