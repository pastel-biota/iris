use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use axum::{
    extract::{ConnectInfo, FromRequestParts, Request},
    http::{HeaderMap, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_limit::{Key, LimitState, Quota, StorageKey};

use crate::api::error::ApiError;

/// Shared rate limit backend, keyed by [`ClientIp`].
///
/// One backend can be reused by every call site: [`enforce`] takes the quota per call,
/// and axum_limit buckets its internal state per (key, quota) pair, so different quotas
/// on the same IP never collide.
pub type RateLimit = LimitState<ClientIp>;

/// The client's IP address.
///
/// The TCP peer address by default. With `trust_cf_connecting_ip = true` in the config, the
/// `CF-Connecting-IP` header is used instead, for an instance that only Cloudflare (e.g. a
/// Cloudflare Tunnel) can reach: Cloudflare overwrites that header, but a client that reaches
/// Iris directly can set it to anything.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClientIp(pub IpAddr);

impl Key for ClientIp {
    type Extractor = ClientIp;

    fn from_extractor(extractor: &Self::Extractor) -> Self {
        *extractor
    }
}

impl StorageKey for ClientIp {
    fn storage_key(&self) -> String {
        match self.0 {
            IpAddr::V4(ip) => ip.to_string(),
            // A single host usually gets a whole /64, so keying on the full address would
            // let it rotate addresses to get a fresh quota on every request.
            IpAddr::V6(ip) => {
                let [a, b, c, d, ..] = ip.segments();
                format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
            }
        }
    }
}

impl<S> FromRequestParts<S> for ClientIp
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let trust_cf = parts
            .extensions
            .get::<Arc<crate::Context>>()
            .is_some_and(|ctx| ctx.base.trust_cf_connecting_ip);

        client_ip(&parts.headers, parts.extensions.get(), trust_cf)
            .map(ClientIp)
            .ok_or_else(|| {
                ApiError::InternalError("Could not determine the client's IP address".to_string())
            })
    }
}

fn client_ip(
    headers: &HeaderMap,
    connect_info: Option<&ConnectInfo<SocketAddr>>,
    trust_cf_connecting_ip: bool,
) -> Option<IpAddr> {
    let peer = connect_info.map(|ConnectInfo(addr)| addr.ip().to_canonical());

    if !trust_cf_connecting_ip {
        return peer;
    }

    headers
        .get("cf-connecting-ip")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .or(peer)
}

/// Checks `quota` for `ip` against the shared rate limit backend on `ctx`.
///
/// A no-op when `base.rate_limit` is set to `false` in the instance config -- meant for a
/// private, trusted-network instance where the limits meant for a public instance would
/// only get in the way (e.g. bulk uploads from a script).
pub async fn enforce(ctx: &crate::Context, ip: ClientIp, quota: Quota) -> Result<(), ApiError> {
    if ctx.base.rate_limit == Some(false) {
        return Ok(());
    }

    let snapshot = ctx
        .rate_limit
        .check(ip, quota)
        .await
        .map_err(ApiError::internal)?;

    if snapshot.allowed {
        Ok(())
    } else {
        Err(ApiError::TooManyRequests(
            "Too many requests, please try again later".to_string(),
        ))
    }
}

/// Light rate limit applied to every request, keyed by client IP.
///
/// This is meant as a coarse, global backstop -- endpoints that need a stricter limit
/// (e.g. `/auth/login`) should additionally call [`enforce`] with their own quota.
pub async fn global_rate_limit(req: Request, next: Next) -> Response {
    let ctx = req
        .extensions()
        .get::<Arc<crate::Context>>()
        .expect("The context was not provided through the extension")
        .clone();

    let Some(ip) = client_ip(
        req.headers(),
        req.extensions().get(),
        ctx.base.trust_cf_connecting_ip,
    ) else {
        return ApiError::InternalError("Could not determine the client's IP address".to_string())
            .into_response();
    };

    if let Err(err) = enforce(&ctx, ClientIp(ip), Quota::per_second(100)).await {
        return err.into_response();
    }

    next.run(req).await
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, SocketAddr};

    use axum::{extract::ConnectInfo, http::HeaderMap};
    use axum_limit::StorageKey as _;

    use super::{ClientIp, client_ip};

    fn spoofed_headers() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", "203.0.113.7".parse().unwrap());
        headers
    }

    fn peer() -> ConnectInfo<SocketAddr> {
        ConnectInfo("198.51.100.1:443".parse().unwrap())
    }

    #[test]
    fn the_header_is_ignored_unless_trusted() {
        let ip = client_ip(&spoofed_headers(), Some(&peer()), false);
        assert_eq!(ip, Some("198.51.100.1".parse().unwrap()));
    }

    #[test]
    fn the_header_is_used_when_trusted() {
        let ip = client_ip(&spoofed_headers(), Some(&peer()), true);
        assert_eq!(ip, Some("203.0.113.7".parse().unwrap()));
    }

    #[test]
    fn ipv6_addresses_in_the_same_64_share_a_key() {
        let a: IpAddr = "2001:db8:1:2:aaaa::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:bbbb::2".parse().unwrap();
        let c: IpAddr = "2001:db8:1:3::1".parse().unwrap();

        assert_eq!(ClientIp(a).storage_key(), ClientIp(b).storage_key());
        assert_ne!(ClientIp(a).storage_key(), ClientIp(c).storage_key());
    }
}
