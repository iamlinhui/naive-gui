//! 连通性测试(DESIGN.md §7.6):L1 本地 TCP + L2 端到端隧道。

use std::error::Error as StdError;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use tokio::net::TcpStream;

use crate::error::CmdResult;
use crate::process::manager::{parse_local_socket_addr, ListenEndpoint};

const PROBE_URLS: [&str; 2] = [
    "https://cp.cloudflare.com/generate_204",
    "https://www.gstatic.com/generate_204",
];
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, serde::Serialize)]
// 同 RuntimeState:rename_all 管变体名(Ok→ok,LocalTcpFail→local-tcp-fail),
// rename_all_fields 管字段名(latency_ms→latencyMs)。缺一不可。
#[serde(
    tag = "result",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum TestResult {
    Ok { latency_ms: u64 },
    LocalTcpFail,
    ProxyHandshakeFail,
    TunnelError { detail: String },
    Timeout,
}

fn encode_userinfo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.as_bytes() {
        let safe = matches!(
            *b,
            b'A'..=b'Z'
                | b'a'..=b'z'
                | b'0'..=b'9'
                | b'-'
                | b'.'
                | b'_'
                | b'~'
                | b'!'
                | b'$'
                | b'&'
                | b'\''
                | b'('
                | b')'
                | b'*'
                | b'+'
                | b','
                | b';'
                | b'='
        );
        if safe {
            out.push(*b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// 构造本地代理 URL:
/// - socks 使用 socks5h:// 强制由远端代理做 DNS 解析,避免本地 DNS 污染/慢解析导致假失败;
/// - http 使用 http://,配合 https:// 探测地址强制走 HTTP CONNECT 隧道(naive 不支持明文转发);
/// - 自动为 IPv6 地址补方括号,并透传本地入站 auth。
pub fn build_proxy_url(endpoint: &ListenEndpoint) -> Result<String, String> {
    let scheme = match endpoint.proto.as_str() {
        "socks" => "socks5h",
        "http" => "http",
        other => return Err(format!("不支持用于连通性测试的协议: {other}")),
    };
    let sock = parse_local_socket_addr(&endpoint.addr, endpoint.port)
        .ok_or_else(|| format!("无效监听地址: {}:{}", endpoint.addr, endpoint.port))?;
    let auth_prefix = match endpoint.auth.as_ref() {
        Some(a) if !a.user.is_empty() => {
            format!(
                "{}:{}@",
                encode_userinfo(&a.user),
                encode_userinfo(&a.pass)
            )
        }
        _ => String::new(),
    };
    Ok(format!("{scheme}://{auth_prefix}{sock}"))
}

/// 仅从 L1 已通过的端点中选择 L2 测试目标(优先 socks,其次 http)
pub fn select_l2_target<'a>(
    listen: &'a [ListenEndpoint],
    l1: &[EndpointResult],
) -> Option<&'a ListenEndpoint> {
    let is_ok = |idx: usize| l1.get(idx).map(|r| r.ok).unwrap_or(false);
    listen
        .iter()
        .enumerate()
        .find(|(i, l)| is_ok(*i) && l.proto == "socks")
        .or_else(|| {
            listen
                .iter()
                .enumerate()
                .find(|(i, l)| is_ok(*i) && l.proto == "http")
        })
        .map(|(_, l)| l)
}

fn format_error_chain(err: &dyn StdError) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    while let Some(src) = cur {
        let s = src.to_string();
        if !parts.last().map(|p| p == &s).unwrap_or(false) {
            parts.push(s);
        }
        cur = src.source();
    }
    parts.join(": ")
}

pub fn classify_error(is_timeout: bool, detail: &str) -> TestResult {
    let lower = detail.to_lowercase();
    if lower.contains("socks")
        || (lower.contains("proxy") && lower.contains("handshake"))
        || lower.contains("407")
        || lower.contains("authentication")
    {
        TestResult::ProxyHandshakeFail
    } else if is_timeout || lower.contains("timed out") {
        TestResult::Timeout
    } else {
        TestResult::TunnelError {
            detail: detail.to_string(),
        }
    }
}

