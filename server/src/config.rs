//! Server settings, read from the environment.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Everything about a server that can be set from outside.
#[derive(Debug, Clone)]
pub struct Config {
    /// Address to listen on.
    pub bind: SocketAddr,
    /// Web origins allowed to connect, such as `https://example.com`. Empty
    /// allows any. Clients that send no `Origin` (the desktop game) are
    /// always allowed: the check exists to stop other websites using a
    /// player's browser to reach this server. From the environment, a name
    /// given without `https://` is read as having it (`origin_named`).
    pub allowed_origins: Vec<String>,
    /// Answer only what came through Cloudflare (`http::through_cloudflare`),
    /// and the health check. For a server whose name goes through
    /// Cloudflare's proxy, behind a host that names who reached it as
    /// Railway does.
    pub cloudflare_only: bool,
    /// A secret that Cloudflare adds to every request it passes on from
    /// the server's own name, as the `X-Edge-Secret` header (a rule made in
    /// Cloudflare's dashboard). Set, the server answers only requests that
    /// carry it, and the health check (`http::through_cloudflare`). Where
    /// `cloudflare_only` shows a request came from some Cloudflare address,
    /// which any Cloudflare customer's own code can send from, this shows
    /// it came through this server's own name and whatever rules stand
    /// there.
    pub edge_secret: Option<String>,
    /// Most open connections.
    pub max_connections: usize,
    /// Most open connections from one network address (`http::Callers`),
    /// and most seats held for it, those of players who dropped among them
    /// (`Hub::hello`): one address's share of the lobbies and matches. Many
    /// players can be behind one address (a school, a mobile network), so
    /// it is set for a classroom and more, not for one household.
    pub max_connections_per_address: usize,
    /// Most lobbies, in a match or not.
    pub max_lobbies: usize,
    /// Most of them opened from one network address, those in a match among
    /// them: one address's share, set for a classroom and more.
    pub max_lobbies_per_address: usize,
    /// Most matches running at once. Each runs the simulation on a thread
    /// of its own.
    pub max_matches: usize,
    /// How long a dropped player's seat is held for them.
    pub reconnect_grace: Duration,
    /// How long matches may go on once the server is asked to stop
    /// (`drain`): none, unless `DRAIN_SECONDS` says so or the host does
    /// ([`STOPPING_TAKES`]). It stops sooner once nobody plays.
    pub drain: Duration,
    /// Simulation ticks per second.
    pub tick_rate: u32,
    /// How long a connection may have nothing to carry before the server
    /// pings it (`connection.rs`). Not read from the environment: tests
    /// shorten it.
    pub keep_alive: Duration,
    /// The Postgres database usage reports are kept in (`events.rs`), as
    /// `postgres://user:password@host/name`. Unset, they are taken and
    /// dropped. It holds a password: never log it.
    pub database_url: Option<String>,
    /// How often a database that isn't answering is asked again. Not read
    /// from the environment: tests shorten it.
    pub database_retry: Duration,
    /// The password of the stats page (`/stats`). Unset, there is no page.
    pub stats_token: Option<String>,
    /// Directory containing the built admin dashboard assets (`STATS_ADMIN_DIR`).
    pub stats_admin_dir: Option<String>,
    /// Salt used when hashing visitor network prefixes for `events.ip_hash`
    /// (`IP_HASH_SALT`). A secret: never log it.
    pub ip_hash_salt: Option<String>,
    /// Developer / QA email addresses excluded from stats by default
    /// (`STATS_EXCLUDE_EMAILS`).
    pub stats_exclude_emails: Vec<String>,
    /// Developer / QA install IDs excluded from stats by default
    /// (`STATS_EXCLUDE_INSTALLS`).
    pub stats_exclude_installs: Vec<String>,
    /// Developer / QA IPs or pre-hashed 64-hex IP hashes excluded from stats
    /// by default (`STATS_EXCLUDE_IPS`).
    pub stats_exclude_ips: Vec<String>,
    /// How many days a usage report is kept; 0 keeps them for good.
    pub events_keep_days: u32,
    /// A multiplayer match stopped undecided before this many seconds of
    /// match time is not kept in anyone's history. Not read from the
    /// environment: tests keep every match.
    pub record_after_seconds: u32,
    /// How long a server shutting down waits for its matches' records to
    /// be written. Not read from the environment.
    pub shutdown_wait: Duration,
    /// The Cloudflare account sign-in emails are sent through (Cloudflare
    /// Email Service, `mail.rs`): its id, as in the address of its
    /// dashboard, letters and digits only (`mail::account_id`). Sending
    /// needs the token below as well. With neither this pair nor Resend's
    /// key, sign-in is off; guests and histories still work.
    pub cloudflare_account_id: Option<String>,
    /// An API token of that account with the Email Sending Write
    /// permission. A secret: never log it.
    pub cloudflare_api_token: Option<String>,
    /// Cloudflare's API, or a stand-in to try sign-in without sending
    /// anything.
    pub cloudflare_api_url: String,
    /// Resend's API key: who sent the emails before Cloudflare did, and
    /// still does where this is set and Cloudflare's pair is not. A secret:
    /// never log it.
    pub resend_api_key: Option<String>,
    /// Who sign-in emails are from, as `Name <address>` at a domain the
    /// sender sends for (onboarded to Email Sending at Cloudflare, verified
    /// at Resend). Sign-in needs it as well as a sender.
    pub signin_from: Option<String>,
    /// The page an emailed link opens, with the code after its `#`.
    pub signin_link: String,
    /// Where Resend is handed emails: its API, or a stand-in.
    pub resend_url: String,
}

