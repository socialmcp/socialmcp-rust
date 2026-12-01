//! A real HTTP server standing in for the SocialMCP API. Routes answer in order of registration.

#![allow(dead_code)]

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::HeaderMap;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::Notify;

/// A request the server received.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    /// The raw query string ("" when none).
    pub query: String,
    pub headers: HeaderMap,
    pub body: Bytes,
    pub json: Option<Value>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    pub fn query_param(&self, name: &str) -> Option<String> {
        url_pairs(&self.query)
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }
}

fn url_pairs(q: &str) -> Vec<(String, String)> {
    reqwest::Url::parse(&format!("http://x/?{q}"))
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

/// What a route answers.
pub enum Reply {
    Json {
        status: u16,
        body: Value,
        headers: Vec<(&'static str, String)>,
    },
    Raw {
        status: u16,
        content_type: &'static str,
        body: String,
    },
    /// Close the connection without answering.
    Drop,
    /// Never answer.
    Hang,
    /// Answer after a while.
    After(std::time::Duration, Box<Reply>),
}

impl Reply {
    pub fn json(status: u16, body: Value) -> Reply {
        Reply::Json {
            status,
            body,
            headers: vec![],
        }
    }

    pub fn ok(body: Value) -> Reply {
        Reply::json(200, body)
    }

    pub fn with_header(self, name: &'static str, value: &str) -> Reply {
        match self {
            Reply::Json {
                status,
                body,
                mut headers,
            } => {
                headers.push((name, value.to_owned()));
                Reply::Json {
                    status,
                    body,
                    headers,
                }
            }
            other => other,
        }
    }

    pub fn error(status: u16, code: &str, message: &str) -> Reply {
        Reply::json(
            status,
            json!({ "error": { "code": code, "message": message } }),
        )
    }
}

type Handler = Arc<dyn Fn(&Seen) -> Reply + Send + Sync>;

struct Route {
    method: String,
    matches: Box<dyn Fn(&str) -> bool + Send + Sync>,
    handler: Handler,
    times: Option<usize>,
}

#[derive(Clone)]
pub struct FakeApi {
    /// The base URL to give the client, e.g. http://127.0.0.1:1234/api/v1
    pub url: String,
    pub origin: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    routes: Arc<Mutex<Vec<Route>>>,
}

impl FakeApi {
    pub async fn start() -> FakeApi {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let api = FakeApi {
            url: format!("http://{addr}/api/v1"),
            origin: format!("http://{addr}"),
            seen: Arc::default(),
            routes: Arc::default(),
        };
        let server = api.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let api = server.clone();
                tokio::spawn(async move {
                    let drop_now = Arc::new(Notify::new());
                    let signal = drop_now.clone();
                    let service = service_fn(move |req: Request<Incoming>| {
                        let api = api.clone();
                        let drop_now = drop_now.clone();
                        async move { api.handle(req, drop_now).await }
                    });
                    let conn = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service);
                    tokio::select! {
                        _ = conn => {}
                        _ = signal.notified() => {} // dropping the connection closes the socket
                    }
                });
            }
        });
        api
    }

    async fn handle(
        &self,
        req: Request<Incoming>,
        drop_now: Arc<Notify>,
    ) -> Result<Response<Full<Bytes>>, Infallible> {
        let (parts, body) = req.into_parts();
        let body = body
            .collect()
            .await
            .map(|b| b.to_bytes())
            .unwrap_or_default();
        let is_json = parts
            .headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"));
        let seen = Seen {
            method: parts.method.to_string(),
            path: parts.uri.path().to_owned(),
            query: parts.uri.query().unwrap_or("").to_owned(),
            headers: parts.headers,
            json: if is_json {
                serde_json::from_slice(&body).ok()
            } else {
                None
            },
            body,
        };
        self.seen.lock().unwrap().push(seen.clone());

        let handler = {
            let mut routes = self.routes.lock().unwrap();
            let i = routes
                .iter()
                .position(|r| r.method == seen.method && (r.matches)(&seen.path));
            i.map(|i| {
                let h = routes[i].handler.clone();
                if let Some(t) = routes[i].times.as_mut() {
                    *t -= 1;
                    if *t == 0 {
                        routes.remove(i);
                    }
                }
                h
            })
        };
        let mut reply = match handler {
            Some(h) => h(&seen),
            None => Reply::error(404, "no_route", &format!("{} {}", seen.method, seen.path)),
        };
        while let Reply::After(wait, inner) = reply {
            tokio::time::sleep(wait).await;
            reply = *inner;
        }
        Ok(match reply {
            Reply::Json {
                status,
                body,
                headers,
            } => {
                let mut res = Response::builder()
                    .status(status)
                    .header("content-type", "application/json");
                for (k, v) in headers {
                    res = res.header(k, v);
                }
                res.body(Full::new(Bytes::from(body.to_string()))).unwrap()
            }
            Reply::Raw {
                status,
                content_type,
                body,
            } => Response::builder()
                .status(status)
                .header("content-type", content_type)
                .body(Full::new(Bytes::from(body)))
                .unwrap(),
            Reply::Drop => {
                drop_now.notify_one();
                std::future::pending().await
            }
            Reply::Hang => std::future::pending().await,
            Reply::After(..) => unreachable!(),
        })
    }

    /// Answer every request to method + exact path with `handler`.
    pub fn on(
        &self,
        method: &str,
        path: &str,
        handler: impl Fn(&Seen) -> Reply + Send + Sync + 'static,
    ) {
        self.route(method, path, handler, None);
    }

    /// Answer the next `times` requests to method + exact path with `handler`.
    pub fn on_times(
        &self,
        method: &str,
        path: &str,
        times: usize,
        handler: impl Fn(&Seen) -> Reply + Send + Sync + 'static,
    ) {
        self.route(method, path, handler, Some(times));
    }

    /// Answer requests whose path starts with `prefix`.
    pub fn on_prefix(
        &self,
        method: &str,
        prefix: &str,
        handler: impl Fn(&Seen) -> Reply + Send + Sync + 'static,
    ) {
        let prefix = prefix.to_owned();
        self.routes.lock().unwrap().push(Route {
            method: method.to_owned(),
            matches: Box::new(move |p| p.starts_with(&prefix)),
            handler: Arc::new(handler),
            times: None,
        });
    }

    fn route(
        &self,
        method: &str,
        path: &str,
        handler: impl Fn(&Seen) -> Reply + Send + Sync + 'static,
        times: Option<usize>,
    ) {
        let path = path.to_owned();
        self.routes.lock().unwrap().push(Route {
            method: method.to_owned(),
            matches: Box::new(move |p| p == path),
            handler: Arc::new(handler),
            times,
        });
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

/// A post as the API returns it.
pub fn post(over: Value) -> Value {
    let mut p = json!({
        "id": "pst_1",
        "status": "scheduled",
        "kind": "post",
        "parts": [{ "text": "hello" }],
        "scheduledAt": "2030-01-01T09:00:00.000Z",
        "slotAt": null,
        "splitFrom": null,
        "publishedAt": null,
        "updatedAt": "2029-12-01T08:00:00.000Z",
        "createdVia": "api",
        "createdByAgent": null,
        "needsApproval": false,
        "targets": []
    });
    if let (Value::Object(p), Value::Object(o)) = (&mut p, over) {
        p.extend(o);
    }
    p
}

pub fn account(id: &str) -> Value {
    json!({
        "id": id,
        "network": "x",
        "username": "shipper",
        "displayName": "Shipper",
        "avatarUrl": null,
        "status": "active",
        "tokenExpiresAt": null,
        "connectedAt": "2026-11-01T10:00:00.000Z",
        "x": { "subscription": null, "longPosts": "auto", "allowsLongPosts": null },
        "postingTimes": null
    })
}

pub fn settings(timezone: &str) -> Value {
    json!({
        "timezone": timezone,
        "locale": "en",
        "latePolicy": "2h",
        "linkedinThreads": "combine",
        "defaultNetworks": null,
        "approvalMode": "auto"
    })
}

pub fn media(id: &str, mime: &str, size: u64, alt: Option<&str>) -> Value {
    json!({ "id": id, "mime": mime, "size": size, "alt": alt })
}