/// L1:本地端口 TCP 探测
pub async fn tcp_probe(addr: &str, port: u16) -> bool {
    let Some(sock) = parse_local_socket_addr(addr, port) else {
        return false;
    };
    tokio::time::timeout(Duration::from_millis(1500), TcpStream::connect(sock))
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
}

/// L2:通过本地 SOCKS5h/HTTP CONNECT 代理请求 HTTPS generate_204(含冷启动单次重试)
pub async fn end_to_end(endpoint: &ListenEndpoint) -> TestResult {
    use reqwest::Proxy;

    let proxy_url = match build_proxy_url(endpoint) {
        Ok(u) => u,
        Err(detail) => return TestResult::TunnelError { detail },
    };

    let proxy = match Proxy::all(&proxy_url) {
        Ok(p) => p,
        Err(e) => {
            return TestResult::TunnelError {
                detail: format_error_chain(&e),
            }
        }
    };

    let client = match reqwest::Client::builder()
        .proxy(proxy)
        .timeout(PROBE_TIMEOUT)
        .danger_accept_invalid_certs(false)
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return TestResult::TunnelError {
                detail: format_error_chain(&e),
            }
        }
    };

    let mut last_err = TestResult::Timeout;
    for (idx, url) in PROBE_URLS.iter().enumerate() {
        let t0 = Instant::now();
        let resp = client.get(*url).timeout(PROBE_TIMEOUT).send().await;
        let latency = t0.elapsed().as_millis() as u64;

        match resp {
            Ok(r) => {
                let status = r.status().as_u16();
                // 任意 HTTP 状态都算隧道通(§7.6:204 之外的 3xx/200 也证明链路可用)
                if status > 0 {
                    return TestResult::Ok {
                        latency_ms: latency,
                    };
                }
                last_err = TestResult::TunnelError {
                    detail: format!("HTTP {status} via tunnel"),
                };
            }
            Err(e) => {
                let detail = format_error_chain(&e);
                last_err = classify_error(e.is_timeout(), &detail);
                if matches!(last_err, TestResult::ProxyHandshakeFail) {
                    return last_err;
                }
            }
        }

        if idx == 0 {
            // 冷启动抖动/首包握手未稳定时短暂退避后换备用探测地址重试一次
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
    }

    last_err
}

async fn probe_all_l1(listen: &[ListenEndpoint]) -> Vec<EndpointResult> {
    let mut results = Vec::with_capacity(listen.len());
    for l in listen {
        let ok = tcp_probe(&l.addr, l.port).await;
        results.push(EndpointResult {
            proto: l.proto.clone(),
            port: l.port,
            ok,
        });
    }
    results
}

