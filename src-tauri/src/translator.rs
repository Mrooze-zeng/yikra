use crate::config::AppConfig;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationResult {
    pub source_text: String,
    pub translated_text: String,
    pub detected_lang: String,
    pub target_lang: String,
    pub engine: String,
}

fn http_client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .timeout(Duration::from_secs(20))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
                .build()
                .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn guess_script_lang(text: &str, target_lang: &str) -> &'static str {
    let mut has_kana = false;
    let mut has_hangul = false;
    let mut has_cjk = false;
    for c in text.chars() {
        if ('\u{3040}'..='\u{30FF}').contains(&c) {
            has_kana = true;
        } else if ('\u{AC00}'..='\u{D7AF}').contains(&c) {
            has_hangul = true;
        } else if ('\u{4E00}'..='\u{9FFF}').contains(&c) {
            has_cjk = true;
        }
    }
    if has_kana {
        "ja"
    } else if has_hangul {
        "ko"
    } else if has_cjk {
        if target_lang.starts_with("zh") {
            "en"
        } else {
            "zh-CN"
        }
    } else {
        "en"
    }
}

fn normalize_lang_for_mymemory(lang: &str) -> &str {
    match lang {
        "zh-CN" | "zh" => "zh-CN",
        "zh-TW" => "zh-TW",
        "auto" => "autodetect",
        other => other,
    }
}

fn normalize_lang_for_edge(lang: &str) -> &str {
    match lang {
        "zh-CN" | "zh" => "zh-Hans",
        "zh-TW" => "zh-Hant",
        "auto" => "",
        other => other,
    }
}

async fn get_edge_auth_token(force_refresh: bool) -> Result<String, String> {
    static TOKEN_CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    let cache = TOKEN_CACHE.get_or_init(|| Mutex::new(None));

    if !force_refresh {
        if let Ok(guard) = cache.lock() {
            if let Some((tok, fetched_at)) = guard.as_ref() {
                if fetched_at.elapsed() < Duration::from_secs(8 * 60) {
                    return Ok(tok.clone());
                }
            }
        }
    }

    let client = http_client()?;
    let resp = client
        .get("https://edge.microsoft.com/translate/auth")
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("Edge 授权请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Edge 授权返回状态码: {}", resp.status()));
    }

    let token = resp
        .text()
        .await
        .map_err(|e| format!("读取 Edge 授权失败: {e}"))?
        .trim()
        .to_string();

    if token.is_empty() || token.len() > 8192 || token.chars().any(|c| c.is_control()) {
        return Err("Edge 授权令牌异常".to_string());
    }

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((token.clone(), Instant::now()));
    }
    Ok(token)
}

/// Microsoft Edge 免费翻译接口（中国大陆直连友好、免 Key、高准确率）
async fn translate_edge(
    text: &str,
    source_lang: &str,
    target_lang: &str,
) -> Result<TranslationResult, String> {
    let client = http_client()?;
    let from = normalize_lang_for_edge(if source_lang.is_empty() {
        "auto"
    } else {
        source_lang
    });
    let to = normalize_lang_for_edge(target_lang);
    let url = if from.is_empty() {
        format!(
            "https://api-edge.cognitive.microsofttranslator.com/translate?api-version=3.0&to={}",
            urlencoding::encode(to)
        )
    } else {
        format!(
            "https://api-edge.cognitive.microsofttranslator.com/translate?api-version=3.0&from={}&to={}",
            urlencoding::encode(from),
            urlencoding::encode(to)
        )
    };

    let payload = json!([{ "Text": text }]);
    let mut token = get_edge_auth_token(false).await?;
    let mut resp = client
        .post(&url)
        .timeout(Duration::from_secs(8))
        .bearer_auth(&token)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Edge 翻译请求失败: {e}"))?;

    if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        token = get_edge_auth_token(true).await?;
        resp = client
            .post(&url)
            .timeout(Duration::from_secs(8))
            .bearer_auth(&token)
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Edge 翻译重试失败: {e}"))?;
    }

    if !resp.status().is_success() {
        return Err(format!("Edge 翻译返回状态码: {}", resp.status()));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 Edge 翻译响应失败: {e}"))?;

    let translated = body
        .pointer("/0/translations/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if translated.is_empty() {
        return Err("Edge 翻译未返回有效文本".to_string());
    }

    let detected_lang = body
        .pointer("/0/detectedLanguage/language")
        .and_then(|v| v.as_str())
        .unwrap_or(if source_lang.is_empty() { "auto" } else { source_lang })
        .to_string();

    Ok(TranslationResult {
        source_text: text.to_string(),
        translated_text: translated,
        detected_lang,
        target_lang: target_lang.to_string(),
        engine: "edge".to_string(),
    })
}

