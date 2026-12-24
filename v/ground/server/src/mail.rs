//! Sign-in emails, handed to an email service over HTTPS: one request an
//! email, on a thread of its own, and never a second try. (Railway lets a
//! service send mail over SMTP only on its paid plans, and recommends an
//! email service's API.)
//!
//! Cloudflare Email Service sends them ([`Provider::Cloudflare`]) where the
//! server has a Cloudflare account's id and a token of it. Resend, which
//! sent them before, still does where only its key is set
//! ([`Provider::of`]), so a server moves from one to the other by its
//! settings alone, and back.
//!
//! An email carries a code, and for signing in a link to the website's
//! page with the code after the `#`, which a browser never sends to a
//! server. Nothing here logs an address or a code.
//!
//! An email the service turns away is logged with the service's own reason
//! ([`refusal`]): a bare status says nothing of which setting is wrong.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use crate::config::Config;

/// What a code is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    SignIn,
    /// Changing a signed-in account's address: the code that goes to the
    /// new one.
    Change,
    /// Changing a signed-in account's address: the code that goes to its
    /// current one, so that a copy's key alone can never move an account.
    Confirm,
    /// Deleting a signed-in account.
    Delete,
}

impl Purpose {
    pub const ALL: [Purpose; 4] = [
        Purpose::SignIn,
        Purpose::Change,
        Purpose::Confirm,
        Purpose::Delete,
    ];

    /// As the database keeps it.
    pub fn label(self) -> &'static str {
        match self {
            Purpose::SignIn => "signin",
            Purpose::Change => "change",
            Purpose::Confirm => "confirm",
            Purpose::Delete => "delete",
        }
    }
}

/// An email ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
}

/// Who the emails are handed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// Cloudflare Email Service's REST API.
    Cloudflare,
    /// Resend's API.
    Resend,
}

/// The Cloudflare account's id, if the server's settings have one that can
/// be one: letters and digits only, since it becomes part of the address an
/// email is handed over at.
pub fn account_id(config: &Config) -> Option<&str> {
    config
        .cloudflare_account_id
        .as_deref()
        .filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

impl Provider {
    /// Who sends for a server with these settings: Cloudflare where it has
    /// both the account's id and a token, else Resend where it has its key,
    /// else nobody.
    pub fn of(config: &Config) -> Option<Provider> {
        if account_id(config).is_some() && config.cloudflare_api_token.is_some() {
            Some(Provider::Cloudflare)
        } else if config.resend_api_key.is_some() {
            Some(Provider::Resend)
        } else {
            None
        }
    }

    /// Its name, as the logs give it.
    pub fn name(self) -> &'static str {
        match self {
            Provider::Cloudflare => "Cloudflare",
            Provider::Resend => "Resend",
        }
    }

    /// As `/healthz` gives it.
    pub fn label(self) -> &'static str {
        match self {
            Provider::Cloudflare => "cloudflare",
            Provider::Resend => "resend",
        }
    }

    /// The reason in a refusal's JSON, as a short label and what it says.
    /// Resend gives a `name` and a `message`; Cloudflare a list of `errors`,
    /// each a numbered `code` with a `message`.
    fn reason(self, said: &serde_json::Value) -> (Option<String>, Option<String>) {
        let text = |value: Option<&serde_json::Value>| {
            value.and_then(|value| value.as_str()).map(str::to_owned)
        };
        match self {
            Provider::Resend => (text(said.get("name")), text(said.get("message"))),
            Provider::Cloudflare => {
                let first = said.get("errors").and_then(|errors| errors.get(0));
                let code = first
                    .and_then(|error| error.get("code"))
                    .and_then(|code| code.as_u64())
                    .map(|code| code.to_string());
                (code, text(first.and_then(|error| error.get("message"))))
            }
        }
    }

    /// Which setting to look at after a refusal with `status`, and, from
    /// Cloudflare, its numbered `code`.
    fn look_at(self, status: u16, code: Option<u64>) -> &'static str {
        match self {
            Provider::Resend => match status {
                401 => " Check RESEND_API_KEY: Resend does not take it.",
                403 => {
                    " Check that SIGNIN_FROM's domain is one Resend has verified, and that \
                     RESEND_API_KEY is active and may send from it."
                }
                422 => " Check SIGNIN_FROM: Resend did not take the email as it was written.",
                429 => " Resend's limit was reached: its plan's emails a day or a month, or its requests a second.",
                500..=599 => " The trouble is at Resend.",
                _ => "",
            },
            // Cloudflare's codes, as its Email Service's REST API lists
            // them, then its statuses for an answer with no code in it.
            Provider::Cloudflare => match (code, status) {
                (Some(10101 | 10103), _) | (None, 401) => {
                    " Check CLOUDFLARE_API_TOKEN: Cloudflare does not take it."
                }
                (Some(10102), _) => {
                    " Check that CLOUDFLARE_API_TOKEN has the Email Sending Write permission, \
                     for the account in CLOUDFLARE_ACCOUNT_ID."
                }
                (Some(10105), _) => {
                    " The Cloudflare account may not send email: look at Email Service in its dashboard."
                }
                (Some(10203), _) => {
                    " Sending is switched off at Cloudflare, for the account or for the domain."
                }
                (Some(10204), _) => {
                    " Check that SIGNIN_FROM's domain is onboarded to Email Sending at Cloudflare: \
                     a subdomain is a domain of its own there."
                }
                (Some(10205), _) => {
                    " Cloudflare has stopped sending to that address, which bounced or complained \
                     before (its suppression list)."
                }
                (Some(10206), _) => {
                    " The domain's setup at Cloudflare is not finished: nothing was sent."
                }
                (Some(10207), _) => " The Cloudflare account is suspended from sending.",
                (Some(10208), _) => {
                    " The Cloudflare account's plan sends only to its own verified addresses: \
                     sending to players takes the Workers Paid plan."
                }
                (Some(10004), _) | (None, 429) => {
                    " Cloudflare's limit was reached: the account's emails a day, or its rate."
                }
                (Some(10000), _) | (None, 404) => " Check CLOUDFLARE_ACCOUNT_ID.",
                (Some(10001 | 10202), _) => {
                    " Check SIGNIN_FROM: Cloudflare did not take the email as it was written."
                }
                (_, 403) => {
                    " Check that CLOUDFLARE_API_TOKEN may send email for the account in \
                     CLOUDFLARE_ACCOUNT_ID, and that SIGNIN_FROM's domain is onboarded to Email \
                     Sending."
                }
                (_, 500..=599) => " The trouble is at Cloudflare.",
                _ => "",
            },
        }
    }
}

