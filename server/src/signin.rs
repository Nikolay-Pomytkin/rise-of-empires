//! Signing in by email, and what a player can do with their account: change
//! its address, sign out (here or everywhere), delete it, and download
//! everything held about it.
//!
//! Signing in ties a copy's key to an address. A code is emailed (with a
//! link to the website's page, `mail.rs`), kept only as a hash, good for
//! [`CODE_MINUTES`] and [`CODE_TRIES`]; the answer is the same whether or
//! not the address has an account, since signing in and signing up are one
//! thing. Handed back in from the copy that asked for it, it signs that copy
//! in: a guest signing in to an address that has an account brings its
//! matches into it. Nothing here logs an address, a code or a key.

use std::collections::HashMap;
use std::future::ready;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{stream, StreamExt};
use protocol::history::{
    clean_code, clean_email, hex, ChangeRequest, CodeRequest, DeleteRequest, EmailRequest, MatchId,
    SignOutRequest,
};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};

use crate::accounts::{self, Account, Store, Trouble};
use crate::api::{answer, away, gate, platform_of, refuse};
use crate::events::{Limiter, Rates};
use crate::mail::{Mailer, Purpose};
use crate::record::KeyHash;
use crate::{http, AppState};

/// How long a code works.
pub const CODE_MINUTES: i32 = 10;
/// Wrong tries a code takes before it stops working.
pub const CODE_TRIES: i16 = 5;
/// Codes one copy may ask for: one a minute, five an hour.
pub const DEVICE_PER_MINUTE: i64 = 1;
pub const DEVICE_PER_HOUR: i64 = 5;
/// Codes sent to one address in an hour.
pub const ADDRESS_PER_HOUR: i64 = 5;
/// Codes asked for from one network in an hour, and codes to sign in asked
/// for from it in a day (counted in memory only: network addresses are
/// never kept). A network is an IPv4 address, or the /64 an IPv6 address is
/// in: the rest of one is its sender's to choose. Only an ask that sends a
/// code counts. The day's limit is on signing in alone: that is the ask
/// anyone can make, and many players share some addresses (a school, a
/// mobile network), where one of them must not be able to keep the others
/// from changing their address or deleting their account.
pub const SENDER_PER_HOUR: u32 = 10;
pub const SENDER_PER_DAY: u32 = 20;
/// Codes sent in a day, all told: some 2,800 a month at most, under the
/// 3,000 a month Cloudflare's paid plan includes (and under the hundred a
/// day of Resend's free plan, which sent them before).
pub const ALL_PER_DAY: i64 = 90;
/// How many of those are kept for accounts already signed in, to change
/// their address or delete themselves: codes to sign in stop this short of
/// the day's. Anyone can ask for a code to sign in, with a new key and a
/// new address each time, and so spend the day's emails; that must not
/// also stop a player deleting their account.
pub const KEPT_FOR_ACCOUNTS: i64 = 10;
/// How many of those are for deleting an account and nothing else: a change
/// of address, which sends two emails, stops this short of the day's.
///
/// Neither holds against someone who signs in to an account of their own
/// and asks from it: that costs them one code, and what is kept is theirs to
/// ask for like anyone's.
pub const KEPT_TO_DELETE: i64 = 4;

/// What is wrong with a code handed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeProblem {
    /// None waiting: it expired, was used, or was never asked for.
    Missing,
    Wrong {
        left: i16,
    },
    TooManyTries,
}

/// Why a request about an account was turned down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The code sent to the address typed in (or, to delete an account, to
    /// its own).
    Code(CodeProblem),
    /// The code sent to a signed-in account's current address, to move it
    /// to another.
    CurrentCode(CodeProblem),
    /// Not six digits.
    BadCode,
    /// Only a signed-in account can do that.
    NotSignedIn,
    /// The address is another account's.
    Taken,
    SameAddress,
    /// Deleting a signed-in account needs the code sent to its address.
    CodeNeeded,
    WaitAMinute,
    TooManyHere,
    /// The network has asked for its day's codes to sign in.
    TooManyHereToday,
    TooManyForAddress,
    /// The day's emails are spent.
    Busy,
}

/// A code made, to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub id: i64,
    pub code: String,
    pub to: String,
    pub purpose: Purpose,
}

/// What is kept of a code: its hash, bound to the copy and the address it
/// was sent for.
fn code_hash(device: &KeyHash, email: &str, code: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(b"rise-signin-code\0");
    hasher.update(device);
    hasher.update(email.as_bytes());
    hasher.update(b"\0");
    hasher.update(code.as_bytes());
    hasher.finalize().to_vec()
}

/// A new code: six random digits.
fn new_code() -> String {
    format!("{:06}", rand::random_range(0..1_000_000u32))
}

/// The account a copy belongs to, and its address if it is signed in.
async fn owner(
    conn: &mut PgConnection,
    device: &KeyHash,
) -> Result<Option<(String, Option<String>)>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT a.id::text AS id, a.email FROM devices d JOIN accounts a ON a.id = d.account_id
         WHERE d.key_hash = $1",
    )
    .bind(device.as_slice())
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| Ok((row.try_get("id")?, row.try_get("email")?)))
        .transpose()
}