/// Google Web 免费翻译接口（免 Key；短超时防国内网络久等，主接口 429 时自动切换 clients5 备用端点）
async fn translate_google(
    text: &str,
    source_lang: &str,
    target_lang: &str,
) -> Result<TranslationResult, String> {
    let client = http_client()?;
    let sl = if source_lang.is_empty() {
        "auto"
    } else {
        source_lang
    };
    let encoded = urlencoding::encode(text);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t&q={}",
        sl, target_lang, encoded
    );

    let first_err = match client.get(&url).timeout(Duration::from_secs(4)).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
            Ok(body) => {
                let mut translated = String::new();
                if let Some(sentences) = body.get(0).and_then(|v| v.as_array()) {
                    for part in sentences {
                        if let Some(seg) = part.get(0).and_then(|v| v.as_str()) {
                            translated.push_str(seg);
                        }
                    }
                }
                if !translated.trim().is_empty() {
                    let detected_lang = body
                        .get(2)
                        .and_then(|v| v.as_str())
                        .unwrap_or(sl)
                        .to_string();
                    return Ok(TranslationResult {
                        source_text: text.to_string(),
                        translated_text: translated,
                        detected_lang,
                        target_lang: target_lang.to_string(),
                        engine: "google".to_string(),
                    });
                }
                "Google 翻译未返回有效文本".to_string()
            }
            Err(e) => format!("解析 Google 翻译响应失败: {e}"),
        },
        Ok(resp) => format!("Google 翻译返回状态码: {}", resp.status()),
        Err(e) => format!("Google 翻译请求失败: {e}"),
    };

    // 主端点限流（如 429）时切换 clients5 dict-chrome-ex 备用通道
    let backup_url = format!(
        "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl={}&tl={}&q={}",
        sl, target_lang, encoded
    );
    let backup_resp = client
        .get(&backup_url)
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map_err(|_| first_err.clone())?;
    if !backup_resp.status().is_success() {
        return Err(first_err);
    }
    let body: Value = backup_resp.json().await.map_err(|_| first_err.clone())?;

    let (translated, detected_lang) = if let Some(arr) = body.as_array() {
        if let Some(first) = arr.first() {
            if let Some(pair) = first.as_array() {
                let t = pair.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
                let d = pair.get(1).and_then(|v| v.as_str()).unwrap_or(sl).to_string();
                (t, d)
            } else if let Some(s) = first.as_str() {
                (s.to_string(), sl.to_string())
            } else {
                (String::new(), sl.to_string())
            }
        } else {
            (String::new(), sl.to_string())
        }
    } else {
        (String::new(), sl.to_string())
    };

    if translated.trim().is_empty() {
        return Err(first_err);
    }

    Ok(TranslationResult {
        source_text: text.to_string(),
        translated_text: translated,
        detected_lang,
        target_lang: target_lang.to_string(),
        engine: "google".to_string(),
    })
}

async fn request_mymemory_once(
    text: &str,
    sl: &str,
    tl: &str,
) -> Result<(String, String), String> {
    let client = http_client()?;
    let pair = format!("{}|{}", sl, tl);
    let encoded = urlencoding::encode(text);
    let url = format!(
        "https://api.mymemory.translated.net/get?q={}&langpair={}",
        encoded,
        urlencoding::encode(&pair)
    );

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("MyMemory 请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("MyMemory 返回状态码: {}", resp.status()));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 MyMemory 响应失败: {e}"))?;

    let translated = body
        .pointer("/responseData/translatedText")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let upper = translated.to_uppercase();
    if translated.is_empty()
        || upper.contains("PLEASE SELECT TWO DISTINCT LANGUAGES")
        || upper.contains("QUERY LENGTH LIMIT EXCEEDED")
        || upper.contains("MYMEMORY WARNING")
        || upper.contains("INVALID LANGUAGE PAIR")
    {
        return Err(format!("MyMemory 返回异常: {translated}"));
    }

    let detected = body
        .pointer("/responseData/detectedLanguage")
        .and_then(|v| v.as_str())
        .unwrap_or(sl)
        .to_string();

    Ok((translated, detected))
}