/// The website's page that finishes a sign-in from an emailed link.
pub const SIGNIN_LINK: &str = "https://rise-of-empires.com/signin/";
/// Cloudflare's API, which every call starts with.
pub const CLOUDFLARE_API_URL: &str = "https://api.cloudflare.com/client/v4";
/// Resend's API for sending one email.
pub const RESEND_URL: &str = "https://api.resend.com/emails";

/// What stopping itself takes, at most: ending the matches, writing their
/// records (`shutdown_wait`), closing the connections. Where the host says
/// how long it leaves between asking a server to stop and killing it
/// (Railway's `RAILWAY_DEPLOYMENT_DRAINING_SECONDS`), matches may go on for
/// all of that but this.
pub const STOPPING_TAKES: Duration = Duration::from_secs(10);

/// The shortest stats password taken: the page is on the open internet.
pub const MIN_STATS_TOKEN: usize = 16;
/// The shortest `EDGE_SECRET` the server starts with.
pub const MIN_EDGE_SECRET: usize = 24;

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8080),
            allowed_origins: Vec::new(),
            cloudflare_only: false,
            edge_secret: None,
            max_connections: 1000,
            max_connections_per_address: 64,
            max_lobbies: 200,
            max_lobbies_per_address: 16,
            max_matches: 50,
            reconnect_grace: Duration::from_secs(300),
            drain: Duration::ZERO,
            tick_rate: 20,
            keep_alive: Duration::from_secs(30),
            database_url: None,
            database_retry: Duration::from_secs(15),
            stats_token: None,
            stats_admin_dir: None,
            ip_hash_salt: None,
            stats_exclude_emails: Vec::new(),
            stats_exclude_installs: Vec::new(),
            stats_exclude_ips: Vec::new(),
            events_keep_days: 400,
            record_after_seconds: crate::record::KEEP_AFTER_SECONDS,
            shutdown_wait: Duration::from_secs(5),
            cloudflare_account_id: None,
            cloudflare_api_token: None,
            cloudflare_api_url: CLOUDFLARE_API_URL.to_owned(),
            resend_api_key: None,
            signin_from: None,
            signin_link: SIGNIN_LINK.to_owned(),
            resend_url: RESEND_URL.to_owned(),
        }
    }
}