/// What a server with these settings says of sign-in as it starts: who
/// sends the emails and from which domain, or which setting is missing.
/// `Err` is a line worth a warning: something set that does nothing as it
/// is. No line has a key, a token or the account's id in it.
pub fn at_start(config: &Config) -> Vec<Result<String, String>> {
    let mut lines = Vec::new();
    match (&config.cloudflare_account_id, &config.cloudflare_api_token) {
        // The value is not shown: it may be the token, pasted here.
        (Some(_), _) if account_id(config).is_none() => lines.push(Err(
            "CLOUDFLARE_ACCOUNT_ID is not an account's id (letters and digits only): Cloudflare \
             sends no email"
                .to_owned(),
        )),
        (Some(_), None) => lines.push(Err(
            "CLOUDFLARE_ACCOUNT_ID is set without CLOUDFLARE_API_TOKEN: Cloudflare sends no email"
                .to_owned(),
        )),
        (None, Some(_)) => lines.push(Err(
            "CLOUDFLARE_API_TOKEN is set without CLOUDFLARE_ACCOUNT_ID: Cloudflare sends no email"
                .to_owned(),
        )),
        _ => {}
    }
    lines.push(match (Provider::of(config), &config.signin_from) {
        (Some(by), Some(from)) if config.database_url.is_some() => Ok(format!(
            "players can sign in by email, sent from {} through {}",
            sender_domain(from),
            by.name()
        )),
        (Some(by), Some(_)) => Err(format!(
            "{} is set up to send email without DATABASE_URL: no sign-in",
            by.name()
        )),
        (Some(by), None) => Err(format!(
            "{} is set up to send email without SIGNIN_FROM: no sign-in",
            by.name()
        )),
        (None, _) => Ok(
            "nothing is set up to send email (CLOUDFLARE_ACCOUNT_ID with CLOUDFLARE_API_TOKEN): \
             players can't sign in"
                .to_owned(),
        ),
    });
    lines
}

/// As much of an answer from the email service as is read: enough for the
/// reason it gives.
const MOST_ANSWER_BYTES: u64 = 4096;
/// As much of that reason as is logged.
const MOST_REASON_CHARS: usize = 300;

/// The name and the address in `from` (`Name <address>`, or an address
/// alone). It is the server's own setting, not anyone's address.
pub fn sender(from: &str) -> (Option<&str>, &str) {
    match from.rsplit_once('<') {
        Some((name, rest)) => {
            let address = rest.split('>').next().unwrap_or(rest).trim();
            let name = name.trim().trim_matches('"').trim();
            ((!name.is_empty()).then_some(name), address)
        }
        None => (None, from.trim()),
    }
}

/// The domain sign-in emails are sent from: what follows the `@` in
/// `from`'s address.
pub fn sender_domain(from: &str) -> &str {
    let (_, address) = sender(from);
    address
        .rsplit_once('@')
        .map_or(address, |(_, domain)| domain)
        .trim()
}

/// `text` with anything that reads as an email address taken out. One of
/// Resend's reasons quotes the address its account belongs to.
fn without_addresses(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_alphanumeric() || ".-".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        // An address starts where a run of its letters reaches an `@` with
        // more of them after it.
        let run = chars[at..].iter().take_while(|c| local(**c)).count();
        let after = at + run;
        if run > 0 && chars.get(after) == Some(&'@') {
            let rest = chars[after + 1..]
                .iter()
                .take_while(|c| domain(**c))
                .count();
            if rest > 0 {
                out.push_str("(an address)");
                at = after + 1 + rest;
                continue;
            }
        }
        // Not one: keep the run, or the one character that is no part of
        // an address.
        let keep = run.max(1);
        out.extend(&chars[at..at + keep]);
        at += keep;
    }
    out
}