/// 按换行/句号/空格安全切分长文本，每段不超过 max_chars 个字符。
fn split_text_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut remaining = text;
    while !remaining.is_empty() {
        let total = remaining.chars().count();
        if total <= max_chars {
            chunks.push(remaining.to_string());
            break;
        }
        let hard_byte = remaining
            .char_indices()
            .nth(max_chars)
            .map(|(idx, _)| idx)
            .unwrap_or(remaining.len());
        let window = &remaining[..hard_byte];
        let split_byte = window
            .rfind('\n')
            .or_else(|| window.rfind('.'))
            .or_else(|| window.rfind('。'))
            .or_else(|| window.rfind(' '))
            .map(|idx| idx + 1)
            .filter(|&idx| idx > hard_byte / 3)
            .unwrap_or(hard_byte);
        let piece = &remaining[..split_byte];
        if !piece.trim().is_empty() {
            chunks.push(piece.to_string());
        }
        remaining = &remaining[split_byte..];
    }
    chunks
}

/// MyMemory 免费翻译接口（免 Key，自动按 450 字符分段以绕过 500 字符上限；autodetect 失败时按字符集兜底重试）
async fn translate_mymemory(
    text: &str,
    source_lang: &str,
    target_lang: &str,
) -> Result<TranslationResult, String> {
    let normalized_src = normalize_lang_for_mymemory(if source_lang.is_empty() {
        "auto"
    } else {
        source_lang
    });
    let tl = normalize_lang_for_mymemory(target_lang);

    let chunks = split_text_chunks(text, 450);
    let mut translated_parts = Vec::with_capacity(chunks.len());
    let mut detected_lang = String::new();

    for chunk in chunks {
        let result = match request_mymemory_once(&chunk, normalized_src, tl).await {
            Ok(ok) => ok,
            Err(first_err) if normalized_src == "autodetect" => {
                let guessed = guess_script_lang(&chunk, tl);
                if guessed == tl {
                    return Err(first_err);
                }
                request_mymemory_once(&chunk, guessed, tl)
                    .await
                    .map_err(|_| first_err)?
            }
            Err(err) => return Err(err),
        };
        if detected_lang.is_empty() {
            detected_lang = if result.1 == "autodetect" {
                source_lang.to_string()
            } else {
                result.1
            };
        }
        translated_parts.push(result.0);
    }

    Ok(TranslationResult {
        source_text: text.to_string(),
        translated_text: translated_parts.join(" "),
        detected_lang,
        target_lang: target_lang.to_string(),
        engine: "mymemory".to_string(),
    })
}

fn extract_url_host(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    if let Some(ipv6) = host_port.strip_prefix('[') {
        ipv6.split(']').next()
    } else {
        host_port.split(':').next()
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "::1")
}

/// 校验用户配置的 OpenAI 兼容接口 Base URL：
/// - 禁止空白与控制字符
/// - 非本地地址必须使用 `https://`，防止 API Key 明文传输
/// - 本地回环地址（精确匹配 `localhost` / `127.0.0.1` / `[::1]`）允许 `http://`
fn validate_api_base_url(raw: &str) -> Result<(String, bool), String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("接口 Base URL 不能为空".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("接口 Base URL 不能包含空白或控制字符".to_string());
    }
    let host = extract_url_host(trimmed)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "接口 Base URL 必须以 https:// 或本地 http:// 开头".to_string())?;
    let is_local = is_loopback_host(host);
    if trimmed.starts_with("http://") && !is_local {
        return Err("非本地接口必须使用 https://，以防止 API Key 明文传输".to_string());
    }
    Ok((trimmed.to_string(), is_local))
}