impl Config {
    /// Read the settings from the process environment. Anything unset keeps
    /// its default; anything set but unreadable is an error, so a typo does
    /// not silently run the server with a default.
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut config = Self::default();

        if let Some(host) = get("BIND") {
            let ip = host
                .parse()
                .map_err(|_| format!("BIND is not an IP address: {host}"))?;
            config.bind.set_ip(ip);
        }
        if let Some(port) = number(&get, "PORT")? {
            config.bind.set_port(port);
        }
        if let Some(origins) = get("ALLOWED_ORIGINS") {
            config.allowed_origins = origins
                .split(',')
                .map(|origin| origin.trim().trim_end_matches('/').to_ascii_lowercase())
                .filter(|origin| !origin.is_empty())
                .map(origin_named)
                .collect();
        }
        if let Some(only) = get("CLOUDFLARE_ONLY") {
            config.cloudflare_only = match only.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => true,
                "" | "0" | "false" | "no" | "off" => false,
                _ => return Err(format!("CLOUDFLARE_ONLY is neither true nor false: {only}")),
            };
        }
        if let Some(secret) = get("EDGE_SECRET").filter(|secret| !secret.trim().is_empty()) {
            let secret = secret.trim().to_owned();
            if secret.len() < MIN_EDGE_SECRET {
                return Err(format!(
                    "EDGE_SECRET must be at least {MIN_EDGE_SECRET} characters"
                ));
            }
            // It travels as a header's value.
            if !secret.bytes().all(|byte| byte.is_ascii_graphic()) {
                return Err(
                    "EDGE_SECRET must be letters, digits and punctuation, with no spaces"
                        .to_string(),
                );
            }
            config.edge_secret = Some(secret);
        }
        if let Some(count) = number(&get, "MAX_CONNECTIONS")? {
            config.max_connections = count;
        }
        if let Some(count) = number::<usize>(&get, "MAX_CONNECTIONS_PER_ADDRESS")? {
            if count == 0 {
                return Err("MAX_CONNECTIONS_PER_ADDRESS must be at least 1".to_string());
            }
            config.max_connections_per_address = count;
        }
        if let Some(count) = number(&get, "MAX_LOBBIES")? {
            config.max_lobbies = count;
        }
        if let Some(count) = number::<usize>(&get, "MAX_LOBBIES_PER_ADDRESS")? {
            if count == 0 {
                return Err("MAX_LOBBIES_PER_ADDRESS must be at least 1".to_string());
            }
            config.max_lobbies_per_address = count;
        }
        if let Some(count) = number(&get, "MAX_MATCHES")? {
            config.max_matches = count;
        }
        if let Some(seconds) = number(&get, "RECONNECT_GRACE_SECS")? {
            config.reconnect_grace = Duration::from_secs(seconds);
        }
        if let Some(seconds) = number(&get, "DRAIN_SECONDS")? {
            config.drain = Duration::from_secs(seconds);
        } else if let Some(seconds) = get("RAILWAY_DEPLOYMENT_DRAINING_SECONDS")
            // The host's setting, not one of ours: it stops no server.
            .and_then(|text| text.trim().parse().ok())
        {
            config.drain = Duration::from_secs(seconds).saturating_sub(STOPPING_TAKES);
        }
        if let Some(rate) = number::<u32>(&get, "TICK_RATE")? {
            if !(1..=60).contains(&rate) {
                return Err(format!("TICK_RATE must be between 1 and 60, not {rate}"));
            }
            config.tick_rate = rate;
        }
        // Whether it can be read is found out when it is used (`serve`): a
        // mistake in it must not stop the server, which matches need.
        if let Some(url) = get("DATABASE_URL").filter(|url| !url.trim().is_empty()) {
            config.database_url = Some(url.trim().to_owned());
        }
        if let Some(token) = get("STATS_TOKEN").filter(|token| !token.trim().is_empty()) {
            let token = token.trim().to_owned();
            if token.len() < MIN_STATS_TOKEN {
                return Err(format!(
                    "STATS_TOKEN must be at least {MIN_STATS_TOKEN} characters"
                ));
            }
            config.stats_token = Some(token);
        }
        if let Some(days) = number(&get, "EVENTS_KEEP_DAYS")? {
            config.events_keep_days = days;
        }
        let set = |name: &str| {
            get(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        config.stats_admin_dir = set("STATS_ADMIN_DIR");
        config.ip_hash_salt = set("IP_HASH_SALT");
        if let Some(emails) = get("STATS_EXCLUDE_EMAILS") {
            config.stats_exclude_emails = emails
                .split(',')
                .map(|value| value.trim().to_ascii_lowercase())
                .filter(|value| !value.is_empty())
                .collect();
        }
        if let Some(installs) = get("STATS_EXCLUDE_INSTALLS") {
            config.stats_exclude_installs = installs
                .split(',')
                .map(|value| value.trim().to_ascii_lowercase())
                .filter(|value| !value.is_empty())
                .collect();
        }
        if let Some(ips) = get("STATS_EXCLUDE_IPS") {
            config.stats_exclude_ips = ips
                .split(',')
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .collect();
        }
        // Neither is checked here: one that can't be right switches sign-in
        // off with a line in the log (`mail::at_start`), and the server
        // runs; matches don't need it. Nor is one ever echoed: a token
        // pasted where the id goes must not reach the log.
        config.cloudflare_account_id = set("CLOUDFLARE_ACCOUNT_ID");
        config.cloudflare_api_token = set("CLOUDFLARE_API_TOKEN");
        if let Some(url) = set("CLOUDFLARE_API_URL") {
            config.cloudflare_api_url = url.trim_end_matches('/').to_owned();
        }
        config.resend_api_key = set("RESEND_API_KEY");
        if let Some(from) = set("SIGNIN_FROM") {
            if !from.contains('@') {
                return Err(format!("SIGNIN_FROM must name an address: {from}"));
            }
            config.signin_from = Some(from);
        }
        if let Some(link) = set("SIGNIN_LINK") {
            if !link.starts_with("https://") && !link.starts_with("http://") {
                return Err(format!("SIGNIN_LINK must be a web address: {link}"));
            }
            config.signin_link = link;
        }
        if let Some(url) = set("RESEND_URL") {
            config.resend_url = url;
        }
        Ok(config)
    }

    /// Whether a request with this `Origin` header may connect.
    pub fn origin_allowed(&self, origin: Option<&str>) -> bool {
        match origin {
            None => true,
            Some(_) if self.allowed_origins.is_empty() => true,
            Some(origin) => {
                let origin = origin.trim_end_matches('/').to_ascii_lowercase();
                self.allowed_origins.contains(&origin)
            }
        }
    }

    /// The salt used when hashing visitor network prefixes (`events::hash_ip`).
    /// Uses `IP_HASH_SALT` when set, otherwise derives a stable hex salt from
    /// `STATS_TOKEN` (or `"default"`).
    pub fn ip_salt(&self) -> String {
        if let Some(salt) = &self.ip_hash_salt {
            return salt.clone();
        }
        let seed = format!(
            "rise-ip-salt:{}",
            self.stats_token.as_deref().unwrap_or("default")
        );
        let digest: [u8; 32] = Sha256::digest(seed.as_bytes()).into();
        protocol::history::hex(&digest)
    }
}