/// Check `code` against the newest code waiting for this copy, address and
/// purpose: a wrong one is counted, and a right one's row is given back, to
/// be [`spend`]t once everything else the request needs is right too.
async fn check(
    conn: &mut PgConnection,
    device: &KeyHash,
    email: &str,
    purpose: Purpose,
    code: &str,
) -> Result<Result<i64, CodeProblem>, sqlx::Error> {
    let Some(row) = sqlx::query(
        "SELECT id, code_hash, attempts FROM signin_codes
         WHERE key_hash = $1 AND email = $2 AND purpose = $3 AND used_at IS NULL
           AND expires_at > now()
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(device.as_slice())
    .bind(email)
    .bind(purpose.label())
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(Err(CodeProblem::Missing));
    };
    let id: i64 = row.try_get("id")?;
    let kept: Vec<u8> = row.try_get("code_hash")?;
    let attempts: i16 = row.try_get("attempts")?;
    if attempts >= CODE_TRIES {
        return Ok(Err(CodeProblem::TooManyTries));
    }
    if kept == code_hash(device, email, code) {
        return Ok(Ok(id));
    }
    let attempts = attempts + 1;
    sqlx::query("UPDATE signin_codes SET attempts = $2 WHERE id = $1")
        .bind(id)
        .bind(attempts)
        .execute(&mut *conn)
        .await?;
    Ok(Err(if attempts >= CODE_TRIES {
        CodeProblem::TooManyTries
    } else {
        CodeProblem::Wrong {
            left: CODE_TRIES - attempts,
        }
    }))
}

/// A code that did its work works no more.
async fn spend(conn: &mut PgConnection, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE signin_codes SET used_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn account_row(conn: &mut PgConnection, id: &str) -> Result<Account, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id::text AS id, email, EXTRACT(EPOCH FROM created_at)::bigint AS created_at
         FROM accounts WHERE id = $1::uuid",
    )
    .bind(id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(Account {
        id: row.try_get("id")?,
        email: row.try_get("email")?,
        created_at: row.try_get("created_at")?,
    })
}