/// What to log when `by` turns an email away with `status` and `answer`:
/// the reason it gives (from its JSON, [`Provider::reason`], or else the
/// start of whatever it said), the domain the email was sent from, and
/// which setting to look at. No address is in it.
pub fn refusal(by: Provider, status: u16, answer: &str, from_domain: &str) -> String {
    let said: Option<serde_json::Value> = serde_json::from_str(answer).ok();
    let (name, message) = match said.as_ref().map(|said| by.reason(said)) {
        None | Some((None, None)) => (None, Some(answer.to_owned())),
        Some(named) => named,
    };
    // Cloudflare's label is its numbered code.
    let code = name.as_ref().and_then(|name| name.parse::<u64>().ok());
    let message = message
        .map(|message| {
            let one_line: String = message
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            let clipped: String = without_addresses(one_line.trim())
                .chars()
                .take(MOST_REASON_CHARS)
                .collect();
            clipped
        })
        .filter(|message| !message.is_empty());

    let mut line = format!("{} answered {status}", by.name());
    if let Some(name) = name {
        line.push_str(&format!(" ({})", without_addresses(&name)));
    }
    // The reason is quoted as it was given, with its own full stop if any.
    match message {
        Some(message) => line.push_str(&format!(": \"{message}\"")),
        None => line.push_str(" and gave no reason."),
    }
    line.push_str(&format!(" The email was from {from_domain}."));
    line.push_str(by.look_at(status, code));
    line
}

/// What is wrong with an email Cloudflare answered 200 for, if it says it
/// went nowhere: Cloudflare tries the recipient's server while it answers,
/// and lists who the email reached, who it is still on its way to and who
/// turned it away for good. An answer that can't be read is taken as sent.
fn not_sent(answer: &str) -> Option<&'static str> {
    let said: serde_json::Value = serde_json::from_str(answer).ok()?;
    if said.get("success").and_then(|success| success.as_bool()) == Some(false) {
        return Some("Cloudflare answered that the email was not sent.");
    }
    let result = said.get("result")?;
    let any = |list: &str| {
        result
            .get(list)
            .and_then(|list| list.as_array())
            .is_some_and(|list| !list.is_empty())
    };
    if any("delivered") || any("queued") {
        return None;
    }
    if any("permanent_bounces") {
        return Some(
            "Cloudflare took the email, and the address turned it away for good (a permanent \
             bounce): there is no such mailbox, or it takes no mail.",
        );
    }
    if any("suppressed_recipients") {
        return Some(
            "Cloudflare took the email and sent it to nobody: the address is on its suppression \
             list, having bounced or complained before.",
        );
    }
    None
}

/// Sends sign-in emails.
pub struct Mailer {
    agent: ureq::Agent,
    by: Provider,
    /// Where an email is handed over.
    url: String,
    /// The service's key or token.
    key: String,
    from: String,
    link: String,
}