/// The origin a listed website has. A browser's `Origin` always begins with
/// how the page was fetched, so a bare name (`example.com`) would match no
/// browser at all and shut every one of them out, the game's own site too.
/// It can only mean the site at that name, which is `https://example.com`.
fn origin_named(listed: String) -> String {
    if listed.contains("://") {
        listed
    } else {
        format!("https://{listed}")
    }
}

fn number<T: std::str::FromStr>(
    get: &impl Fn(&str) -> Option<String>,
    name: &str,
) -> Result<Option<T>, String> {
    match get(name) {
        None => Ok(None),
        Some(text) => text
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} is not a valid number: {text}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(pairs: &[(&str, &str)]) -> Result<Config, String> {
        Config::from_lookup(|name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn unset_values_keep_their_defaults() {
        let config = from(&[("PORT", "9000")]).unwrap();
        assert_eq!(config.bind.port(), 9000);
        assert_eq!(config.tick_rate, 20);
        assert_eq!(config.max_connections_per_address, 64);
        let few = from(&[("MAX_CONNECTIONS_PER_ADDRESS", "4")]).unwrap();
        assert_eq!(few.max_connections_per_address, 4);
        assert_eq!(config.max_lobbies_per_address, 16);
        assert!(config.max_lobbies_per_address < config.max_matches);
        let few = from(&[("MAX_LOBBIES_PER_ADDRESS", "2")]).unwrap();
        assert_eq!(few.max_lobbies_per_address, 2);
        assert_eq!(config.reconnect_grace, Duration::from_secs(300));
    }

    #[test]
    fn usage_reports_are_kept_only_where_asked() {
        let plain = from(&[]).unwrap();
        assert_eq!(plain.database_url, None);
        assert_eq!(plain.stats_token, None);
        assert_eq!(plain.events_keep_days, 400);

        let set = from(&[
            (
                "DATABASE_URL",
                " postgres://rise:secret@db.internal:5432/rise ",
            ),
            ("STATS_TOKEN", "a-long-enough-password"),
            ("EVENTS_KEEP_DAYS", "0"),
        ])
        .unwrap();
        assert_eq!(
            set.database_url.as_deref(),
            Some("postgres://rise:secret@db.internal:5432/rise")
        );
        assert_eq!(set.stats_token.as_deref(), Some("a-long-enough-password"));
        assert_eq!(set.events_keep_days, 0);

        // Left empty is left unset; a password too short to be one is a mistake.
        let empty = from(&[("DATABASE_URL", ""), ("STATS_TOKEN", "  ")]).unwrap();
        assert_eq!((empty.database_url, empty.stats_token), (None, None));
        assert!(from(&[("STATS_TOKEN", "hunter2")]).is_err());
        assert!(from(&[("EVENTS_KEEP_DAYS", "a year")]).is_err());
    }

    #[test]
    fn sign_in_is_on_only_with_a_key_and_a_sender() {
        let plain = from(&[]).unwrap();
        assert_eq!((plain.resend_api_key, plain.signin_from), (None, None));
        assert_eq!(plain.signin_link, SIGNIN_LINK);
        assert_eq!(plain.resend_url, RESEND_URL);

        let set = from(&[
            ("RESEND_API_KEY", " re_123 "),
            ("SIGNIN_FROM", "Rise of Empires <signin@mail.example>"),
            ("SIGNIN_LINK", "https://play.example/signin/"),
        ])
        .unwrap();
        assert_eq!(set.resend_api_key.as_deref(), Some("re_123"));
        assert_eq!(
            set.signin_from.as_deref(),
            Some("Rise of Empires <signin@mail.example>")
        );
        assert_eq!(set.signin_link, "https://play.example/signin/");
        assert!(from(&[("SIGNIN_FROM", "nobody")]).is_err());
        assert!(from(&[("SIGNIN_LINK", "rise-of-empires.com/signin/")]).is_err());
    }

    #[test]
    fn cloudflare_s_account_and_token_are_read() {
        let plain = from(&[]).unwrap();
        assert_eq!(
            (plain.cloudflare_account_id, plain.cloudflare_api_token),
            (None, None)
        );
        assert_eq!(plain.cloudflare_api_url, CLOUDFLARE_API_URL);

        let set = from(&[
            (
                "CLOUDFLARE_ACCOUNT_ID",
                " 0123456789abcdef0123456789abcdef ",
            ),
            ("CLOUDFLARE_API_TOKEN", " cfat_secret "),
            ("CLOUDFLARE_API_URL", "http://127.0.0.1:9/"),
        ])
        .unwrap();
        assert_eq!(
            set.cloudflare_account_id.as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(set.cloudflare_api_token.as_deref(), Some("cfat_secret"));
        assert_eq!(set.cloudflare_api_url, "http://127.0.0.1:9");

        // One that can't be an id stops nothing here: `mail.rs` sends
        // nothing with it and says so.
        let odd = from(&[("CLOUDFLARE_ACCOUNT_ID", "abc/../def")]).unwrap();
        assert_eq!(odd.cloudflare_account_id.as_deref(), Some("abc/../def"));
        // Left empty is left unset.
        let empty = from(&[("CLOUDFLARE_ACCOUNT_ID", " "), ("CLOUDFLARE_API_TOKEN", "")]).unwrap();
        assert_eq!(
            (empty.cloudflare_account_id, empty.cloudflare_api_token),
            (None, None)
        );
    }

    #[test]
    fn only_cloudflare_is_answered_where_asked() {
        assert!(!from(&[]).unwrap().cloudflare_only);
        assert!(
            from(&[("CLOUDFLARE_ONLY", "true")])
                .unwrap()
                .cloudflare_only
        );
        assert!(from(&[("CLOUDFLARE_ONLY", " 1 ")]).unwrap().cloudflare_only);
        assert!(
            !from(&[("CLOUDFLARE_ONLY", "false")])
                .unwrap()
                .cloudflare_only
        );
        assert!(!from(&[("CLOUDFLARE_ONLY", "")]).unwrap().cloudflare_only);
        assert!(from(&[("CLOUDFLARE_ONLY", "maybe")]).is_err());
    }

    #[test]
    fn the_edges_secret_is_long_and_fits_in_a_header() {
        assert_eq!(from(&[]).unwrap().edge_secret, None);
        assert_eq!(from(&[("EDGE_SECRET", "  ")]).unwrap().edge_secret, None);
        let secret = "test-only-xxxxxxxxxxxxxxxxxxxxxxxx";
        let set = from(&[("EDGE_SECRET", &format!(" {secret} "))]).unwrap();
        assert_eq!(set.edge_secret.as_deref(), Some(secret));
        assert!(from(&[("EDGE_SECRET", "too-short")]).is_err());
        assert!(from(&[("EDGE_SECRET", "long enough but with spaces in it")]).is_err());
    }

    #[test]
    fn matches_go_on_for_as_long_as_the_host_waits() {
        let drain = |vars: &[(&str, &str)]| from(vars).unwrap().drain.as_secs();
        assert_eq!(drain(&[]), 0);
        assert_eq!(drain(&[("DRAIN_SECONDS", "90")]), 90);
        // What the host leaves, less what stopping takes.
        let host = "RAILWAY_DEPLOYMENT_DRAINING_SECONDS";
        assert_eq!(drain(&[(host, "600")]), 590);
        assert_eq!(drain(&[(host, "4")]), 0);
        // Ours says it where both are set, and the host's stops nothing.
        assert_eq!(drain(&[(host, "600"), ("DRAIN_SECONDS", "0")]), 0);
        assert_eq!(drain(&[(host, "ten minutes")]), 0);
        assert!(from(&[("DRAIN_SECONDS", "ten minutes")]).is_err());
    }

    #[test]
    fn a_typo_is_an_error() {
        assert!(from(&[("PORT", "eighty")]).is_err());
        assert!(from(&[("TICK_RATE", "0")]).is_err());
        assert!(from(&[("BIND", "localhost")]).is_err());
        assert!(from(&[("MAX_CONNECTIONS_PER_ADDRESS", "0")]).is_err());
        assert!(from(&[("MAX_LOBBIES_PER_ADDRESS", "0")]).is_err());
    }

    #[test]
    fn origins_are_checked_only_when_listed_and_sent() {
        let open = Config::default();
        assert!(open.origin_allowed(Some("https://anywhere.example")));

        let config = from(&[(
            "ALLOWED_ORIGINS",
            "https://Game.example/, http://localhost:8080",
        )])
        .unwrap();
        assert!(config.origin_allowed(Some("https://game.example")));
        assert!(config.origin_allowed(Some("http://localhost:8080")));
        assert!(!config.origin_allowed(Some("https://evil.example")));
        assert!(config.origin_allowed(None));
    }

    #[test]
    fn a_website_listed_by_name_alone_is_that_site_over_https() {
        let config = from(&[("ALLOWED_ORIGINS", "game.example, Play.example/")]).unwrap();
        assert_eq!(
            config.allowed_origins,
            ["https://game.example", "https://play.example"]
        );
        assert!(config.origin_allowed(Some("https://game.example")));
        // Not over plain HTTP, which would have to be asked for.
        assert!(!config.origin_allowed(Some("http://game.example")));
        // And never the bare name, which no browser sends.
        assert!(!config.origin_allowed(Some("game.example")));
        assert!(!config.origin_allowed(Some("https://evil.example")));
    }

    #[test]
    fn stats_admin_and_exclusion_settings_are_read() {
        let plain = from(&[]).unwrap();
        assert_eq!(plain.stats_admin_dir, None);
        assert_eq!(plain.ip_hash_salt, None);
        assert!(plain.stats_exclude_emails.is_empty());
        assert!(plain.stats_exclude_installs.is_empty());
        assert!(plain.stats_exclude_ips.is_empty());
        assert_eq!(plain.ip_salt().len(), 64);

        let with_token = from(&[("STATS_TOKEN", "a-long-enough-password")]).unwrap();
        assert_eq!(with_token.ip_salt().len(), 64);
        assert_ne!(with_token.ip_salt(), plain.ip_salt());

        let set = from(&[
            ("STATS_ADMIN_DIR", " /srv/admin/dist "),
            ("IP_HASH_SALT", " custom-salt-value "),
            (
                "STATS_EXCLUDE_EMAILS",
                " Dev@Example.COM, , qa@example.com ",
            ),
            ("STATS_EXCLUDE_INSTALLS", " AABBCC , 001122, "),
            (
                "STATS_EXCLUDE_IPS",
                " 203.0.113.7, 2001:db8:1:2::1 , deadbeef ",
            ),
        ])
        .unwrap();
        assert_eq!(set.stats_admin_dir.as_deref(), Some("/srv/admin/dist"));
        assert_eq!(set.ip_hash_salt.as_deref(), Some("custom-salt-value"));
        assert_eq!(set.ip_salt(), "custom-salt-value");
        assert_eq!(
            set.stats_exclude_emails,
            ["dev@example.com", "qa@example.com"]
        );
        assert_eq!(set.stats_exclude_installs, ["aabbcc", "001122"]);
        assert_eq!(
            set.stats_exclude_ips,
            ["203.0.113.7", "2001:db8:1:2::1", "deadbeef"]
        );

        let empty = from(&[
            ("STATS_ADMIN_DIR", "   "),
            ("IP_HASH_SALT", ""),
            ("STATS_EXCLUDE_EMAILS", " , "),
            ("STATS_EXCLUDE_INSTALLS", ""),
            ("STATS_EXCLUDE_IPS", "  "),
        ])
        .unwrap();
        assert_eq!(empty.stats_admin_dir, None);
        assert_eq!(empty.ip_hash_salt, None);
        assert!(empty.stats_exclude_emails.is_empty());
        assert!(empty.stats_exclude_installs.is_empty());
        assert!(empty.stats_exclude_ips.is_empty());
    }
}
