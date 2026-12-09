//! Signing in, sessions, extension tokens and PIN rate limiting.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use tablebill_core::model::ApiToken;
use tablebill_core::store::Actor;
use tablebill_core::{Error, Store};

use crate::api::ApiError;
use crate::Shared;

/// After 5 wrong PINs from one device, wait 30 s; the wait doubles each time (max 15 min).
#[derive(Default)]
pub struct RateLimiter {
    inner: Mutex<HashMap<IpAddr, (u32, Option<Instant>)>>,
    /// Wrong PINs per person, from any device: 10 in a row locks that person for 15 minutes.
    users: Mutex<HashMap<i64, (u32, Option<Instant>)>>,
}

impl RateLimiter {
    pub fn check(&self, ip: IpAddr) -> Result<(), Error> {
        let map = self.inner.lock().unwrap();
        if let Some((_, Some(until))) = map.get(&ip) {
            let now = Instant::now();
            if *until > now {
                return Err(Error::RateLimited((*until - now).as_secs().max(1)));
            }
        }
        Ok(())
    }
    pub fn fail(&self, ip: IpAddr) {
        let mut map = self.inner.lock().unwrap();
        let e = map.entry(ip).or_insert((0, None));
        e.0 += 1;
        if e.0 >= 5 {
            let secs = (30u64 << (e.0 - 5).min(5)).min(900);
            e.1 = Some(Instant::now() + Duration::from_secs(secs));
        }
    }
    pub fn success(&self, ip: IpAddr) {
        self.inner.lock().unwrap().remove(&ip);
    }
    pub fn check_user(&self, id: i64) -> Result<(), Error> {
        if let Some((_, Some(until))) = self.users.lock().unwrap().get(&id) {
            let now = Instant::now();
            if *until > now {
                return Err(Error::RateLimited((*until - now).as_secs().max(1)));
            }
        }
        Ok(())
    }
    pub fn fail_user(&self, id: i64) {
        let mut map = self.users.lock().unwrap();
        let e = map.entry(id).or_insert((0, None));
        e.0 += 1;
        if e.0 >= 10 {
            e.1 = Some(Instant::now() + Duration::from_secs(900));
            e.0 = 0;
        }
    }
    pub fn success_user(&self, id: i64) {
        self.users.lock().unwrap().remove(&id);
    }
}

fn bearer(parts: &Parts) -> Option<String> {
    let h = parts
        .headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    h.strip_prefix("Bearer ").map(|t| t.trim().to_string())
}

pub fn peer(parts: &Parts) -> Option<SocketAddr> {
    parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0)
}

fn store(state: &Shared) -> Result<Arc<Store>, ApiError> {
    state.store().ok_or_else(|| {
        ApiError(Error::Conflict(
            "TableBill is locked. Enter the recovery key".into(),
        ))
    })
}

/// A signed-in person using the app (owner or staff).
pub struct User {
    pub actor: Actor,
    pub store: Arc<Store>,
    pub local: bool,
}
impl User {
    pub fn practice(&self) -> bool {
        self.store.settings().practice
    }
}

impl FromRequestParts<Shared> for User {
    type Rejection = ApiError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &Shared,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer(parts).ok_or(ApiError(Error::Unauthorized))?;
        if token.starts_with("tbk_") {
            return Err(ApiError(Error::Forbidden));
        }
        // Practice-mode sessions use the separate practice data.
        let (store, token) = match token.strip_prefix("prac_") {
            Some(t) => (
                state
                    .practice
                    .read()
                    .unwrap()
                    .clone()
                    .ok_or(ApiError(Error::Unauthorized))?,
                t.to_string(),
            ),
            None => (store(state)?, token),
        };
        let s = store.clone();
        let actor = tokio::task::spawn_blocking(move || s.session(&token))
            .await
            .map_err(|e| ApiError(Error::Other(e.to_string())))??;
        let local = peer(parts).map(|p| p.ip().is_loopback()).unwrap_or(false);
        // A kitchen sign-in can only use the kitchen screen — never bills,
        // cash, reports, settings or the menu.
        if actor.role == tablebill_core::model::Role::Kitchen {
            // Routes are nested under /api, so read the full original address.
            let path = parts
                .extensions
                .get::<axum::extract::OriginalUri>()
                .map(|u| u.0.path().to_string())
                .unwrap_or_else(|| parts.uri.path().to_string());
            let path = path.as_str();
            let allowed = path.starts_with("/api/kitchen")
                || matches!(path, "/api/me" | "/api/logout" | "/api/events");
            if !allowed {
                return Err(ApiError(Error::Forbidden));
            }
        }
        Ok(User {
            actor,
            store,
            local,
        })
    }
}

/// The store, for routes that need no sign-in.
pub struct Open {
    pub store: Arc<Store>,
}
impl FromRequestParts<Shared> for Open {
    type Rejection = ApiError;
    async fn from_request_parts(
        _parts: &mut Parts,
        state: &Shared,
    ) -> Result<Self, Self::Rejection> {
        Ok(Open {
            store: store(state)?,
        })
    }
}

/// An extension calling the public API with a `tbk_…` token.
pub struct Extension {
    pub token: ApiToken,
    pub store: Arc<Store>,
}
impl Extension {
    pub fn require(&self, scope: &str) -> Result<(), ApiError> {
        if self.token.scopes.iter().any(|s| s == scope) {
            Ok(())
        } else {
            Err(ApiError(Error::Invalid(format!(
                "This extension was not given the '{scope}' permission"
            ))))
        }
    }
    pub fn actor(&self) -> Actor {
        Actor::extension(&self.token.name)
    }
}
impl FromRequestParts<Shared> for Extension {
    type Rejection = ApiError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &Shared,
    ) -> Result<Self, Self::Rejection> {
        let store = store(state)?;
        let token = bearer(parts).ok_or(ApiError(Error::Unauthorized))?;
        let ip = peer(parts).map(|p| p.ip());
        if let Some(ip) = ip {
            state.limiter.check(ip)?;
        }
        let s = store.clone();
        match tokio::task::spawn_blocking(move || s.auth_api_token(&token))
            .await
            .map_err(|e| ApiError(Error::Other(e.to_string())))?
        {
            Ok(token) => Ok(Extension { token, store }),
            Err(e) => {
                if let Some(ip) = ip {
                    state.limiter.fail(ip);
                }
                Err(e.into())
            }
        }
    }
}