/// OpenAI 兼容文本翻译接口
async fn translate_openai_text(
    cfg: &AppConfig,
    text: &str,
    source_lang: &str,
    target_lang: &str,
) -> Result<TranslationResult, String> {
    let (base, is_local) = validate_api_base_url(&cfg.ocr_base_url)?;
    if cfg.ocr_api_key.trim().is_empty() && !is_local {
        return Err("未配置 API Key，请先在设置中填写 OpenAI 兼容 API Key".to_string());
    }

    let client = http_client()?;
    let url = format!("{}/chat/completions", base);

    let system_prompt = format!(
        "你是一位专业翻译助手。请将用户输入从 {} 翻译为 {}。只输出译文，不要添加额外解释。",
        if source_lang == "auto" {
            "自动检测语言"
        } else {
            source_lang
        },
        target_lang
    );

    let payload = json!({
        "model": cfg.ocr_model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": text }
        ]
    });

    let resp = client
        .post(&url)
        .bearer_auth(cfg.ocr_api_key.trim())
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("OpenAI 兼容接口请求失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let detail = resp.text().await.unwrap_or_default();
        return Err(format!("接口返回错误 {status}: {detail}"));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析接口响应失败: {e}"))?;

    let translated = body
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if translated.is_empty() {
        return Err("接口未返回译文内容".to_string());
    }

    Ok(TranslationResult {
        source_text: text.to_string(),
        translated_text: translated,
        detected_lang: source_lang.to_string(),
        target_lang: target_lang.to_string(),
        engine: "openai".to_string(),
    })
}

/// 统一文本翻译入口：根据配置选择引擎，Google 失败时自动兜底 MyMemory。
pub async fn translate_text(
    cfg: &AppConfig,
    text: &str,
    source_lang: &str,
    target_lang: &str,
    engine_override: Option<&str>,
) -> Result<TranslationResult, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("待翻译文本为空".to_string());
    }

    let engine = engine_override.unwrap_or(cfg.text_engine.as_str());
    match engine {
        "edge" => match translate_edge(trimmed, source_lang, target_lang).await {
            Ok(res) => Ok(res),
            Err(edge_err) => translate_mymemory(trimmed, source_lang, target_lang)
                .await
                .map_err(|mm_err| format!("Edge 失败（{edge_err}），MyMemory 也失败（{mm_err}）")),
        },
        "mymemory" => match translate_mymemory(trimmed, source_lang, target_lang).await {
            Ok(res) => Ok(res),
            Err(mm_err) => translate_edge(trimmed, source_lang, target_lang)
                .await
                .map_err(|edge_err| format!("MyMemory 失败（{mm_err}），Edge 也失败（{edge_err}）")),
        },
        "openai" => translate_openai_text(cfg, trimmed, source_lang, target_lang).await,
        _ => match translate_google(trimmed, source_lang, target_lang).await {
            Ok(res) => Ok(res),
            Err(google_err) => match translate_edge(trimmed, source_lang, target_lang).await {
                Ok(res) => Ok(res),
                Err(edge_err) => translate_mymemory(trimmed, source_lang, target_lang)
                    .await
                    .map_err(|mm_err| {
                        format!(
                            "Google 失败（{google_err}），Edge 失败（{edge_err}），MyMemory 也失败（{mm_err}）"
                        )
                    }),
            },
        },
    }
}