impl Store {
    /// Make the codes for `purpose`: one to `requested` to sign in; one to
    /// `requested` and one to the account's current address to move it to
    /// `requested`; one to the account's own address to delete it. Within
    /// the limits, and superseding any code this copy was waiting on for
    /// the same purpose.
    pub async fn ask_codes(
        &self,
        device: &KeyHash,
        requested: Option<&str>,
        purpose: Purpose,
    ) -> Result<Result<Vec<Made>, Refusal>, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let current = owner(&mut tx, device).await?;
            let signed_in = current.and_then(|(_, email)| email);
            let wanted = match (purpose, requested, signed_in) {
                (Purpose::SignIn, Some(email), _) => vec![(email.to_owned(), Purpose::SignIn)],
                (Purpose::Change, Some(email), Some(now)) if email == now => {
                    return Ok(Err(Refusal::SameAddress));
                }
                (Purpose::Change, Some(email), Some(now)) => {
                    vec![(email.to_owned(), Purpose::Change), (now, Purpose::Confirm)]
                }
                (Purpose::Delete, _, Some(now)) => vec![(now, Purpose::Delete)],
                _ => return Ok(Err(Refusal::NotSignedIn)),
            };
            let row = sqlx::query(
                "SELECT
                   COUNT(*) FILTER (WHERE key_hash = $1
                                    AND created_at > now() - interval '1 minute') AS minute,
                   COUNT(*) FILTER (WHERE key_hash = $1
                                    AND created_at > now() - interval '1 hour') AS hour,
                   COUNT(*) FILTER (WHERE purpose = $2) AS signins,
                   COUNT(*) AS day
                 FROM signin_codes WHERE created_at > now() - interval '1 day'",
            )
            .bind(device.as_slice())
            .bind(Purpose::SignIn.label())
            .fetch_one(&mut *tx)
            .await?;
            let count = |name: &str| row.try_get::<i64, _>(name);
            if count("minute")? >= DEVICE_PER_MINUTE {
                return Ok(Err(Refusal::WaitAMinute));
            }
            if count("hour")? >= DEVICE_PER_HOUR {
                return Ok(Err(Refusal::TooManyHere));
            }
            if count("day")? + wanted.len() as i64 > ALL_PER_DAY {
                return Ok(Err(Refusal::Busy));
            }
            // Signing in leaves some of the day's for those signed in.
            if purpose == Purpose::SignIn
                && count("signins")? + wanted.len() as i64 > ALL_PER_DAY - KEPT_FOR_ACCOUNTS
            {
                return Ok(Err(Refusal::Busy));
            }
            // And a change of address leaves some for deleting an account.
            if purpose == Purpose::Change
                && count("day")? + wanted.len() as i64 > ALL_PER_DAY - KEPT_TO_DELETE
            {
                return Ok(Err(Refusal::Busy));
            }
            for (to, _) in &wanted {
                let sent: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM signin_codes
                     WHERE email = $1 AND created_at > now() - interval '1 hour'",
                )
                .bind(to)
                .fetch_one(&mut *tx)
                .await?;
                if sent >= ADDRESS_PER_HOUR {
                    return Ok(Err(Refusal::TooManyForAddress));
                }
            }
            let mut made = Vec::with_capacity(wanted.len());
            for (to, purpose) in wanted {
                sqlx::query(
                    "UPDATE signin_codes SET used_at = now()
                     WHERE key_hash = $1 AND purpose = $2 AND used_at IS NULL",
                )
                .bind(device.as_slice())
                .bind(purpose.label())
                .execute(&mut *tx)
                .await?;
                let code = new_code();
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO signin_codes (key_hash, email, purpose, code_hash, created_at,
                                               expires_at)
                     VALUES ($1, $2, $3, $4, now(), now() + make_interval(mins => $5))
                     RETURNING id",
                )
                .bind(device.as_slice())
                .bind(&to)
                .bind(purpose.label())
                .bind(code_hash(device, &to, &code))
                .bind(CODE_MINUTES)
                .fetch_one(&mut *tx)
                .await?;
                made.push(Made {
                    id,
                    code,
                    to,
                    purpose,
                });
            }
            tx.commit().await?;
            Ok(Ok(made))
        })
        .await
    }

    /// Codes that could not all be sent work no more.
    pub async fn spoil_codes(&self, ids: &[i64]) -> Result<(), Trouble> {
        self.run(async {
            sqlx::query("UPDATE signin_codes SET used_at = now() WHERE id = ANY($1)")
                .bind(ids)
                .execute(&self.pool)
                .await?;
            Ok(())
        })
        .await
    }

    /// Sign a copy in to `email` with the code it was sent. A guest whose
    /// address already has an account brings its matches into it; a copy
    /// signed in elsewhere just moves.
    pub async fn sign_in(
        &self,
        device: &KeyHash,
        platform: &str,
        email: &str,
        code: &str,
    ) -> Result<Result<Account, Refusal>, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let id = match check(&mut tx, device, email, Purpose::SignIn, code).await? {
                Ok(id) => id,
                Err(problem) => {
                    tx.commit().await?;
                    return Ok(Err(Refusal::Code(problem)));
                }
            };
            spend(&mut tx, id).await?;
            let mine = accounts::account_for(&mut tx, device, platform).await?;
            let my_email: Option<String> =
                sqlx::query_scalar("SELECT email FROM accounts WHERE id = $1::uuid")
                    .bind(&mine)
                    .fetch_one(&mut *tx)
                    .await?;
            let theirs: Option<String> =
                sqlx::query_scalar("SELECT id::text FROM accounts WHERE email = $1")
                    .bind(email)
                    .fetch_optional(&mut *tx)
                    .await?;
            let signed_in = match (theirs, my_email) {
                // Already this address's.
                (Some(theirs), _) if theirs == mine => mine,
                // A guest takes the address.
                (None, None) => {
                    sqlx::query(
                        "UPDATE accounts SET email = $2, email_verified_at = now()
                         WHERE id = $1::uuid",
                    )
                    .bind(&mine)
                    .bind(email)
                    .execute(&mut *tx)
                    .await?;
                    mine
                }
                // Signed in to another address: this copy moves to a new
                // account for this one, and the old keeps its history.
                (None, Some(_)) => {
                    let made = accounts::new_id();
                    sqlx::query(
                        "INSERT INTO accounts (id, created_at, last_seen_at, email,
                                               email_verified_at)
                         VALUES ($1::uuid, now(), now(), $2, now())",
                    )
                    .bind(&made)
                    .bind(email)
                    .execute(&mut *tx)
                    .await?;
                    move_device(&mut tx, device, &made).await?;
                    made
                }
                // A guest signing in to an address with an account brings
                // everything it has into it.
                (Some(theirs), None) => {
                    sqlx::query(
                        "UPDATE match_players SET account_id = $2::uuid
                         WHERE account_id = $1::uuid",
                    )
                    .bind(&mine)
                    .bind(&theirs)
                    .execute(&mut *tx)
                    .await?;
                    sqlx::query(
                        "UPDATE devices SET account_id = $2::uuid WHERE account_id = $1::uuid",
                    )
                    .bind(&mine)
                    .bind(&theirs)
                    .execute(&mut *tx)
                    .await?;
                    sqlx::query("DELETE FROM accounts WHERE id = $1::uuid")
                        .bind(&mine)
                        .execute(&mut *tx)
                        .await?;
                    accounts::let_oldest_go(&mut tx, &theirs).await?;
                    theirs
                }
                // Signed in to another address that has an account too.
                (Some(theirs), Some(_)) => {
                    move_device(&mut tx, device, &theirs).await?;
                    theirs
                }
            };
            let account = account_row(&mut tx, &signed_in).await?;
            tx.commit().await?;
            Ok(Ok(account))
        })
        .await
    }

    /// Move the signed-in account to `email`, with the code sent there and
    /// the one sent to its current address: a copy's key alone never can.
    /// Both are checked before either is spent, so one typed wrong can be
    /// typed again.
    pub async fn change_address(
        &self,
        device: &KeyHash,
        email: &str,
        code: &str,
        current_code: &str,
    ) -> Result<Result<Account, Refusal>, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let Some((mine, Some(current))) = owner(&mut tx, device).await? else {
                return Ok(Err(Refusal::NotSignedIn));
            };
            let new = match check(&mut tx, device, email, Purpose::Change, code).await? {
                Ok(id) => id,
                Err(problem) => {
                    tx.commit().await?;
                    return Ok(Err(Refusal::Code(problem)));
                }
            };
            let old = match check(&mut tx, device, &current, Purpose::Confirm, current_code).await?
            {
                Ok(id) => id,
                Err(problem) => {
                    tx.commit().await?;
                    return Ok(Err(Refusal::CurrentCode(problem)));
                }
            };
            spend(&mut tx, new).await?;
            spend(&mut tx, old).await?;
            let taken: Option<String> = sqlx::query_scalar(
                "SELECT id::text FROM accounts WHERE email = $1 AND id <> $2::uuid",
            )
            .bind(email)
            .bind(&mine)
            .fetch_optional(&mut *tx)
            .await?;
            if taken.is_some() {
                tx.commit().await?;
                return Ok(Err(Refusal::Taken));
            }
            sqlx::query(
                "UPDATE accounts SET email = $2, email_verified_at = now() WHERE id = $1::uuid",
            )
            .bind(&mine)
            .bind(email)
            .execute(&mut *tx)
            .await?;
            let account = account_row(&mut tx, &mine).await?;
            tx.commit().await?;
            Ok(Ok(account))
        })
        .await
    }

    /// Sign this copy out, or every copy signed in to its account. A
    /// guest can't: its history would be lost.
    pub async fn sign_out(
        &self,
        device: &KeyHash,
        everywhere: bool,
    ) -> Result<Result<(), Refusal>, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let Some((mine, Some(_))) = owner(&mut tx, device).await? else {
                return Ok(Err(Refusal::NotSignedIn));
            };
            if everywhere {
                sqlx::query("DELETE FROM devices WHERE account_id = $1::uuid")
                    .bind(&mine)
                    .execute(&mut *tx)
                    .await?;
            } else {
                sqlx::query("DELETE FROM devices WHERE key_hash = $1")
                    .bind(device.as_slice())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            Ok(Ok(()))
        })
        .await
    }

    /// Delete the account a copy belongs to: at once for a guest, with the
    /// code sent to its address for a signed-in one. Its rows in others'
    /// matches stay, with no name and no account; matches nobody else's
    /// history holds go entirely. Its sign-in codes stay out their day
    /// ([`Store::forget_codes`]), so deleting an account never makes room
    /// for more.
    pub async fn delete_account(
        &self,
        device: &KeyHash,
        code: Option<&str>,
    ) -> Result<Result<(), Refusal>, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let Some((mine, email)) = owner(&mut tx, device).await? else {
                // Nothing is kept for it.
                return Ok(Ok(()));
            };
            // The account before its matches, as a report being kept takes
            // them (`Store::keep_single`).
            sqlx::query("SELECT 1 FROM accounts WHERE id = $1::uuid FOR UPDATE")
                .bind(&mine)
                .execute(&mut *tx)
                .await?;
            if let Some(email) = &email {
                let Some(code) = code else {
                    return Ok(Err(Refusal::CodeNeeded));
                };
                match check(&mut tx, device, email, Purpose::Delete, code).await? {
                    Ok(id) => spend(&mut tx, id).await?,
                    Err(problem) => {
                        tx.commit().await?;
                        return Ok(Err(Refusal::Code(problem)));
                    }
                }
            }
            // The matches nobody else holds go. Only its own are looked at,
            // so this takes as long however many are kept in all.
            sqlx::query(
                "DELETE FROM matches m USING match_players mine
                 WHERE mine.account_id = $1::uuid AND m.id = mine.match_id
                   AND m.ending <> 'running'
                   AND NOT EXISTS (SELECT 1 FROM match_players p
                                   WHERE p.match_id = m.id AND p.account_id <> $1::uuid)",
            )
            .bind(&mine)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE match_players SET name = '', account_id = NULL
                 WHERE account_id = $1::uuid",
            )
            .bind(&mine)
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM accounts WHERE id = $1::uuid")
                .bind(&mine)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(Ok(()))
        })
        .await
    }

    /// Everything held about `account` as JSON, but its matches, which are
    /// only named, oldest first: there may be many, and each is read as it
    /// is sent ([`sent`]).
    async fn export(
        &self,
        account: &Account,
    ) -> Result<(serde_json::Value, Vec<MatchId>), Trouble> {
        let (about, devices, codes, ids) = self
            .run(async {
                let mut conn = self.pool.acquire().await?;
                let row = sqlx::query(
                    "SELECT id::text AS id, email,
                            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                            to_char(last_seen_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS last_seen_at,
                            to_char(email_verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS email_verified_at
                     FROM accounts WHERE id = $1::uuid",
                )
                .bind(&account.id)
                .fetch_one(&mut *conn)
                .await?;
                let about = serde_json::json!({
                    "id": row.try_get::<String, _>("id")?,
                    "email": row.try_get::<Option<String>, _>("email")?,
                    "created_at": row.try_get::<Option<String>, _>("created_at")?,
                    "last_seen_at": row.try_get::<Option<String>, _>("last_seen_at")?,
                    "email_verified_at": row.try_get::<Option<String>, _>("email_verified_at")?,
                });
                let devices = sqlx::query(
                    "SELECT key_hash, platform,
                            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                            to_char(last_seen_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS last_seen_at
                     FROM devices WHERE account_id = $1::uuid ORDER BY created_at",
                )
                .bind(&account.id)
                .fetch_all(&mut *conn)
                .await?
                .iter()
                .map(|row| {
                    Ok(serde_json::json!({
                        "key_sha256": hex(&row.try_get::<Vec<u8>, _>("key_hash")?),
                        "platform": row.try_get::<String, _>("platform")?,
                        "created_at": row.try_get::<Option<String>, _>("created_at")?,
                        "last_seen_at": row.try_get::<Option<String>, _>("last_seen_at")?,
                    }))
                })
                .collect::<Result<Vec<_>, Trouble>>()?;
                let codes = sqlx::query(
                    "SELECT email, purpose, attempts,
                            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at,
                            to_char(used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS used_at
                     FROM signin_codes
                     WHERE key_hash IN (SELECT key_hash FROM devices WHERE account_id = $1::uuid)
                        OR email = $2
                     ORDER BY created_at",
                )
                .bind(&account.id)
                .bind(account.email.as_deref().unwrap_or(""))
                .fetch_all(&mut *conn)
                .await?
                .iter()
                .map(|row| {
                    Ok(serde_json::json!({
                        "email": row.try_get::<String, _>("email")?,
                        "purpose": row.try_get::<String, _>("purpose")?,
                        "wrong_tries": row.try_get::<i16, _>("attempts")?,
                        "asked_at": row.try_get::<Option<String>, _>("created_at")?,
                        "used_at": row.try_get::<Option<String>, _>("used_at")?,
                    }))
                })
                .collect::<Result<Vec<_>, Trouble>>()?;
                let matches: Vec<String> = sqlx::query_scalar(
                    "SELECT id::text FROM matches
                     WHERE id IN (SELECT match_id FROM match_players WHERE account_id = $1::uuid)
                     ORDER BY started_at, id",
                )
                .bind(&account.id)
                .fetch_all(&mut *conn)
                .await?;
                Ok((about, devices, codes, matches))
            })
            .await?;
        let held = serde_json::json!({
            "account": about,
            "devices": devices,
            "signin_codes": codes,
        });
        Ok((
            held,
            ids.iter().filter_map(|id| MatchId::parse(id)).collect(),
        ))
    }

    /// Counts for the stats page: never a name or an address.
    pub async fn counts(&self) -> Result<Counts, Trouble> {
        self.run(async {
            let row = sqlx::query(
                "SELECT
                   (SELECT COUNT(*) FROM accounts) AS accounts,
                   (SELECT COUNT(*) FROM accounts WHERE email IS NOT NULL) AS signed_in,
                   (SELECT COUNT(*) FROM matches WHERE kind = 'multiplayer'
                      AND started_at > now() - interval '1 day') AS multiplayer_today,
                   (SELECT COUNT(*) FROM matches WHERE kind = 'single'
                      AND ended_at > now() - interval '1 day') AS single_today,
                   (SELECT COUNT(*) FROM match_replays) AS replays,
                   (SELECT COALESCE(SUM(bytes), 0)::bigint FROM match_replays) AS replay_bytes,
                   (SELECT COUNT(*) FROM signin_codes
                      WHERE created_at > now() - interval '1 day') AS emails_today",
            )
            .fetch_one(&self.pool)
            .await?;
            let count = |name: &str| -> Result<u64, Trouble> {
                Ok(row.try_get::<i64, _>(name)?.max(0) as u64)
            };
            Ok(Counts {
                accounts: count("accounts")?,
                signed_in: count("signed_in")?,
                multiplayer_today: count("multiplayer_today")?,
                single_today: count("single_today")?,
                replays: count("replays")?,
                replay_bytes: count("replay_bytes")?,
                emails_today: count("emails_today")?,
            })
        })
        .await
    }
}

/// Point one copy at another account.
async fn move_device(
    conn: &mut PgConnection,
    device: &KeyHash,
    account: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE devices SET account_id = $2::uuid WHERE key_hash = $1")
        .bind(device.as_slice())
        .bind(account)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// The accounts' counts on the stats page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub accounts: u64,
    pub signed_in: u64,
    pub multiplayer_today: u64,
    pub single_today: u64,
    pub replays: u64,
    pub replay_bytes: u64,
    /// Sign-in codes asked for in the last day: about the emails sent.
    pub emails_today: u64,
}

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How many codes a network has asked for since a stretch began.
#[derive(Clone, Copy)]
struct Asked {
    count: u32,
    since: Instant,
}

impl Asked {
    /// The count as of `now`: none, once the stretch is `over`.
    fn as_of(&mut self, now: Instant, over: Duration) -> &mut u32 {
        if now.saturating_duration_since(self.since) >= over {
            self.count = 0;
            self.since = now;
        }
        &mut self.count
    }
}

/// Codes asked for from each network this hour, and codes to sign in this
/// day, in memory only.
#[derive(Default)]
pub struct Senders {
    asked: Mutex<HashMap<IpAddr, (Asked, Asked)>>,
}

/// Which of a network's limits is spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spent {
    Hour,
    Day,
}

/// The network an address is on: itself, or the /64 of an IPv6 one.
fn network_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6((u128::from(address) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

impl Senders {
    fn asked(&self) -> std::sync::MutexGuard<'_, HashMap<IpAddr, (Asked, Asked)>> {
        self.asked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether `from` may ask for another code now; counts it if so. A code
    /// to sign in (`signing_in`) counts towards the network's day as well.
    /// One refused is not counted, and a network nothing is counted for is
    /// not remembered.
    pub fn allow(&self, from: IpAddr, signing_in: bool, now: Instant) -> Result<(), Spent> {
        let network = network_of(from);
        let mut asked = self.asked();
        let fresh = Asked {
            count: 0,
            since: now,
        };
        let (mut hour, mut day) = asked.get(&network).copied().unwrap_or((fresh, fresh));
        if *hour.as_of(now, HOUR) >= SENDER_PER_HOUR {
            return Err(Spent::Hour);
        }
        if signing_in && *day.as_of(now, DAY) >= SENDER_PER_DAY {
            return Err(Spent::Day);
        }
        hour.count += 1;
        if signing_in {
            day.count += 1;
        }
        if asked.len() > 10_000 && !asked.contains_key(&network) {
            asked.retain(|_, (_, day)| now.saturating_duration_since(day.since) < DAY);
        }
        asked.insert(network, (hour, day));
        Ok(())
    }

    /// An ask [`Self::allow`] counted sent nothing after all (it was
    /// refused further on, or the email failed): it is not held against the
    /// network.
    pub fn give_back(&self, from: IpAddr, signing_in: bool) {
        let network = network_of(from);
        let mut asked = self.asked();
        let Some((hour, day)) = asked.get_mut(&network) else {
            return;
        };
        hour.count = hour.count.saturating_sub(1);
        if signing_in {
            day.count = day.count.saturating_sub(1);
        }
        if hour.count == 0 && day.count == 0 {
            asked.remove(&network);
        }
    }
}

/// What a code's problem is called, and the sentence for it; `whose` names
/// the code when there are two.
fn code_problem(problem: CodeProblem, whose: Option<&str>) -> (&'static str, String) {
    let the_code = match whose {
        Some(whose) => format!("The code sent to {whose}"),
        None => "That code".to_owned(),
    };
    match problem {
        CodeProblem::Missing => (
            "no_code",
            format!("{the_code} has expired, or was never sent. Ask for a new one."),
        ),
        CodeProblem::Wrong { left } => (
            "wrong_code",
            format!(
                "{the_code} is not right. {left} more {} before it stops working.",
                if left == 1 { "try" } else { "tries" }
            ),
        ),
        CodeProblem::TooManyTries => (
            "too_many_tries",
            format!("{the_code} was typed wrong too many times. Ask for a new one."),
        ),
    }
}

/// A refusal as the game is told it.
pub fn refused(refusal: Refusal) -> Response {
    let (status, code, message) = match refusal {
        Refusal::Code(problem) => {
            let (code, message) = code_problem(problem, None);
            (StatusCode::BAD_REQUEST, code, message)
        }
        Refusal::CurrentCode(problem) => {
            let (code, message) = code_problem(problem, Some("your current address"));
            (StatusCode::BAD_REQUEST, code, message)
        }
        Refusal::BadCode => (
            StatusCode::BAD_REQUEST,
            "bad_code",
            "A code is six digits.".to_owned(),
        ),
        Refusal::NotSignedIn => (
            StatusCode::BAD_REQUEST,
            "not_signed_in",
            "Sign in first.".to_owned(),
        ),
        Refusal::Taken => (
            StatusCode::CONFLICT,
            "taken",
            "That address belongs to another account.".to_owned(),
        ),
        Refusal::SameAddress => (
            StatusCode::BAD_REQUEST,
            "same_address",
            "That is already your address.".to_owned(),
        ),
        Refusal::CodeNeeded => (
            StatusCode::BAD_REQUEST,
            "code_needed",
            "Confirm with the code sent to your address.".to_owned(),
        ),
        Refusal::WaitAMinute => (
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Wait a minute before asking for another code.".to_owned(),
        ),
        Refusal::TooManyHere => (
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many codes asked for. Try again in an hour.".to_owned(),
        ),
        Refusal::TooManyHereToday => (
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many codes to sign in asked for from here today. Try again tomorrow.".to_owned(),
        ),
        Refusal::TooManyForAddress => (
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many codes sent to that address. Try again in an hour.".to_owned(),
        ),
        Refusal::Busy => (
            StatusCode::SERVICE_UNAVAILABLE,
            "busy",
            "Sign-in is busy today. Try again tomorrow.".to_owned(),
        ),
    };
    refuse(status, code, &message)
}

/// A request's JSON body, or the answer that it could not be read.
fn body_of<T: DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|_| {
        refuse(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "That request could not be read.",
        )
    })
}

/// An address as typed, or the answer that it is not one.
fn address(typed: &str) -> Result<String, Response> {
    clean_email(typed).ok_or_else(|| {
        refuse(
            StatusCode::BAD_REQUEST,
            "bad_email",
            "That is not an email address.",
        )
    })
}

fn code_typed(typed: &str) -> Result<String, Response> {
    clean_code(typed).ok_or_else(|| refused(Refusal::BadCode))
}

/// The mailer, or the answer that sign-in is off.
fn mailer(state: &AppState) -> Result<Arc<Mailer>, Response> {
    state.mailer.clone().ok_or_else(|| {
        refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "signin_off",
            "Sign-in isn't available on this server.",
        )
    })
}

/// Make a code and email it.
async fn send_code(
    state: &AppState,
    store: &Store,
    headers: &HeaderMap,
    peer: SocketAddr,
    device: &KeyHash,
    requested: Option<&str>,
    purpose: Purpose,
) -> Response {
    let mailer = match mailer(state) {
        Ok(mailer) => mailer,
        Err(response) => return response,
    };
    let from = http::sender(headers, peer);
    let signing_in = purpose == Purpose::SignIn;
    match state.senders.allow(from, signing_in, Instant::now()) {
        Ok(()) => {}
        Err(Spent::Hour) => return refused(Refusal::TooManyHere),
        Err(Spent::Day) => return refused(Refusal::TooManyHereToday),
    }
    // Counted above so that asks arriving together cannot all slip under
    // the limit; given back if this one sends nothing.
    let made = match store.ask_codes(device, requested, purpose).await {
        Ok(Ok(made)) => made,
        Ok(Err(refusal)) => {
            state.senders.give_back(from, signing_in);
            return refused(refusal);
        }
        Err(trouble) => {
            state.senders.give_back(from, signing_in);
            return away(&trouble);
        }
    };
    for code in &made {
        let email = mailer.email(&code.to, &code.code, code.purpose);
        if let Err(err) = mailer.send(email, format!("rise-code-{}", code.id)).await {
            state.metrics.inc_mail_failures();
            // What for, and the email service's own reason
            // (`mail::refusal`): never to whom.
            tracing::warn!(
                kind = code.purpose.label(),
                "a sign-in email could not be sent: {err}"
            );
            let ids: Vec<i64> = made.iter().map(|code| code.id).collect();
            let _ = store.spoil_codes(&ids).await;
            state.senders.give_back(from, signing_in);
            return refuse(
                StatusCode::BAD_GATEWAY,
                "mail_failed",
                "The email could not be sent. Try again later.",
            );
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

macro_rules! gated {
    ($state:expr, $headers:expr, $peer:expr) => {
        match gate(&$state, &$headers, $peer) {
            Ok(gated) => gated,
            Err(response) => return response,
        }
    };
}

macro_rules! or_answer {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(response) => return response,
        }
    };
}

pub async fn signin_start(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let request: EmailRequest = or_answer!(body_of(&body));
    let email = or_answer!(address(&request.email));
    send_code(
        &state,
        &store,
        &headers,
        peer,
        &device,
        Some(&email),
        Purpose::SignIn,
    )
    .await
}

pub async fn signin_finish(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let request: CodeRequest = or_answer!(body_of(&body));
    let email = or_answer!(address(&request.email));
    let code = or_answer!(code_typed(&request.code));
    match store
        .sign_in(&device, platform_of(&headers), &email, &code)
        .await
    {
        Ok(Ok(account)) => answer(&Store::info(Some(&account), state.signin_on())),
        Ok(Err(refusal)) => refused(refusal),
        Err(trouble) => away(&trouble),
    }
}

pub async fn change_start(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let request: EmailRequest = or_answer!(body_of(&body));
    let email = or_answer!(address(&request.email));
    send_code(
        &state,
        &store,
        &headers,
        peer,
        &device,
        Some(&email),
        Purpose::Change,
    )
    .await
}

pub async fn change_finish(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let request: ChangeRequest = or_answer!(body_of(&body));
    let email = or_answer!(address(&request.email));
    let code = or_answer!(code_typed(&request.code));
    let current_code = or_answer!(code_typed(&request.current_code));
    match store
        .change_address(&device, &email, &code, &current_code)
        .await
    {
        Ok(Ok(account)) => answer(&Store::info(Some(&account), state.signin_on())),
        Ok(Err(refusal)) => refused(refusal),
        Err(trouble) => away(&trouble),
    }
}

pub async fn sign_out(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let request: SignOutRequest = if body.is_empty() {
        SignOutRequest::default()
    } else {
        or_answer!(body_of(&body))
    };
    match store.sign_out(&device, request.everywhere).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(refusal)) => refused(refusal),
        Err(trouble) => away(&trouble),
    }
}

