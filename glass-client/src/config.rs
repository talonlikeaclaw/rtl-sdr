//! Runtime configuration from command-line arguments and environment variables.

use std::time::Duration;

use url::Url;

/// Default plane-stats API base URL.
pub const DEFAULT_PLANE_STATS_URL: &str = "http://raspberrypi:8081";
/// Default tar1090 base URL.
pub const DEFAULT_TAR1090_URL: &str = "http://raspberrypi:8080";

/// Poll intervals and timeouts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollConfig {
    /// tar1090 live feed interval.
    pub live: Duration,
    /// plane-stats fast tier, such as `/api/live`.
    pub fast: Duration,
    /// plane-stats 30-second tier.
    pub slow: Duration,
    /// plane-stats 60-second tier.
    pub idle: Duration,
    /// Request timeout for live and tar1090 endpoints.
    pub live_timeout: Duration,
    /// Request timeout for plane-stats endpoints.
    pub slow_timeout: Duration,
    /// Maximum failed-poll backoff delay (production: 60 s).
    pub backoff_cap: Duration,
}

impl Default for PollConfig {
    fn default() -> Self {
        Self {
            live: Duration::from_secs(1),
            fast: Duration::from_secs(10),
            slow: Duration::from_secs(30),
            idle: Duration::from_secs(60),
            live_timeout: Duration::from_secs(3),
            slow_timeout: Duration::from_secs(10),
            backoff_cap: Duration::from_secs(60),
        }
    }
}

/// Effective application configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub plane_stats_url: Url,
    pub tar1090_url: Url,
    pub poll: PollConfig,
    pub reduce_motion: bool,
    pub reduce_transparency: bool,
}

impl Config {
    /// Reads arguments and environment variables from the current process.
    pub fn from_env_and_args() -> Result<Self, String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        Self::parse(&args, |key| std::env::var(key).ok())
    }

    /// Parses arguments and environment values without touching global state.
    ///
    /// CLI `--pi <host>` overrides both base URL environment variables.
    pub fn parse(args: &[String], env: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut plane_raw =
            env("PLANE_STATS_URL").unwrap_or_else(|| DEFAULT_PLANE_STATS_URL.to_string());
        let mut tar_raw = env("TAR1090_URL").unwrap_or_else(|| DEFAULT_TAR1090_URL.to_string());

        let mut poll = PollConfig::default();
        if let Some(raw) = env("GLASS_POLL_LIVE_SECS") {
            poll.live = parse_secs("GLASS_POLL_LIVE_SECS", &raw)?;
        }
        if let Some(raw) = env("GLASS_POLL_FAST_SECS") {
            poll.fast = parse_secs("GLASS_POLL_FAST_SECS", &raw)?;
        }
        if let Some(raw) = env("GLASS_POLL_SLOW_SECS") {
            poll.slow = parse_secs("GLASS_POLL_SLOW_SECS", &raw)?;
        }
        if let Some(raw) = env("GLASS_POLL_IDLE_SECS") {
            poll.idle = parse_secs("GLASS_POLL_IDLE_SECS", &raw)?;
        }

        let reduce_motion =
            parse_bool_opt("GLASS_REDUCE_MOTION", env("GLASS_REDUCE_MOTION").as_deref())?;
        let reduce_transparency = parse_bool_opt(
            "GLASS_REDUCE_TRANSPARENCY",
            env("GLASS_REDUCE_TRANSPARENCY").as_deref(),
        )?;

        let mut pi_host: Option<&str> = None;
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--pi" => {
                    let Some(raw) = iter.next() else {
                        return Err("--pi requires a host name".to_string());
                    };
                    pi_host = Some(validate_pi_host(raw)?);
                }
                other => {
                    return Err(format!(
                        "unknown argument {other:?}; usage: glass-client [--pi <host>]"
                    ));
                }
            }
        }

        if let Some(host) = pi_host {
            plane_raw = format!("http://{host}:8081");
            tar_raw = format!("http://{host}:8080");
        }

        let plane_stats_url = parse_base_url("PLANE_STATS_URL", &plane_raw)?;
        let tar1090_url = parse_base_url("TAR1090_URL", &tar_raw)?;

        Ok(Self {
            plane_stats_url,
            tar1090_url,
            poll,
            reduce_motion,
            reduce_transparency,
        })
    }

    /// Builds the `/api/stats` endpoint from the plane-stats base URL.
    pub fn stats_url(&self) -> Result<Url, String> {
        self.plane_stats_url
            .join("api/stats")
            .map_err(|e| format!("build stats URL: {e}"))
    }
}