impl Mailer {
    /// A mailer, where the server has what sending needs.
    pub fn new(config: &Config) -> Option<Self> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent(concat!("rise-server/", env!("CARGO_PKG_VERSION")))
            // An email turned away is read for its reason (`post`), which
            // an error made of the status alone would throw away.
            .http_status_as_error(false)
            .build()
            .into();
        let by = Provider::of(config)?;
        let (url, key) = match by {
            Provider::Cloudflare => (
                format!(
                    "{}/accounts/{}/email/sending/send",
                    config.cloudflare_api_url,
                    account_id(config)?
                ),
                config.cloudflare_api_token.clone()?,
            ),
            Provider::Resend => (config.resend_url.clone(), config.resend_api_key.clone()?),
        };
        Some(Self {
            agent,
            by,
            url,
            key,
            from: config.signin_from.clone()?,
            link: config.signin_link.clone(),
        })
    }

    /// Who the emails are handed to.
    pub fn provider(&self) -> Provider {
        self.by
    }

    /// The email that carries `code` for `purpose` to `to`.
    pub fn email(&self, to: &str, code: &str, purpose: Purpose) -> Email {
        let spaced = format!(
            "{} {}",
            &code[..3.min(code.len())],
            &code[3.min(code.len())..]
        );
        let link = format!("{}#{code}", self.link);
        let (subject, what, after) = match purpose {
            Purpose::SignIn => (
                format!("{spaced} is your Rise of Empires sign-in code"),
                "Your code to sign in to Rise of Empires is",
                Some(link),
            ),
            Purpose::Change => (
                format!("{spaced} is your code to change your Rise of Empires address"),
                "Your code to make this the address of your Rise of Empires account is",
                None,
            ),
            Purpose::Confirm => (
                format!("{spaced} is your code to move your Rise of Empires account"),
                "Someone asked to move your Rise of Empires account from this address to \
                 another. If it was you, your code to confirm it is",
                None,
            ),
            Purpose::Delete => (
                format!("{spaced} is your code to delete your Rise of Empires account"),
                "Your code to delete your Rise of Empires account, and the history it holds, is",
                None,
            ),
        };
        let ignore = match purpose {
            Purpose::Delete => {
                "If you didn't ask for this, ignore this email: your account stays as it is."
            }
            Purpose::Confirm => {
                "If you didn't ask for this, ignore this email: your account stays at this address."
            }
            _ => "If you didn't ask for this, ignore this email: nothing happens without the code.",
        };
        let mut text = format!("{what}\n\n    {code}\n\nType it into the game");
        let mut html = format!(
            "<p>{what}</p><p style=\"font-size:28px;letter-spacing:6px;font-weight:bold\">{code}</p><p>Type it into the game"
        );
        match &after {
            Some(link) => {
                text.push_str(&format!(
                    ", or open this link in the browser you play in:\n{link}\n"
                ));
                html.push_str(&format!(
                    ", or open <a href=\"{link}\">this link</a> in the browser you play in.</p>"
                ));
            }
            None => {
                text.push_str(".\n");
                html.push_str(".</p>");
            }
        }
        text.push_str(&format!("\nThe code works for ten minutes. {ignore}\n"));
        html.push_str(&format!("<p>The code works for ten minutes. {ignore}</p>"));
        Email {
            to: to.to_owned(),
            subject,
            text,
            html,
        }
    }

    /// Hand `email` to the email service, once: an email that fails is not
    /// tried again here (its code is spoiled, and the player asks for
    /// another). `once` names the email for Resend, which then sends it
    /// once whatever happens to the request on its way; Cloudflare's API
    /// takes no such name.
    pub async fn send(self: &Arc<Self>, email: Email, once: String) -> Result<(), String> {
        let mailer = self.clone();
        tokio::task::spawn_blocking(move || mailer.post(&email, &once))
            .await
            .map_err(|err| err.to_string())?
    }

    /// The request's body, as the service reads it.
    fn body(&self, email: &Email) -> serde_json::Value {
        let from = match self.by {
            // Cloudflare takes a name and an address apart, never as
            // `Name <address>`.
            Provider::Cloudflare => match sender(&self.from) {
                (Some(name), address) => serde_json::json!({ "address": address, "name": name }),
                (None, address) => serde_json::json!(address),
            },
            Provider::Resend => serde_json::json!(self.from),
        };
        serde_json::json!({
            "from": from,
            "to": [email.to],
            "subject": email.subject,
            "text": email.text,
            "html": email.html,
        })
    }

    fn post(&self, email: &Email, once: &str) -> Result<(), String> {
        let body = self.body(email).to_string();
        let mut request = self
            .agent
            .post(&self.url)
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json");
        if self.by == Provider::Resend {
            request = request.header("Idempotency-Key", once);
        }
        let mut response = request
            .send(body.as_str())
            // Says what went wrong (a refused connection, a wait that ran
            // out), never to whom.
            .map_err(|err| format!("{} could not be reached: {err}", self.by.name()))?;
        let status = response.status().as_u16();
        let mut answer = Vec::new();
        let _ = response
            .body_mut()
            .as_reader()
            .take(MOST_ANSWER_BYTES)
            .read_to_end(&mut answer);
        let answer = String::from_utf8_lossy(&answer);
        if (200..300).contains(&status) {
            return match self.by {
                Provider::Cloudflare => not_sent(&answer).map_or(Ok(()), |why| {
                    Err(format!(
                        "{why} The email was from {}.",
                        sender_domain(&self.from)
                    ))
                }),
                Provider::Resend => Ok(()),
            };
        }
        Err(refusal(self.by, status, &answer, sender_domain(&self.from)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: &str = "Rise <signin@mail.example>";

    /// A server's settings with Cloudflare's account and token.
    fn with_cloudflare() -> Config {
        Config {
            cloudflare_account_id: Some("acct123".to_owned()),
            cloudflare_api_token: Some("cf_test".to_owned()),
            signin_from: Some(FROM.to_owned()),
            ..Config::default()
        }
    }

    /// A server's settings with Resend's key alone.
    fn with_resend() -> Config {
        Config {
            resend_api_key: Some("re_test".to_owned()),
            signin_from: Some(FROM.to_owned()),
            ..Config::default()
        }
    }

    fn mailer() -> Mailer {
        Mailer::new(&with_cloudflare()).unwrap()
    }

    #[test]
    fn there_is_no_mailer_without_a_sender_and_an_address_to_send_from() {
        assert!(Mailer::new(&Config::default()).is_none());
        // A sender and no address to send from.
        for config in [with_cloudflare(), with_resend()] {
            assert!(Mailer::new(&Config {
                signin_from: None,
                ..config
            })
            .is_none());
        }
        // An address and nobody to send.
        assert!(Mailer::new(&Config {
            signin_from: Some(FROM.to_owned()),
            ..Config::default()
        })
        .is_none());
    }

    #[test]
    fn cloudflare_sends_where_it_is_set_up_and_resend_where_only_it_is() {
        assert_eq!(Provider::of(&Config::default()), None);
        assert_eq!(Provider::of(&with_resend()), Some(Provider::Resend));
        assert_eq!(Provider::of(&with_cloudflare()), Some(Provider::Cloudflare));
        // Both set up: Cloudflare.
        let both = Config {
            resend_api_key: Some("re_test".to_owned()),
            ..with_cloudflare()
        };
        assert_eq!(Provider::of(&both), Some(Provider::Cloudflare));
        assert_eq!(Mailer::new(&both).unwrap().provider(), Provider::Cloudflare);
        // Half of Cloudflare's pair is not Cloudflare: Resend if it is
        // there, else nobody.
        for half in [
            Config {
                cloudflare_api_token: None,
                ..with_cloudflare()
            },
            Config {
                cloudflare_account_id: None,
                ..with_cloudflare()
            },
        ] {
            assert_eq!(Provider::of(&half), None);
            let with_key = Config {
                resend_api_key: Some("re_test".to_owned()),
                ..half
            };
            assert_eq!(Provider::of(&with_key), Some(Provider::Resend));
        }
    }

    #[test]
    fn a_server_says_at_start_who_sends_and_what_is_missing() {
        let kept = |config: Config| Config {
            database_url: Some("postgres://example".to_owned()),
            ..config
        };
        // All there: one line, naming the domain and the sender.
        assert_eq!(
            at_start(&kept(with_cloudflare())),
            [Ok(
                "players can sign in by email, sent from mail.example through Cloudflare"
                    .to_owned()
            )]
        );
        assert_eq!(
            at_start(&kept(with_resend())),
            [Ok(
                "players can sign in by email, sent from mail.example through Resend".to_owned()
            )]
        );
        // Nothing set is no warning.
        let lines = at_start(&Config::default());
        assert!(matches!(&lines[..], [Ok(line)] if line.contains("can't sign in")));

        // Something set that does nothing is one.
        let lines = at_start(&with_cloudflare());
        assert!(matches!(&lines[..], [Err(line)] if line.contains("without DATABASE_URL")));
        let lines = at_start(&kept(Config {
            signin_from: None,
            ..with_resend()
        }));
        assert!(matches!(&lines[..], [Err(line)] if line.contains("without SIGNIN_FROM")));

        // Half of Cloudflare's pair, with Resend's key: said, and Resend
        // goes on sending.
        let lines = at_start(&kept(Config {
            cloudflare_api_token: None,
            resend_api_key: Some("re_test".to_owned()),
            ..with_cloudflare()
        }));
        assert!(
            matches!(&lines[..], [Err(half), Ok(line)]
                if half.contains("without CLOUDFLARE_API_TOKEN") && line.ends_with("through Resend")),
            "{lines:?}"
        );
        let lines = at_start(&kept(Config {
            cloudflare_account_id: None,
            ..with_cloudflare()
        }));
        assert!(
            matches!(&lines[..], [Err(half), Ok(line)]
                if half.contains("without CLOUDFLARE_ACCOUNT_ID") && line.contains("can't sign in")),
            "{lines:?}"
        );

        // An id that can't be one: said, without showing it, and Cloudflare
        // sends nothing.
        let odd = kept(Config {
            cloudflare_account_id: Some("cf_test/../x".to_owned()),
            ..with_cloudflare()
        });
        assert_eq!(account_id(&odd), None);
        assert_eq!(Provider::of(&odd), None);
        assert!(Mailer::new(&odd).is_none());
        let lines = at_start(&odd);
        assert!(
            matches!(&lines[..], [Err(id), Ok(line)]
                if id.contains("CLOUDFLARE_ACCOUNT_ID is not an account's id")
                    && line.contains("can't sign in")),
            "{lines:?}"
        );

        // Never a secret, nor the account.
        for config in [
            with_cloudflare(),
            with_resend(),
            kept(with_cloudflare()),
            odd,
        ] {
            for line in at_start(&config) {
                let line = line.unwrap_or_else(|line| line);
                for secret in ["cf_test", "re_test", "acct123", "postgres://"] {
                    assert!(!line.contains(secret), "{line}");
                }
            }
        }
    }

    #[test]
    fn a_sign_in_email_has_the_code_and_the_link_with_it_after_the_hash() {
        let email = mailer().email("ada@example.com", "042917", Purpose::SignIn);
        assert_eq!(email.to, "ada@example.com");
        assert!(email.subject.starts_with("042 917"), "{}", email.subject);
        assert!(email.text.contains("    042917"));
        assert!(email
            .text
            .contains("https://rise-of-empires.com/signin/#042917"));
        assert!(email
            .html
            .contains("href=\"https://rise-of-empires.com/signin/#042917\""));
    }

    /// An answer over HTTP with `status` and `body`.
    fn said(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// Something that takes one request, answers it with `answer`, and
    /// hands back the request it took.
    fn answering(answer: String) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (took, taken) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // The whole request, so the answer is not written over it.
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = stream.read(&mut buffer).unwrap_or(0);
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request);
                let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let length = head
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())?
                        })
                        .unwrap_or(0);
                    body.len() >= length
                });
                if whole || read == 0 {
                    break;
                }
            }
            let _ = took.send(String::from_utf8_lossy(&request).into_owned());
            let _ = stream.write_all(answer.as_bytes());
        });
        (format!("http://{addr}"), taken)
    }

    /// A mailer that hands its emails to Cloudflare's API at `url`.
    fn cloudflare_at(url: String) -> Mailer {
        Mailer::new(&Config {
            cloudflare_api_url: url,
            ..with_cloudflare()
        })
        .unwrap()
    }

    /// A mailer that hands its emails to Resend at `url`.
    fn resend_at(url: String) -> Mailer {
        Mailer::new(&Config {
            resend_url: format!("{url}/emails"),
            ..with_resend()
        })
        .unwrap()
    }

    /// The head of a request (lower case) and the JSON of its body.
    fn read(request: &str) -> (String, serde_json::Value) {
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        (
            head.to_ascii_lowercase(),
            serde_json::from_str(body).unwrap(),
        )
    }

    const CLOUDFLARE_SENT: &str = "{\"success\":true,\"errors\":[],\"messages\":[],\"result\":{\"message_id\":\"<1@mail.example>\",\"delivered\":[],\"queued\":[\"ada@example.com\"],\"permanent_bounces\":[],\"suppressed_recipients\":[]}}";

    #[test]
    fn an_email_is_handed_to_cloudflare_as_its_api_takes_one() {
        let email = mailer().email("ada@example.com", "042917", Purpose::SignIn);
        let (url, taken) = answering(said("200 OK", CLOUDFLARE_SENT));
        assert_eq!(cloudflare_at(url).post(&email, "once"), Ok(()));

        let (head, body) = read(&taken.recv().unwrap());
        assert!(
            head.starts_with("post /accounts/acct123/email/sending/send http/1.1"),
            "{head}"
        );
        assert!(head.contains("authorization: bearer cf_test"), "{head}");
        assert!(head.contains("content-type: application/json"), "{head}");
        // Cloudflare's API takes no name for an email to send it once by.
        assert!(!head.contains("idempotency"), "{head}");
        // The name and the address apart, and the recipients as a list.
        assert_eq!(
            body["from"],
            serde_json::json!({ "address": "signin@mail.example", "name": "Rise" })
        );
        assert_eq!(body["to"], serde_json::json!(["ada@example.com"]));
        assert_eq!(body["subject"], email.subject);
        assert_eq!(body["text"], email.text);
        assert_eq!(body["html"], email.html);

        // An address alone is sent as it is.
        let bare = Mailer::new(&Config {
            signin_from: Some("signin@mail.example".to_owned()),
            ..with_cloudflare()
        })
        .unwrap();
        assert_eq!(bare.body(&email)["from"], "signin@mail.example");
    }

    #[test]
    fn an_email_is_handed_to_resend_as_before() {
        let email = mailer().email("ada@example.com", "042917", Purpose::SignIn);
        let (url, taken) = answering(said("200 OK", r#"{"id":"1"}"#));
        assert_eq!(resend_at(url).post(&email, "rise-code-7"), Ok(()));

        let (head, body) = read(&taken.recv().unwrap());
        assert!(head.starts_with("post /emails http/1.1"), "{head}");
        assert!(head.contains("authorization: bearer re_test"), "{head}");
        assert!(head.contains("idempotency-key: rise-code-7"), "{head}");
        assert_eq!(body["from"], FROM);
        assert_eq!(body["to"], serde_json::json!(["ada@example.com"]));
        assert_eq!(body["text"], email.text);
    }

    const CLOUDFLARE_REFUSED: &str = "{\"success\":false,\"errors\":[{\"code\":10204,\"message\":\"email.sending.error.email.sender_not_configured\"}],\"messages\":[],\"result\":null}";
    const CLOUDFLARE_BOUNCED: &str = "{\"success\":true,\"errors\":[],\"messages\":[],\"result\":{\"message_id\":\"<2@mail.example>\",\"delivered\":[],\"queued\":[],\"permanent_bounces\":[\"ada@example.com\"],\"suppressed_recipients\":[]}}";
    const RESEND_REFUSED: &str = "{\"statusCode\":403,\"name\":\"validation_error\",\"message\":\"The mail.example domain is not verified.\"}";

    #[test]
    fn an_email_turned_away_says_why() {
        let email = mailer().email("ada@example.com", "042917", Purpose::SignIn);

        let (url, _taken) = answering(said("403 Forbidden", CLOUDFLARE_REFUSED));
        let why = cloudflare_at(url).post(&email, "once").unwrap_err();
        assert!(
            why.starts_with(
                "Cloudflare answered 403 (10204): \"email.sending.error.email.sender_not_configured\""
            ),
            "{why}"
        );
        assert!(why.contains("The email was from mail.example."), "{why}");
        assert!(why.contains("onboarded to Email Sending"), "{why}");
        // Not to whom, nor the code.
        assert!(!why.contains("ada"), "{why}");
        assert!(!why.contains("042917"), "{why}");

        let (url, _taken) = answering(said("403 Forbidden", RESEND_REFUSED));
        let why = resend_at(url).post(&email, "once").unwrap_err();
        assert!(
            why.starts_with(
                "Resend answered 403 (validation_error): \"The mail.example domain is not verified.\""
            ),
            "{why}"
        );
        assert!(why.contains("The email was from mail.example."), "{why}");
        assert!(!why.contains("ada"), "{why}");
        assert!(!why.contains("042917"), "{why}");

        // Nothing there at all.
        let nowhere = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        let why = cloudflare_at(nowhere.clone())
            .post(&email, "once")
            .unwrap_err();
        assert!(
            why.starts_with("Cloudflare could not be reached: "),
            "{why}"
        );
        assert!(!why.contains("ada"), "{why}");
        let why = resend_at(nowhere).post(&email, "once").unwrap_err();
        assert!(why.starts_with("Resend could not be reached: "), "{why}");
    }

    #[test]
    fn an_email_cloudflare_took_and_sent_nowhere_is_not_sent() {
        let email = mailer().email("ada@example.com", "042917", Purpose::SignIn);
        let (url, _taken) = answering(said("200 OK", CLOUDFLARE_BOUNCED));
        let why = cloudflare_at(url).post(&email, "once").unwrap_err();
        assert!(why.contains("a permanent bounce"), "{why}");
        assert!(why.ends_with("The email was from mail.example."), "{why}");
        assert!(!why.contains("ada"), "{why}");

        let result = |lists: &str| format!(r#"{{"success":true,"result":{{{lists}}}}}"#);
        // Reached, or on its way.
        for sent in [
            r#""delivered":["a@b.example"],"queued":[],"permanent_bounces":[]"#,
            r#""delivered":[],"queued":["a@b.example"],"permanent_bounces":[]"#,
        ] {
            assert_eq!(not_sent(&result(sent)), None, "{sent}");
        }
        // Turned away for good, or never tried.
        let bounced = not_sent(&result(
            r#""delivered":[],"queued":[],"permanent_bounces":["a@b.example"]"#,
        ));
        assert!(bounced.is_some_and(|why| why.contains("permanent bounce")));
        let suppressed = not_sent(&result(
            r#""delivered":[],"queued":[],"suppressed_recipients":["a@b.example"]"#,
        ));
        assert!(suppressed.is_some_and(|why| why.contains("suppression list")));
        assert!(not_sent(r#"{"success":false,"errors":[],"result":null}"#).is_some());
        // An answer that says nothing either way is taken as sent.
        for unclear in ["", "ok", "{}", r#"{"success":true}"#, &result("")] {
            assert_eq!(not_sent(unclear), None, "{unclear}");
        }
        // Nothing of what went wrong names anyone.
        for why in [bounced, suppressed].into_iter().flatten() {
            assert!(!why.contains('@'), "{why}");
        }
    }

    #[test]
    fn the_sender_s_name_address_and_domain_are_told_apart() {
        assert_eq!(
            sender("Rise of Empires <signin@mail.example.com>"),
            (Some("Rise of Empires"), "signin@mail.example.com")
        );
        assert_eq!(
            sender(" \"Rise RTS\" < a@b.example > "),
            (Some("Rise RTS"), "a@b.example")
        );
        assert_eq!(sender(" signin@example.com "), (None, "signin@example.com"));
        assert_eq!(sender("<signin@example.com>"), (None, "signin@example.com"));

        assert_eq!(
            sender_domain("Rise <signin@mail.example.com>"),
            "mail.example.com"
        );
        assert_eq!(sender_domain("signin@example.com"), "example.com");
        assert_eq!(sender_domain(" Rise RTS <a@b.example> "), "b.example");
    }

    #[test]
    fn a_refusal_gives_cloudflare_s_reason_and_what_to_look_at() {
        let said = |code: u32, message: &str| {
            format!(
                r#"{{"success":false,"errors":[{{"code":{code},"message":"{message}"}}],"messages":[],"result":null}}"#
            )
        };
        let line = |status: u16, code: u32, message: &str| {
            refusal(
                Provider::Cloudflare,
                status,
                &said(code, message),
                "example.com",
            )
        };

        // A sender whose domain Cloudflare does not send for.
        let unknown = line(
            403,
            10204,
            "email.sending.error.email.sender_not_configured",
        );
        assert!(
            unknown.starts_with("Cloudflare answered 403 (10204): \"email.sending.error.email.sender_not_configured\" The email was from example.com."),
            "{unknown}"
        );
        assert!(unknown.contains("SIGNIN_FROM"), "{unknown}");
        assert!(!unknown.contains("CLOUDFLARE_API_TOKEN"), "{unknown}");

        // Each code names its own setting.
        for (status, code, look_at) in [
            (401, 10101, "Check CLOUDFLARE_API_TOKEN"),
            (401, 10103, "Check CLOUDFLARE_API_TOKEN"),
            (403, 10102, "Email Sending Write"),
            (403, 10105, "may not send email"),
            (403, 10203, "switched off"),
            (400, 10205, "suppression list"),
            (409, 10206, "not finished"),
            (403, 10207, "suspended"),
            (403, 10208, "Workers Paid"),
            (429, 10004, "limit was reached"),
            (404, 10000, "Check CLOUDFLARE_ACCOUNT_ID"),
            (400, 10001, "Check SIGNIN_FROM"),
            (400, 10202, "Check SIGNIN_FROM"),
            (500, 10002, "The trouble is at Cloudflare."),
            (503, 10100, "The trouble is at Cloudflare."),
        ] {
            let line = line(status, code, "email.sending.error.something");
            assert!(line.contains(look_at), "{code}: {line}");
        }

        // An answer with no code in it goes by its status.
        for (status, answer, look_at) in [
            (401, "", "Check CLOUDFLARE_API_TOKEN"),
            (403, "error code: 1010\n", "CLOUDFLARE_ACCOUNT_ID"),
            (404, "{}", "Check CLOUDFLARE_ACCOUNT_ID"),
            (429, "slow down", "limit was reached"),
            (
                502,
                "<html>Bad gateway</html>",
                "The trouble is at Cloudflare.",
            ),
        ] {
            let line = refusal(Provider::Cloudflare, status, answer, "example.com");
            assert!(line.contains(look_at), "{status}: {line}");
        }
        let line = refusal(
            Provider::Cloudflare,
            403,
            "error code: 1010\n",
            "example.com",
        );
        assert!(
            line.starts_with("Cloudflare answered 403: \"error code: 1010\" The email was from"),
            "{line}"
        );
        // A status with nothing to look at ends with where it was from.
        assert!(refusal(Provider::Cloudflare, 418, "", "example.com")
            .ends_with("gave no reason. The email was from example.com."));
    }

    #[test]
    fn a_refusal_gives_resend_s_reason_and_what_to_look_at() {
        // An address at a domain Resend has not verified.
        let line = refusal(
            Provider::Resend,
            403,
            r#"{"statusCode":403,"name":"validation_error","message":"The mail.example.com domain is not verified. Please, add and verify your domain."}"#,
            "mail.example.com",
        );
        assert!(line.starts_with("Resend answered 403 (validation_error): \"The mail.example.com domain is not verified."), "{line}");
        assert!(
            line.contains("The email was from mail.example.com."),
            "{line}"
        );
        assert!(line.contains("SIGNIN_FROM"), "{line}");
        assert!(line.contains("RESEND_API_KEY"), "{line}");

        // A key Resend does not know.
        let line = refusal(
            Provider::Resend,
            401,
            r#"{"statusCode":401,"name":"validation_error","message":"API key is invalid"}"#,
            "example.com",
        );
        assert!(line.contains("\"API key is invalid\""), "{line}");
        assert!(line.contains("Check RESEND_API_KEY"), "{line}");
        assert!(!line.contains("SIGNIN_FROM"), "{line}");

        // Something in front of Resend that does not answer in JSON.
        let line = refusal(Provider::Resend, 403, "error code: 1010\n", "example.com");
        assert!(
            line.starts_with("Resend answered 403: \"error code: 1010\" The email was from"),
            "{line}"
        );

        // Nothing said at all.
        let line = refusal(Provider::Resend, 500, "", "example.com");
        assert!(
            line.starts_with("Resend answered 500 and gave no reason."),
            "{line}"
        );
        assert!(line.contains("The trouble is at Resend."), "{line}");

        // A status with nothing to look at ends with where it was from.
        assert!(refusal(Provider::Resend, 418, "{}", "example.com")
            .ends_with("The email was from example.com."));
    }

    #[test]
    fn a_refusal_never_carries_an_address() {
        // Resend quotes the address its account belongs to.
        let line = refusal(
            Provider::Resend,
            403,
            r#"{"name":"validation_error","message":"You can only send testing emails to your own email address (`owner.name+rise@mail.example.com`). To send emails to other recipients, please verify a domain at resend.com/domains, and change the `from` address to an email using this domain."}"#,
            "resend.dev",
        );
        assert!(!line.contains("owner"), "{line}");
        assert!(!line.contains("@"), "{line}");
        assert!(
            line.contains("your own email address (`(an address)`)"),
            "{line}"
        );
        assert!(line.contains("resend.com/domains"), "{line}");

        // Whatever Cloudflare were to quote, too.
        let line = refusal(
            Provider::Cloudflare,
            400,
            r#"{"success":false,"errors":[{"code":10205,"message":"ada@example.com is suppressed"}]}"#,
            "example.com",
        );
        assert!(!line.contains("ada"), "{line}");
        assert!(line.contains("\"(an address) is suppressed\""), "{line}");

        assert_eq!(without_addresses("a@b.example"), "(an address)");
        assert_eq!(
            without_addresses("to ada@example.com, and bo@example.org."),
            "to (an address), and (an address)"
        );
        // An `@` that is no address stays.
        assert_eq!(without_addresses("3 @ 4, @home, me@"), "3 @ 4, @home, me@");
        // A long reason is clipped.
        let long = format!(r#"{{"message":"{}"}}"#, "x".repeat(2000));
        assert!(refusal(Provider::Resend, 403, &long, "example.com").len() < 800);
        let long = format!(
            r#"{{"errors":[{{"code":10001,"message":"{}"}}]}}"#,
            "x".repeat(2000)
        );
        assert!(refusal(Provider::Cloudflare, 400, &long, "example.com").len() < 800);
    }

    #[test]
    fn only_signing_in_has_a_link() {
        for purpose in [Purpose::Change, Purpose::Delete] {
            let email = mailer().email("ada@example.com", "123456", purpose);
            assert!(!email.text.contains("http"), "{purpose:?}: {}", email.text);
            assert!(email.text.contains("123456"));
        }
    }
}