pub async fn delete_start(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    send_code(
        &state,
        &store,
        &headers,
        peer,
        &device,
        None,
        Purpose::Delete,
    )
    .await
}

pub async fn delete(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let request: DeleteRequest = if body.is_empty() {
        DeleteRequest::default()
    } else {
        or_answer!(body_of(&body))
    };
    let code = match request.code.as_deref() {
        Some(typed) => Some(or_answer!(code_typed(typed))),
        None => None,
    };
    match store.delete_account(&device, code.as_deref()).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(refusal)) => refused(refusal),
        Err(trouble) => away(&trouble),
    }
}

/// How often exports are asked for: a long history is some megabytes, and a
/// player wants it once.
const EXPORT_RATES: Rates = Rates {
    address_burst: 5.0,
    address_per_second: 5.0 / 3600.0,
    overall_burst: 100.0,
    overall_per_second: 100.0 / 3600.0,
};
/// How many are on their way at once, everyone's together.
const MOST_EXPORTS: usize = 4;
/// How long one has its turn at most, so that a slow line holds nobody up.
const EXPORT_TURN: Duration = Duration::from_secs(120);

/// The exports on their way, by account: they take turns.
pub struct Exports {
    limiter: Limiter,
    going: Mutex<HashMap<String, Instant>>,
}