fn parse_base_url(name: &str, raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{name} is empty"));
    }
    let mut url = Url::parse(trimmed).map_err(|e| format!("invalid {name} {trimmed:?}: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("{name} must use http or https: {trimmed:?}"));
    }
    if url.host_str().is_none() {
        return Err(format!("{name} has no host: {trimmed:?}"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(format!("{name} must not contain credentials: {trimmed:?}"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(format!(
            "{name} must not contain a query or fragment: {trimmed:?}"
        ));
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

fn validate_pi_host(raw: &str) -> Result<&str, String> {
    let host = raw.trim();
    if host.is_empty() {
        return Err("--pi requires a host name".to_string());
    }
    if host.contains("://")
        || host.contains('/')
        || host.contains('?')
        || host.contains('#')
        || host.contains('@')
        || host.contains(':')
        || host.chars().any(char::is_whitespace)
    {
        return Err(format!(
            "--pi expects a host name only (no scheme, port, or path): {raw:?}"
        ));
    }
    Ok(host)
}

fn parse_secs(name: &str, raw: &str) -> Result<Duration, String> {
    let value: u64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("{name} must be a positive integer number of seconds: {raw:?}"))?;
    if value == 0 {
        return Err(format!("{name} must be greater than zero"));
    }
    Ok(Duration::from_secs(value))
}

fn parse_bool_opt(name: &str, raw: Option<&str>) -> Result<bool, String> {
    match raw.map(str::trim) {
        None | Some("") => Ok(false),
        Some(value) => match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => Err(format!("{name} must be 1/true or 0/false: {value:?}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn parse_with(args: &[&str], env_pairs: &[(&str, &str)]) -> Result<Config, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let env: HashMap<String, String> = env_pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        Config::parse(&args, |key| env.get(key).cloned())
    }

    #[test]
    fn defaults_use_raspberrypi_and_standard_poll_times() {
        let config = parse_with(&[], &[]).expect("defaults");
        assert_eq!(
            config.stats_url().unwrap().as_str(),
            "http://raspberrypi:8081/api/stats"
        );
        assert_eq!(
            config
                .tar1090_url
                .join("data/aircraft.json")
                .unwrap()
                .as_str(),
            "http://raspberrypi:8080/data/aircraft.json"
        );
        assert_eq!(config.poll, PollConfig::default());
        assert_eq!(config.poll.backoff_cap, Duration::from_secs(60));
        assert!(!config.reduce_motion);
        assert!(!config.reduce_transparency);
    }

    #[test]
    fn env_overrides_urls_poll_times_and_theme_flags() {
        let config = parse_with(
            &[],
            &[
                ("PLANE_STATS_URL", "https://pi.example:9001/"),
                ("TAR1090_URL", "http://192.168.1.50:8080"),
                ("GLASS_POLL_LIVE_SECS", "2"),
                ("GLASS_POLL_FAST_SECS", "11"),
                ("GLASS_POLL_SLOW_SECS", "31"),
                ("GLASS_POLL_IDLE_SECS", "61"),
                ("GLASS_REDUCE_MOTION", "1"),
                ("GLASS_REDUCE_TRANSPARENCY", "true"),
            ],
        )
        .expect("env config");
        assert_eq!(config.plane_stats_url.as_str(), "https://pi.example:9001/");
        assert_eq!(config.tar1090_url.as_str(), "http://192.168.1.50:8080/");
        assert_eq!(config.poll.live, Duration::from_secs(2));
        assert_eq!(config.poll.fast, Duration::from_secs(11));
        assert_eq!(config.poll.slow, Duration::from_secs(31));
        assert_eq!(config.poll.idle, Duration::from_secs(61));
        assert!(config.reduce_motion);
        assert!(config.reduce_transparency);
    }

    #[test]
    fn pi_argument_overrides_both_env_urls() {
        let config = parse_with(
            &["--pi", "pi.local"],
            &[
                ("PLANE_STATS_URL", "http://other:9001"),
                ("TAR1090_URL", "http://other:9002"),
            ],
        )
        .expect("--pi config");
        assert_eq!(
            config.stats_url().unwrap().as_str(),
            "http://pi.local:8081/api/stats"
        );
        assert_eq!(
            config
                .tar1090_url
                .join("data/aircraft.json")
                .unwrap()
                .as_str(),
            "http://pi.local:8080/data/aircraft.json"
        );
    }

    #[test]
    fn invalid_urls_arguments_and_intervals_are_errors() {
        assert!(parse_with(&[], &[("PLANE_STATS_URL", "ftp://pi:8081")])
            .unwrap_err()
            .contains("PLANE_STATS_URL"));
        assert!(parse_with(&[], &[("PLANE_STATS_URL", "not a url")])
            .unwrap_err()
            .contains("PLANE_STATS_URL"));
        assert!(
            parse_with(&[], &[("PLANE_STATS_URL", "http://pi:8081?x=1")])
                .unwrap_err()
                .contains("PLANE_STATS_URL")
        );
        assert!(parse_with(&[], &[("GLASS_POLL_LIVE_SECS", "0")])
            .unwrap_err()
            .contains("GLASS_POLL_LIVE_SECS"));
        assert!(parse_with(&[], &[("GLASS_POLL_SLOW_SECS", "abc")])
            .unwrap_err()
            .contains("GLASS_POLL_SLOW_SECS"));
        assert!(parse_with(&[], &[("GLASS_REDUCE_MOTION", "maybe")])
            .unwrap_err()
            .contains("GLASS_REDUCE_MOTION"));
        assert!(parse_with(&["--pi"], &[]).unwrap_err().contains("--pi"));
        assert!(parse_with(&["--pi", "http://pi"], &[])
            .unwrap_err()
            .contains("--pi"));
        assert!(parse_with(&["--pi", "pi:8081"], &[])
            .unwrap_err()
            .contains("--pi"));
        assert!(parse_with(&["--unknown"], &[])
            .unwrap_err()
            .contains("--unknown"));
    }
}
