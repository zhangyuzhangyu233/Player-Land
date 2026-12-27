//! Shared by the settings validator and the standalone WinHTTP worker.
pub const OFFLINE: &str = "windows-offline";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiProtocol {
    WindowsOffline,
    DeepSeekAsr,
    Gemini,
    ChatCompletionsAudio,
    OpenAiMultipart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub url: String,
    pub protocol: ApiProtocol,
    pub local: bool,
}

pub fn resolve(raw: &str, model: &str, key: &str) -> Result<Endpoint, &'static str> {
    let raw = raw.trim();
    if raw == OFFLINE {
        return Ok(Endpoint {
            url: OFFLINE.into(),
            protocol: ApiProtocol::WindowsOffline,
            local: true,
        });
    }
    let (scheme, rest) = raw
        .split_once("://")
        .filter(|(scheme, _)| matches!(*scheme, "https" | "http"))
        .ok_or("请填写以 https:// 或 http:// 开头的 API 地址")?;
    if rest.contains(['#', '\\'])
        || rest.contains(char::is_whitespace)
        || rest.contains(char::is_control)
    {
        return Err("请检查地址中的空格、反斜杠或片段标记");
    }
    let (base, query) = rest.split_at(rest.find('?').unwrap_or(rest.len()));
    let (authority, path) = base.split_at(base.find('/').unwrap_or(base.len()));
    let path = path.trim_end_matches('/');
    let (host, suffix) = if authority.starts_with('[') {
        let end = authority.find(']').ok_or("IPv6 地址格式不正确")?;
        authority[1..end]
            .parse::<std::net::Ipv6Addr>()
            .map_err(|_| "IPv6 地址格式不正确")?;
        authority.split_at(end + 1)
    } else {
        authority.split_at(authority.find(':').unwrap_or(authority.len()))
    };
    if host.is_empty() || authority.contains('@') {
        return Err("请填写有效的 API 主机名，密钥请填在 API Key 中");
    }
    if !suffix.is_empty()
        && suffix
            .strip_prefix(':')
            .and_then(|s| s.parse::<u16>().ok())
            .is_none_or(|port| port == 0)
    {
        return Err("API 端口号无效");
    }
    let host = host.to_ascii_lowercase();
    let local = matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]");
    let mut origin = format!("{scheme}://{authority}");
    let lower = path.to_ascii_lowercase();
    let (protocol, route) = if host == "api.deepseek.com" {
        if scheme != "https" {
            return Err("DeepSeek 官方接口请使用 https://api.deepseek.com");
        }
        // Also repair the legacy OpenAI path passed by older Player Land builds.
        (ApiProtocol::DeepSeekAsr, "/v1/tools/asr".to_owned())
    } else if lower.ends_with("/tools/asr") {
        (ApiProtocol::DeepSeekAsr, path.to_owned())
    } else if lower.ends_with("/chat/completions") {
        (ApiProtocol::ChatCompletionsAudio, path.to_owned())
    } else if lower.ends_with("/transcriptions") {
        (ApiProtocol::OpenAiMultipart, path.to_owned())
    } else if host == "generativelanguage.googleapis.com"
        || host == "aiplatform.googleapis.com"
        || lower.ends_with(":generatecontent")
    {
        let model = model.trim().trim_start_matches("models/");
        if model.contains(['/', '?', '#', '\\']) || model.contains(char::is_whitespace) {
            return Err("请填写 Gemini 模型名称，不要粘贴完整地址");
        }
        let route = if key.trim().starts_with("AQ.") && host == "generativelanguage.googleapis.com"
        {
            origin = "https://aiplatform.googleapis.com".into();
            format!("/v1/publishers/google/models/{model}:generateContent")
        } else if lower.ends_with(":generatecontent") {
            path.replace("{model}", model)
        } else if lower.ends_with("/models") {
            format!("{path}/{model}:generateContent")
        } else if host == "aiplatform.googleapis.com" {
            let prefix = if path.is_empty() { "/v1" } else { path };
            format!("{prefix}/publishers/google/models/{model}:generateContent")
        } else {
            let prefix = if path.is_empty() { "/v1beta" } else { path };
            format!("{prefix}/models/{model}:generateContent")
        };
        (ApiProtocol::Gemini, route)
    } else {
        let route = if host == "api.groq.com" && matches!(path, "" | "/v1" | "/openai") {
            "/openai/v1/audio/transcriptions".to_owned()
        } else if lower.ends_with("/audio") {
            format!("{path}/transcriptions")
        } else if lower.ends_with("/v1") || lower.ends_with("/v4") {
            format!("{path}/audio/transcriptions")
        } else {
            format!("{path}/v1/audio/transcriptions")
        };
        (ApiProtocol::OpenAiMultipart, route)
    };
    Ok(Endpoint {
        url: format!("{origin}{route}{query}"),
        protocol,
        local,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrects_old_paths_and_preserves_custom_routes() {
        for suffix in [
            "",
            "/v1/",
            "/v1/audio/transcriptions",
            "/chat/completions",
            "/v1/tools/asr",
        ] {
            let ep = resolve(
                &format!("https://api.deepseek.com{suffix}"),
                "deepseek-flash",
                "",
            )
            .unwrap();
            assert_eq!(ep.protocol, ApiProtocol::DeepSeekAsr);
            assert_eq!(ep.url, "https://api.deepseek.com/v1/tools/asr");
        }
        for (base, expected) in [
            (
                "https://api.groq.com",
                "https://api.groq.com/openai/v1/audio/transcriptions",
            ),
            (
                "https://proxy.test/v1?api-version=1",
                "https://proxy.test/v1/audio/transcriptions?api-version=1",
            ),
            (
                "https://api.openai.com/v1/audio/",
                "https://api.openai.com/v1/audio/transcriptions",
            ),
        ] {
            let ep = resolve(base, "whisper-1", "").unwrap();
            assert_eq!(ep.url, expected);
            assert_eq!(resolve(&ep.url, "whisper-1", "").unwrap(), ep);
        }
        assert!(resolve("http://[::1]:8080", "", "").unwrap().local);
        assert!(
            !resolve("https://localhost.example/?host=api.deepseek.com", "", "")
                .unwrap()
                .local
        );
        assert!(resolve("https://api.deepseek.com@other.test", "", "").is_err());
    }
}