impl Default for Exports {
    fn default() -> Self {
        Self {
            limiter: Limiter::new(EXPORT_RATES),
            going: Mutex::default(),
        }
    }
}

impl Exports {
    fn going(&self) -> std::sync::MutexGuard<'_, HashMap<String, Instant>> {
        self.going
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A turn for `account`'s, asked for from `from`: one at a time for an
    /// account, and few in all.
    fn turn(self: &Arc<Self>, account: &str, from: IpAddr, now: Instant) -> Option<Turn> {
        let mut going = self.going();
        going.retain(|_, since| now.saturating_duration_since(*since) < EXPORT_TURN);
        // The network's share comes last, since asking for it counts.
        if going.len() >= MOST_EXPORTS
            || going.contains_key(account)
            || !self.limiter.allow(from, now)
        {
            return None;
        }
        going.insert(account.to_owned(), now);
        Some(Turn {
            exports: self.clone(),
            account: account.to_owned(),
            since: now,
        })
    }
}

/// One export's turn, over when this is dropped.
struct Turn {
    exports: Arc<Exports>,
    account: String,
    since: Instant,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut going = self.exports.going();
        if going.get(&self.account) == Some(&self.since) {
            going.remove(&self.account);
        }
    }
}

/// Everything held about an account, for the player to keep.
pub async fn export(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let (store, device) = gated!(state, headers, peer);
    let body = match store.account(&device).await {
        Ok(None) => Body::from("{\"account\":null,\"matches\":[]}"),
        Ok(Some(account)) => {
            let from = http::sender(&headers, peer);
            let Some(turn) = state.exports.turn(&account.id, from, Instant::now()) else {
                state.metrics.inc_rate_limited_api();
                return refuse(
                    StatusCode::TOO_MANY_REQUESTS,
                    "slow_down",
                    "Your data is being sent already, or was a few times just now. Try again later.",
                );
            };
            match store.export(&account).await {
                Ok((held, matches)) => sent(store, account.id, held, matches, turn),
                Err(trouble) => return away(&trouble),
            }
        }
        Err(trouble) => return away(&trouble),
    };
    (
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            ),
            (CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"rise-of-empires-account.json\""),
            ),
        ],
        body,
    )
        .into_response()
}

