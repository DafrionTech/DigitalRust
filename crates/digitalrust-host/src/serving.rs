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
use std::time::Duration;

/// How long the requests in flight may drain after the first signal before the process ends.
pub const DRAIN_LIMIT: Duration = Duration::from_secs(30);

/// A setting that cannot be used, given wrongly, or not declared. It names the setting.
#[derive(Debug)]
pub struct StartError {
    pub setting: String,
    pub reason: String,
}

impl StartError {
    pub fn new(setting: impl Into<String>, reason: impl fmt::Display) -> Self {
        Self {
            setting: setting.into(),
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
/// An argument that names no declared setting, or a setting given twice, is refused.
pub fn settings_from_args(
    declared: &'static [Setting],
    args: impl IntoIterator<Item = String>,
) -> Result<SettingsRegistry, StartError> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for arg in args {
        let (name, value) = arg.split_once('=').unwrap_or((&arg, ""));
        if !declared.iter().any(|s| s.name == name) {
            let names: Vec<_> = declared.iter().map(|s| format!("`{}`", s.name)).collect();
            return Err(StartError::new(
                name,
                format!(
                    "no such setting; give `name=value` with one of {}",
                    names.join(", ")
                ),
            ));
        }
        if pairs.iter().any(|(given, _)| given == name) {
            return Err(StartError::new(name, "is given twice"));
        }
        pairs.push((name.to_owned(), value.to_owned()));
    }
    SettingsRegistry::load(declared, pairs).map_err(|e| match e {
        SettingError::WrongType { setting, expected } => {
            StartError::new(setting, format!("must be {expected:?}"))
        }
        SettingError::Unknown(name) => StartError::new(name, "no such setting"),
    })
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
/// requests in flight drain, or a drain longer than [`DRAIN_LIMIT`], ends the process with exit
/// status 130. Needs a Tokio runtime.
pub fn shutdown_signal() -> std::io::Result<impl Future<Output = ()> + Send + 'static> {
    shutdown_signal_within(DRAIN_LIMIT)
}

fn shutdown_signal_within(
    limit: Duration,
) -> std::io::Result<impl Future<Output = ()> + Send + 'static> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut interrupt = signal(SignalKind::interrupt())?;
        let mut terminate = signal(SignalKind::terminate())?;
        Ok(async move {
            either(&mut interrupt, &mut terminate).await;
            tokio::spawn(async move {
                let _ = tokio::time::timeout(limit, either(&mut interrupt, &mut terminate)).await;
                std::process::exit(130);
            });
        })
    }
    #[cfg(not(unix))]
    {
        Ok(async move {
            let _ = tokio::signal::ctrl_c().await;
            tokio::spawn(async move {
                let _ = tokio::time::timeout(limit, tokio::signal::ctrl_c()).await;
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

    fn load(args: &[&str]) -> Result<SettingsRegistry, StartError> {
        settings_from_args(&DECLARED, args.iter().map(|a| a.to_string()))
    }

    /// Runs in a child process, as it ends the process it runs in.
    #[cfg(unix)]
    #[test]
    fn a_drain_longer_than_the_limit_ends_the_process() {
        if std::env::var_os("DRAIN_CHILD").is_some() {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let signal = shutdown_signal_within(Duration::from_millis(100)).unwrap();
                    let me = std::process::id().to_string();
                    std::process::Command::new("kill")
                        .args(["-TERM", &me])
                        .status()
                        .unwrap();
                    signal.await;
                    // A drain that never ends.
                    tokio::time::sleep(Duration::from_secs(10)).await;
                });
            std::process::exit(0);
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "serving::tests::a_drain_longer_than_the_limit_ends_the_process",
            ])
            .env("DRAIN_CHILD", "1")
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(130), "{child:?}");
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
    fn a_bare_unknown_repeated_or_wrong_typed_argument_is_refused() {
        let refused = |args: &[&str]| load(args).unwrap_err().to_string();
        // The old positional form: the message says what to write instead.
        assert_eq!(
            refused(&["127.0.0.1:1"]),
            "setting `127.0.0.1:1`: no such setting; give `name=value` with one of `address`, `workers`"
        );
        assert!(refused(&["adress=x"]).starts_with("setting `adress`: no such setting"));
        assert_eq!(
            refused(&["workers=2", "workers=3"]),
            "setting `workers`: is given twice"
        );
        assert_eq!(
            refused(&["workers=many"]),
            "setting `workers`: must be Integer"
        );
    }
}