/// 使用 OpenAI 兼容视觉大模型识别截图文字并直接翻译。
pub async fn ocr_and_translate_image(
    cfg: &AppConfig,
    image_base64: &str,
    target_lang: &str,
) -> Result<TranslationResult, String> {
    let (base, is_local) = validate_api_base_url(&cfg.ocr_base_url)?;
    if cfg.ocr_api_key.trim().is_empty() && !is_local {
        return Err(
            "截图 OCR 需要配置视觉大模型 API Key，请前往主界面“设置”中填写 Base URL、API Key 和 Model（如 gpt-4o-mini / qwen-vl-plus）。"
                .to_string(),
        );
    }

    let client = http_client()?;
    let url = format!("{}/chat/completions", base);

    let prompt = format!(
        "请识别图片中的所有文字，并将其准确翻译为 {}。\n\
         请严格按以下 JSON 格式返回，不要包含 Markdown 代码块或任何多余文字：\n\
         {{\"sourceText\": \"识别出的原文\", \"translatedText\": \"翻译后的译文\", \"detectedLang\": \"原文语言代码如 en/ja/zh-CN\"}}",
        target_lang
    );

    let payload = json!({
        "model": cfg.ocr_model,
        "temperature": 0.1,
        "messages": [
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": prompt },
                    {
                        "type": "image_url",
                        "image_url": {
                            "url": format!("data:image/png;base64,{}", image_base64)
                        }
                    }
                ]
            }
        ]
    });

    let resp = client
        .post(&url)
        .bearer_auth(cfg.ocr_api_key.trim())
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("视觉 OCR 请求失败: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let detail = resp.text().await.unwrap_or_default();
        return Err(format!("视觉 OCR 返回错误 {status}: {detail}"));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析视觉 OCR 响应失败: {e}"))?;

    let raw_content = body
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    if raw_content.is_empty() {
        return Err("视觉模型未返回内容".to_string());
    }

    // 去除可能存在的 ```json ... ``` 包裹
    let cleaned = raw_content
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    if let Ok(parsed) = serde_json::from_str::<Value>(cleaned) {
        let source_text = parsed
            .get("sourceText")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let translated_text = parsed
            .get("translatedText")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let detected_lang = parsed
            .get("detectedLang")
            .and_then(|v| v.as_str())
            .unwrap_or("auto")
            .to_string();

        if !translated_text.is_empty() || !source_text.is_empty() {
            return Ok(TranslationResult {
                source_text,
                translated_text,
                detected_lang,
                target_lang: target_lang.to_string(),
                engine: format!("vision:{}", cfg.ocr_model),
            });
        }
    }

    // 如果模型未严格按 JSON 返回，则退回纯文本展示
    Ok(TranslationResult {
        source_text: "[截图识别结果]".to_string(),
        translated_text: cleaned.to_string(),
        detected_lang: "auto".to_string(),
        target_lang: target_lang.to_string(),
        engine: format!("vision:{}", cfg.ocr_model),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyOption {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageNote {
    pub term: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyResult {
    pub summary: String,
    pub suggestions: Vec<ReplyOption>,
    pub usage_notes: Vec<UsageNote>,
    pub is_ai: bool,
    pub fallback_reason: Option<String>,
}

fn build_fallback_replies(text: &str, translated_summary: String) -> ReplyResult {
    let lower = text.to_ascii_lowercase();
    let (suggestions, usage_notes) = if lower.contains("assign")
        || lower.contains("ticket")
        || lower.contains("refactor")
    {
        (
            vec![
                ReplyOption {
                    label: "最推荐".into(),
                    text: "Thanks! I'll pick it up once I've finished my current tickets 👍".into(),
                },
                ReplyOption {
                    label: "表达一下兴趣".into(),
                    text: "Sounds good! Happy to help clean things up. I'll start on it after my current tasks 💪".into(),
                },
                ReplyOption {
                    label: "想先确认范围".into(),
                    text: "Got it, thanks! I'll have a read through first and let you know if I have any questions on the scope 👍".into(),
                },
            ],
            vec![
                UsageNote {
                    term: "pick it up".into(),
                    note: "接手任务/开始做某件事的常见职场口语。".into(),
                },
                UsageNote {
                    term: "clean things up".into(),
                    note: "整理代码，是 refactor 的更口语化说法。".into(),
                },
                UsageNote {
                    term: "scope".into(),
                    note: "范围。重构类任务动手前先确认改哪些、不改哪些更稳妥。".into(),
                },
            ],
        )
    } else if lower.contains("review") || lower.contains("pr") || lower.contains("merge") {
        (
            vec![
                ReplyOption {
                    label: "最推荐".into(),
                    text: "Sure, I'll take a look shortly and leave comments 👍".into(),
                },
                ReplyOption {
                    label: "表示尽快处理".into(),
                    text: "On it! I'll review it today and follow up soon.".into(),
                },
                ReplyOption {
                    label: "稍后有空再看".into(),
                    text: "Thanks for the ping! I'll get around to reviewing it once I wrap up my current task.".into(),
                },
            ],
            vec![
                UsageNote {
                    term: "take a look".into(),
                    note: "看一眼/检查一下，非常自然的协作表达。".into(),
                },
                UsageNote {
                    term: "wrap up".into(),
                    note: "收尾、完成手头正在做的事情。".into(),
                },
            ],
        )
    } else if lower.contains("meeting") || lower.contains("call") || lower.contains("sync") {
        (
            vec![
                ReplyOption {
                    label: "最推荐".into(),
                    text: "Sounds good, that works for me 👍".into(),
                },
                ReplyOption {
                    label: "确认时间".into(),
                    text: "Sure! Could you confirm the time zone / calendar invite?".into(),
                },
                ReplyOption {
                    label: "改期商量".into(),
                    text: "I have a conflict then—would a bit later work for you?".into(),
                },
            ],
            vec![
                UsageNote {
                    term: "works for me".into(),
                    note: "对我来说没问题/时间合适。".into(),
                },
                UsageNote {
                    term: "have a conflict".into(),
                    note: "时间有冲突，比 I'm busy 更委婉专业。".into(),
                },
            ],
        )
    } else {
        (
            vec![
                ReplyOption {
                    label: "最推荐".into(),
                    text: "Got it, thanks for letting me know! 👍".into(),
                },
                ReplyOption {
                    label: "积极回应".into(),
                    text: "Sounds good! I'll keep you posted on any updates.".into(),
                },
                ReplyOption {
                    label: "礼貌确认".into(),
                    text: "Thanks! Just to confirm, is there anything urgent you need from my side?".into(),
                },
            ],
            vec![
                UsageNote {
                    term: "keep you posted".into(),
                    note: "有新进展随时同步你。".into(),
                },
                UsageNote {
                    term: "from my side".into(),
                    note: "我这边（需要配合/处理的事项）。".into(),
                },
            ],
        )
    };

    ReplyResult {
        summary: if translated_summary.is_empty() {
            "暂未获取译文，以下为通用职场回复模板。".into()
        } else {
            format!("对方的意思是：\"{translated_summary}\"")
        },
        suggestions,
        usage_notes,
        is_ai: false,
        fallback_reason: None,
    }
}

/// 生成英文/外语消息的中文意思理解、3 种风格回复建议与重点用法说明。
/// 若已配置 OpenAI 兼容 API Key 则调用大模型定制生成；否则使用免费翻译 + 场景模板兜底。
pub async fn generate_reply_suggestions(
    text: &str,
    cfg: &AppConfig,
) -> Result<ReplyResult, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("没有可用于生成回复建议的文本".to_string());
    }

    // 优先使用独立的「回复建议」接口配置，留空时自动复用视觉 OCR 接口配置
    let base_url = if !cfg.reply_base_url.trim().is_empty() {
        cfg.reply_base_url.trim().trim_end_matches('/')
    } else {
        cfg.ocr_base_url.trim().trim_end_matches('/')
    };
    let api_key = if !cfg.reply_api_key.trim().is_empty() {
        cfg.reply_api_key.trim()
    } else {
        cfg.ocr_api_key.trim()
    };
    let model = if !cfg.reply_model.trim().is_empty() {
        cfg.reply_model.trim()
    } else if !cfg.ocr_model.trim().is_empty() {
        cfg.ocr_model.trim()
    } else {
        "gpt-4o-mini"
    };
    let mut fallback_reason: Option<String> = None;
    let validated = if base_url.is_empty() {
        None
    } else {
        match validate_api_base_url(base_url) {
            Ok(v) => Some(v),
            Err(e) => {
                fallback_reason = Some(e);
                None
            }
        }
    };
    let is_local = validated.as_ref().map(|(_, local)| *local).unwrap_or(false);

    if let Some((ref valid_base, _)) = validated.as_ref().filter(|(_, local)| !api_key.is_empty() || *local) {
        let client = http_client()?;
        let endpoint = format!("{valid_base}/chat/completions");
        let detected_reply_lang = guess_script_lang(trimmed, "en");
        let lang_hint = match detected_reply_lang {
            "zh-CN" | "zh-TW" => "中文（与原文一致）",
            "ja" => "日文 / Japanese（与原文一致，严禁输出中文回复）",
            "ko" => "韩文 / Korean（与原文一致，严禁输出中文回复）",
            "ru" => "俄文 / Russian（与原文一致，严禁输出中文回复）",
            _ => "与原文完全相同的语言（例如原文是英文则必须用英文回复，原文是法语/西语/德语则用对应语言回复，严禁翻译成中文）",
        };
        let system_prompt = "你是一个专业的跨国团队职场沟通助手。现在你扮演【收件人】，正在回复【同事】发来的消息（Slack / 邮件）。\
请严格只输出一个 JSON 对象，不要包含 Markdown 代码块或任何多余文字，格式如下：\
{\"summary\":\"用简明自然的中文概括对方意思\",\"suggestions\":[{\"label\":\"最推荐\",\"text\":\"直接回给对方的消息\"},{\"label\":\"贴合场景的短标签\",\"text\":\"另一种语气\"},{\"label\":\"贴合场景的短标签\",\"text\":\"第三种语气\"}],\"usageNotes\":[{\"term\":\"原文关键词或短语\",\"note\":\"简洁中文用法说明\"}]}。\
【硬性要求】\n\
1. 绝对严禁复述或照抄对方原文！你是在回复对方，不是在重复对方说的话。\n\
2. 3 条回复的 label 要根据消息场景自然拟定（2~6 个汉字，如：最推荐 / 简短随意 / 更热情 / 积极接手 / 确认细节 / 婉拒），不要死板套用无关标签。\n\
3. summary 和 usageNotes.note 使用中文；suggestions[].text 必须直接用对方原文的原始语言撰写（英文回英文、日文回日文等），绝不要把回复翻译成中文。\n\
4. usageNotes 提供 2~4 条原文中值得学习的表达。\n\
【示例】若对方发：\"I'm off guys! See you tomorrow\"\n\
正确输出示例：{\"summary\":\"同事表示今天下班了，明天见。\",\"suggestions\":[{\"label\":\"最推荐\",\"text\":\"See you tomorrow! Have a good evening! 👋\"},{\"label\":\"简短随意\",\"text\":\"Bye! See ya tomorrow!\"},{\"label\":\"更热情\",\"text\":\"Have a great night, rest well! Catch you tomorrow 😊\"}],\"usageNotes\":[{\"term\":\"I'm off\",\"note\":\"我下班了/先走了，非常地道的口语表达。\"}]}";
        let user_prompt = format!(
            "对方发来的原文：\n{trimmed}\n\n请按 JSON 格式返回。注意：suggestions[].text 必须使用：{lang_hint}。"
        );

        let payload = json!({
            "model": model,
            "temperature": 0.4,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ]
        });

        let mut req = client
            .post(&endpoint)
            .timeout(Duration::from_secs(20))
            .json(&payload);
        if !api_key.is_empty() {
            req = req.bearer_auth(api_key);
        }

        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    if let Ok(body) = resp.json::<Value>().await {
                        if let Some(raw) = body
                            .pointer("/choices/0/message/content")
                            .and_then(|v| v.as_str())
                        {
                            let cleaned = raw
                                .trim()
                                .trim_start_matches("```json")
                                .trim_start_matches("```")
                                .trim_end_matches("```")
                                .trim();
                            if let Ok(parsed) = serde_json::from_str::<Value>(cleaned) {
                                let summary = parsed
                                    .get("summary")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_string();
                                let suggestions = parsed
                                    .get("suggestions")
                                    .and_then(|v| v.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|item| {
                                                let label = item
                                                    .get("label")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("建议")
                                                    .trim()
                                                    .to_string();
                                                let text = item
                                                    .get("text")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("")
                                                    .trim()
                                                    .to_string();
                                                if text.is_empty() {
                                                    None
                                                } else {
                                                    Some(ReplyOption { label, text })
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default();
                                let usage_notes = parsed
                                    .get("usageNotes")
                                    .and_then(|v| v.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|item| {
                                                let term = item
                                                    .get("term")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("")
                                                    .trim()
                                                    .to_string();
                                                let note = item
                                                    .get("note")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("")
                                                    .trim()
                                                    .to_string();
                                                if term.is_empty() || note.is_empty() {
                                                    None
                                                } else {
                                                    Some(UsageNote { term, note })
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default();
                                if !suggestions.is_empty() {
                                    return Ok(ReplyResult {
                                        summary,
                                        suggestions,
                                        usage_notes,
                                        is_ai: true,
                                        fallback_reason: None,
                                    });
                                }
                                fallback_reason = Some("AI 返回的 JSON 缺少 suggestions 字段".into());
                            } else {
                                fallback_reason = Some("AI 返回内容无法解析为 JSON".into());
                            }
                        } else {
                            fallback_reason = Some("AI 响应缺少 message.content".into());
                        }
                    } else {
                        fallback_reason = Some("解析 AI 响应 JSON 失败".into());
                    }
                } else {
                    fallback_reason = Some(format!(
                        "AI 接口 ({model}) 返回 HTTP {status}，请检查模型名或 API Key"
                    ));
                }
            }
            Err(e) => {
                fallback_reason = Some(if is_local {
                    format!("无法连接本地 Ollama ({base_url})，请确认已启动并拉取 {model}")
                } else {
                    format!("AI 接口请求失败：{e}")
                });
            }
        }
    }

    // 未配置 AI Key 或请求失败时，回退为免费翻译 + 场景模板
    let summary_text = match translate_text(cfg, trimmed, "auto", "zh-CN", None).await {
        Ok(res) => res.translated_text,
        Err(_) => String::new(),
    };
    let mut fallback = build_fallback_replies(trimmed, summary_text);
    fallback.fallback_reason = fallback_reason;
    Ok(fallback)
}