/// 组合测试入口
pub async fn run_test(listen: Vec<ListenEndpoint>) -> CmdResult<TestReport> {
    // L1:全部 listen 端口;若首次全失败,短暂等待 250ms 复测一次规避刚启动的毫秒级竞态
    let mut l1 = probe_all_l1(&listen).await;
    if !listen.is_empty() && !l1.iter().any(|e| e.ok) {
        tokio::time::sleep(Duration::from_millis(250)).await;
        l1 = probe_all_l1(&listen).await;
    }

    let l2 = if let Some(target) = select_l2_target(&listen, &l1) {
        Some(end_to_end(target).await)
    } else if l1.iter().any(|e| e.ok) {
        Some(TestResult::TunnelError {
            detail: "无可用的 socks 或 http 监听端点".into(),
        })
    } else {
        Some(TestResult::LocalTcpFail)
    };

    Ok(TestReport { l1, l2 })
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct EndpointResult {
    pub proto: String,
    pub port: u16,
    pub ok: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct TestReport {
    pub l1: Vec<EndpointResult>,
    pub l2: Option<TestResult>,
}

#[cfg(test)]
mod wire_format_tests {
    use super::*;
    use crate::process::manager::ListenAuth;

    /// 契约测试:TestResult/TestReport 的 JSON 形状必须与 src/lib/ipc.ts 逐字对齐
    ///(历史事故:变体名序列化成 "Ok"/"LocalTcpFail",前端判别 r.result === "ok" 永假)。
    #[test]
    fn test_result_matches_ipc_ts() {
        let cases: Vec<(TestResult, &str)> = vec![
            (
                TestResult::Ok { latency_ms: 42 },
                r#"{"result":"ok","latencyMs":42}"#,
            ),
            (TestResult::LocalTcpFail, r#"{"result":"local-tcp-fail"}"#),
            (
                TestResult::ProxyHandshakeFail,
                r#"{"result":"proxy-handshake-fail"}"#,
            ),
            (
                TestResult::TunnelError { detail: "x".into() },
                r#"{"result":"tunnel-error","detail":"x"}"#,
            ),
            (TestResult::Timeout, r#"{"result":"timeout"}"#),
        ];
        for (t, expected) in cases {
            assert_eq!(serde_json::to_string(&t).unwrap(), expected);
        }
    }

    #[test]
    fn test_report_matches_ipc_ts() {
        let r = TestReport {
            l1: vec![EndpointResult {
                proto: "socks".into(),
                port: 3080,
                ok: true,
            }],
            l2: Some(TestResult::Ok { latency_ms: 7 }),
        };
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"l1":[{"proto":"socks","port":3080,"ok":true}],"l2":{"result":"ok","latencyMs":7}}"#
        );
    }

    #[test]
    fn build_proxy_url_uses_socks5h_ipv6_and_auth() {
        let ep_socks = ListenEndpoint {
            proto: "socks".into(),
            addr: "::".into(),
            port: 1080,
            auth: Some(ListenAuth {
                user: "u:1".into(),
                pass: "p@ss".into(),
            }),
        };
        assert_eq!(
            build_proxy_url(&ep_socks).unwrap(),
            "socks5h://u%3A1:p%40ss@[::1]:1080"
        );

        let ep_http = ListenEndpoint {
            proto: "http".into(),
            addr: "0.0.0.0".into(),
            port: 8080,
            auth: None,
        };
        assert_eq!(
            build_proxy_url(&ep_http).unwrap(),
            "http://127.0.0.1:8080"
        );
    }

    #[test]
    fn select_l2_target_skips_failed_l1_endpoints() {
        let listen = vec![
            ListenEndpoint {
                proto: "socks".into(),
                addr: "127.0.0.1".into(),
                port: 1080,
                auth: None,
            },
            ListenEndpoint {
                proto: "http".into(),
                addr: "127.0.0.1".into(),
                port: 8080,
                auth: None,
            },
        ];
        let l1 = vec![
            EndpointResult {
                proto: "socks".into(),
                port: 1080,
                ok: false,
            },
            EndpointResult {
                proto: "http".into(),
                port: 8080,
                ok: true,
            },
        ];
        let picked = select_l2_target(&listen, &l1).unwrap();
        assert_eq!(picked.proto, "http");
        assert_eq!(picked.port, 8080);
    }

    #[test]
    fn classify_error_is_case_insensitive() {
        assert!(matches!(
            classify_error(false, "SOCKS5 handshake failed"),
            TestResult::ProxyHandshakeFail
        ));
        assert!(matches!(
            classify_error(false, "Proxy Authentication Required (407)"),
            TestResult::ProxyHandshakeFail
        ));
        assert!(matches!(
            classify_error(true, "operation timed out"),
            TestResult::Timeout
        ));
        assert!(matches!(
            classify_error(false, "connection reset by peer"),
            TestResult::TunnelError { .. }
        ));
    }
}