/// `held` with `matches` in it, a line each. One is read when the one before
/// has gone out, so a long history takes no more memory than a short one. If
/// the database goes away in the middle, the answer breaks off there and the
/// download fails.
fn sent(
    store: Arc<Store>,
    account: String,
    held: serde_json::Value,
    matches: Vec<MatchId>,
    turn: Turn,
) -> Body {
    let mut head = held.to_string();
    // The object stays open for the matches.
    head.pop();
    head.push_str(",\"matches\":[\n");
    let mut before = "";
    let matches = stream::iter(matches)
        .then(move |id| {
            let (store, account) = (store.clone(), account.clone());
            async move { store.detail(&account, id).await }
        })
        // One deleted meanwhile is left out.
        .filter_map(|detail| ready(detail.transpose()))
        .map(move |detail| -> std::io::Result<Bytes> {
            // Its turn is over when the last has gone out.
            let _turn = &turn;
            let detail = detail.map_err(|trouble| std::io::Error::other(trouble.to_string()))?;
            let detail = serde_json::to_string(&detail)?;
            let before = std::mem::replace(&mut before, ",\n");
            Ok(Bytes::from(format!("{before}{detail}")))
        });
    let piece = |text: String| stream::once(ready(Ok(Bytes::from(text))));
    Body::from_stream(piece(head).chain(matches).chain(piece("\n]}".to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_take_turns() {
        let exports = Arc::new(Exports::default());
        let from = |n: u8| IpAddr::from([203, 0, 113, n]);
        let now = Instant::now();
        let first = exports.turn("ada", from(1), now);
        assert!(first.is_some());
        assert!(exports.turn("ada", from(2), now).is_none());
        let others: Vec<Turn> = (3..)
            .map_while(|n| exports.turn(&n.to_string(), from(n), now))
            .collect();
        assert_eq!(others.len(), MOST_EXPORTS - 1);
        drop(first);
        let slow = exports.turn("ada", from(2), now);
        assert!(slow.is_some());
        // One on a slow line has had its turn after a while, and takes no
        // other's away when it is through.
        let later = now + EXPORT_TURN;
        let next = exports.turn("ada", from(2), later);
        assert!(next.is_some());
        drop(slow);
        assert!(exports.turn("ada", from(2), later).is_none());
    }

    #[test]
    fn a_code_is_six_digits() {
        for _ in 0..1000 {
            let code = new_code();
            assert_eq!(code.len(), 6);
            assert!(code.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn a_codes_hash_is_bound_to_its_copy_and_address() {
        let ada = [1u8; 32];
        let ben = [2u8; 32];
        let hash = code_hash(&ada, "ada@example.com", "123456");
        assert_eq!(hash, code_hash(&ada, "ada@example.com", "123456"));
        assert_ne!(hash, code_hash(&ben, "ada@example.com", "123456"));
        assert_ne!(hash, code_hash(&ada, "ben@example.com", "123456"));
        assert_ne!(hash, code_hash(&ada, "ada@example.com", "123457"));
    }

    #[test]
    fn one_network_address_asks_for_ten_codes_an_hour() {
        let senders = Senders::default();
        let start = Instant::now();
        let here: IpAddr = "203.0.113.7".parse().unwrap();
        let there: IpAddr = "203.0.113.8".parse().unwrap();
        let taken = (0..20)
            .filter(|_| senders.allow(here, false, start).is_ok())
            .count();
        assert_eq!(taken as u32, SENDER_PER_HOUR);
        assert_eq!(senders.allow(here, false, start), Err(Spent::Hour));
        assert!(senders.allow(there, false, start).is_ok());
        assert!(senders
            .allow(here, false, start + Duration::from_secs(60 * 60))
            .is_ok());
    }

    #[test]
    fn one_network_asks_for_twenty_codes_to_sign_in_a_day() {
        let senders = Senders::default();
        let start = Instant::now();
        let hours = |hours: u64| start + Duration::from_secs(hours * 60 * 60);
        let here: IpAddr = "203.0.113.7".parse().unwrap();
        // All it may each hour, for five hours: the day's run out in the
        // second.
        let taken: Vec<usize> = (0..5)
            .map(|hour| {
                (0..20)
                    .filter(|_| senders.allow(here, true, hours(hour)).is_ok())
                    .count()
            })
            .collect();
        assert_eq!(taken, [10, 10, 0, 0, 0]);
        assert_eq!(taken.iter().sum::<usize>() as u32, SENDER_PER_DAY);
        assert_eq!(senders.allow(here, true, hours(4)), Err(Spent::Day));
        // Someone at that address who is signed in can still ask for a code
        // to change their address or delete their account.
        assert!(senders.allow(here, false, hours(4)).is_ok());
        // Someone elsewhere is not held back with them, and a day later
        // neither are they.
        assert!(senders
            .allow("203.0.113.8".parse().unwrap(), true, hours(4))
            .is_ok());
        assert!(senders.allow(here, true, hours(24)).is_ok());
    }

    #[test]
    fn an_ask_that_sent_nothing_is_not_held_against_the_network() {
        let senders = Senders::default();
        let start = Instant::now();
        let here: IpAddr = "203.0.113.7".parse().unwrap();
        // Refused further on a hundred times over (a minute not yet up, the
        // day's emails spent): each is given back.
        for _ in 0..100 {
            assert!(senders.allow(here, true, start).is_ok());
            senders.give_back(here, true);
        }
        // Nothing is remembered of a network with nothing counted.
        assert!(senders.asked().is_empty());
        // And refusing a network does not make the server remember it.
        for _ in 0..SENDER_PER_HOUR {
            assert!(senders.allow(here, true, start).is_ok());
        }
        assert_eq!(senders.allow(here, true, start), Err(Spent::Hour));
        assert_eq!(senders.asked().len(), 1);
        let stranger: IpAddr = "203.0.113.9".parse().unwrap();
        senders.give_back(stranger, true);
        assert_eq!(senders.asked().len(), 1);
    }

    #[test]
    fn the_addresses_of_one_ipv6_network_are_counted_together() {
        let senders = Senders::default();
        let start = Instant::now();
        let from = |host: u32| -> IpAddr { format!("2001:db8:1:2:{host:x}::1").parse().unwrap() };
        // A new address for every code, all in one /64.
        let taken = (0..50)
            .filter(|&host| senders.allow(from(host), true, start).is_ok())
            .count();
        assert_eq!(taken as u32, SENDER_PER_HOUR);
        // The network beside it has its own, and so has an IPv4 address
        // however it is written.
        assert!(senders
            .allow("2001:db8:1:3::1".parse().unwrap(), true, start)
            .is_ok());
        let v4 = (0..50)
            .filter(|n| {
                let text = if n % 2 == 0 {
                    "203.0.113.7"
                } else {
                    "::ffff:203.0.113.7"
                };
                senders.allow(text.parse().unwrap(), true, start).is_ok()
            })
            .count();
        assert_eq!(v4 as u32, SENDER_PER_HOUR);
    }
}
