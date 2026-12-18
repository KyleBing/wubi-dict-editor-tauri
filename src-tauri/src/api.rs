use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::{persist_renewed_token, resolve_base_url, AppConfig};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiResponse {
    pub success: bool,
    pub message: String,
    pub data: Value,
    pub conflict: bool,
    pub renewed_config: Option<AppConfig>,
}

fn api_url(base_url: &str, path: &str) -> String {
    let resolved = resolve_base_url(base_url);
    format!("{resolved}{}", path.trim_start_matches('/'))
}

fn extract_token(user_info: Option<&Value>) -> Option<String> {
    user_info
        .and_then(|v| v.get("token"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

pub async fn request_json(
    client: &Client,
    method: Method,
    base_url: &str,
    path: &str,
    user_info: Option<&Value>,
    query: Option<&[(String, String)]>,
    body: Option<&Value>,
) -> Result<ApiResponse, ApiResponse> {
    let url = api_url(base_url, path);
    let mut req = client.request(method, &url);
    if let Some(token) = extract_token(user_info) {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    if let Some(q) = query {
        req = req.query(q);
    }
    if let Some(b) = body {
        req = req.json(b);
    }

    let resp = req.send().await.map_err(|e| ApiResponse {
        success: false,
        message: format!("网络请求失败：{e}"),
        data: Value::Null,
        conflict: false,
        renewed_config: None,
    })?;

    let status = resp.status();
    let renewed_token = resp
        .headers()
        .get("x-access-token")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let text = resp.text().await.unwrap_or_default();

    let renewed_config = renewed_token
        .as_deref()
        .and_then(persist_renewed_token);

    let parsed: Value = serde_json::from_str(&text).map_err(|_| ApiResponse {
        success: false,
        message: if status.as_u16() != 200 {
            format!("接口不可用（HTTP {}），请到「配置 → 同步」检查请求地址", status.as_u16())
        } else {
            "返回内容无法解析，请检查请求地址".to_string()
        },
        data: Value::Null,
        conflict: false,
        renewed_config: renewed_config.clone(),
    })?;

    let success = parsed.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
    let message = parsed
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or(if success { "成功" } else { "请求失败" })
        .to_string();
    let data = parsed.get("data").cloned().unwrap_or(Value::Null);
    let conflict = data.get("conflict").and_then(|v| v.as_bool()).unwrap_or(false);

    let out = ApiResponse {
        success,
        message,
        data,
        conflict,
        renewed_config,
    };

    if success {
        Ok(out)
    } else {
        Err(out)
    }
}

pub async fn login(
    client: &Client,
    base_url: &str,
    email: &str,
    password: &str,
    long_lived: bool,
) -> Result<ApiResponse, ApiResponse> {
    let device_name = hostname::get()
        .map(|h| h.to_string_lossy().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let body = json!({
        "email": email,
        "password": password,
        "long_lived": long_lived,
        "client": "wubi-dict-editor",
        "device_name": device_name,
    });
    request_json(client, Method::POST, base_url, "user/login", None, None, Some(&body)).await
}
