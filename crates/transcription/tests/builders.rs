//! Tests for `is_audio_mime`, `build_tts_provider` and `build_provider`.
//!
//! The builders are checked through the request the built provider sends.

use std::collections::HashMap;

use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Match, Mock, MockServer, Request, ResponseTemplate};

use assistant_core::Secret;
use assistant_core::types::llm::{LlmConfig, LlmProviderKind};
use assistant_core::types::transcription::{
    TranscriptionConfig, TranscriptionProviderKind, TtsConfig, TtsProviderKind,
};
use assistant_transcription::{
    TranscriptionRequest, TtsRequest, build_provider, build_tts_provider, is_audio_mime,
};

#[test]
fn is_audio_mime_accepts_common_audio_types() {
    assert!(is_audio_mime("audio/ogg"));
    assert!(is_audio_mime("audio/mp4"));
    assert!(is_audio_mime("audio/mpeg"));
    assert!(is_audio_mime("audio/wav"));
    assert!(is_audio_mime("audio/webm"));
}

#[test]
fn is_audio_mime_accepts_voice_note_and_video_containers() {
    for mime in [
        "audio/amr",
        "audio/amr-wb",
        "audio/3gpp",
        "audio/3gpp2",
        "audio/x-caf",
        "audio/aiff",
        "audio/x-aiff",
        "audio/wave",
        "video/mp4",
        "video/webm",
        "video/quicktime",
    ] {
        assert!(is_audio_mime(mime), "{mime}");
    }
}

#[test]
fn is_audio_mime_ignores_parameters_and_case() {
    assert!(is_audio_mime("audio/ogg; codecs=opus"));
    assert!(is_audio_mime("Audio/OGG"));
    assert!(!is_audio_mime("video/x-matroska"));
    assert!(!is_audio_mime("audio/mpegurl"), "a playlist is not audio");
}

#[test]
fn is_audio_mime_rejects_non_audio() {
    assert!(!is_audio_mime("text/plain"));
    assert!(!is_audio_mime("image/png"));
    assert!(!is_audio_mime("application/pdf"));
    assert!(!is_audio_mime(""));
}

// ── build_tts_provider ─────────────────────────────────────────────────────

#[tokio::test]
async fn build_tts_openai_sends_the_configured_key_model_and_voice() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/audio/speech"))
        .and(header("authorization", "Bearer sk-test"))
        .and(body_partial_json(serde_json::json!({
            "model": "tts-1-hd",
            "voice": "onyx",
        })))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"audio".to_vec()))
        .mount(&server)
        .await;
    let config = TtsConfig {
        api_key: Some("sk-test".into()),
        base_url: Some(server.uri()),
        model: Some("tts-1-hd".to_string()),
        voice: Some("onyx".to_string()),
        ..tts(TtsProviderKind::OpenAI)
    };
    assert_eq!(speak(&config).await, b"audio");
}

// NOTE: A "missing api key returns error" path exists for OpenAI/Deepgram
// but is environment-dependent (the function falls back to OPENAI_API_KEY /
// DEEPGRAM_API_KEY env vars). Testing those requires clearing the env
// in a single-threaded section, which is racy across `cargo test`'s
// parallel runner. The happy-path test above exercises the bulk of the
// branch; the env-fallback line is intentionally not asserted here.

#[tokio::test]
async fn build_tts_deepgram_sends_the_configured_key_and_language_voice() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/speak"))
        .and(header("authorization", "Token dg-test"))
        .and(query_param("model", "aura-custom-en"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"audio".to_vec()))
        .mount(&server)
        .await;
    let config = TtsConfig {
        api_key: Some("dg-test".into()),
        base_url: Some(server.uri()),
        voices: HashMap::from([("en".to_string(), "aura-custom-en".to_string())]),
        ..tts(TtsProviderKind::Deepgram)
    };
    assert_eq!(speak(&config).await, b"audio");
}

/// Builds the configured provider and returns the audio for one sentence.
async fn speak(config: &TtsConfig) -> Vec<u8> {
    let provider = build_tts_provider(config, &LlmConfig::default())
        .await
        .unwrap();
    let request = TtsRequest {
        text: "The weather is nice and I would like to go for a walk today.".to_string(),
        voice: None,
        format: None,
        speed: None,
    };
    provider.synthesize(request).await.unwrap().audio_data
}

// Deepgram env-fallback path intentionally not asserted (same env-race
// constraint as the OpenAI variant above).

fn tts(provider: TtsProviderKind) -> TtsConfig {
    TtsConfig {
        provider,
        api_key: None,
        base_url: None,
        model: None,
        voice: None,
        voices: HashMap::new(),
        format: None,
        speed: None,
        instructions: None,
        pcm_sample_rate: None,
    }
}

#[tokio::test]
async fn build_tts_openrouter_reuses_the_llm_key_and_reads_the_catalog() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/audio/speech/models/openai/gpt-4o-mini-tts"))
        .and(header("authorization", "Bearer sk-or-chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "output_modalities": [{"type": "speech", "supported_parameters": {
                "response_format": {"type": "enum", "values": ["mp3"]},
                "voice": {"type": "enum", "values": ["alloy"]},
            }}],
        })))
        .expect(1)
        .mount(&server)
        .await;
    let config = TtsConfig {
        base_url: Some(server.uri()),
        ..tts(TtsProviderKind::OpenRouter)
    };
    let llm = LlmConfig {
        provider: LlmProviderKind::OpenRouter,
        api_key: Some(Secret::new("sk-or-chat")),
        ..LlmConfig::default()
    };

    let provider = build_tts_provider(&config, &llm).await.unwrap();
    assert_eq!(provider.name(), "openrouter");
}

#[test]
fn build_tts_openrouter_without_a_key_names_openrouter() {
    run_without_openrouter_key("tts_openrouter_without_a_key_child");
}

#[tokio::test]
#[ignore = "run by build_tts_openrouter_without_a_key_names_openrouter without OPENROUTER_API_KEY"]
async fn tts_openrouter_without_a_key_child() {
    if std::env::var_os("OPENROUTER_API_KEY").is_some() {
        eprintln!("skipped: OPENROUTER_API_KEY is set");
        return;
    }
    let err = build_tts_provider(&tts(TtsProviderKind::OpenRouter), &LlmConfig::default())
        .await
        .err()
        .expect("must error");
    assert!(err.to_string().contains("OpenRouter"), "{err}");
}

#[tokio::test]
async fn build_tts_rejects_pcm_as_the_configured_format() {
    let config = TtsConfig {
        api_key: Some("sk-test".into()),
        format: Some(assistant_core::types::transcription::TtsFormat::Pcm),
        ..tts(TtsProviderKind::OpenAI)
    };
    let err = build_tts_provider(&config, &LlmConfig::default())
        .await
        .err()
        .expect("must error");
    assert!(err.to_string().contains("pcm"), "{err}");
}

#[tokio::test]
async fn build_tts_deepgram_rejects_formats_other_than_mp3() {
    let config = TtsConfig {
        api_key: Some("dg-test".into()),
        format: Some(assistant_core::types::transcription::TtsFormat::Ogg),
        ..tts(TtsProviderKind::Deepgram)
    };
    let err = build_tts_provider(&config, &LlmConfig::default())
        .await
        .err()
        .expect("must error");
    assert!(err.to_string().contains("format"), "{err}");
}

// ── build_provider (transcription) ─────────────────────────────────────────

#[tokio::test]
async fn build_transcription_whisper_sends_the_configured_key_and_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/audio/transcriptions"))
        .and(header("authorization", "Bearer sk-test"))
        .and(uploads_model("whisper-custom"))
        .respond_with(transcript())
        .mount(&server)
        .await;
    let config = TranscriptionConfig {
        base_url: Some(server.uri()),
        model: Some("whisper-custom".into()),
        ..transcription(TranscriptionProviderKind::Whisper, Some("sk-test"))
    };
    assert_eq!(transcribe(&config, &LlmConfig::default()).await, "hello");
}

fn transcription(
    provider: TranscriptionProviderKind,
    api_key: Option<&str>,
) -> TranscriptionConfig {
    TranscriptionConfig {
        provider,
        api_key: api_key.map(Into::into),
        base_url: None,
        model: None,
        language: None,
        prompt: None,
        max_chunk_secs: None,
    }
}

/// Matches an upload that names `model`. The audio makes the body invalid
/// UTF-8, which `body_string_contains` never matches.
fn uploads_model(model: &'static str) -> impl Match {
    move |request: &Request| String::from_utf8_lossy(&request.body).contains(model)
}

fn transcript() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({ "text": "hello" }))
}

/// Builds the configured provider and returns its transcript of a short WAV.
async fn transcribe(config: &TranscriptionConfig, llm: &LlmConfig) -> String {
    let provider = build_provider(config, llm).await.unwrap();
    let request = TranscriptionRequest {
        audio_data: silent_wav(),
        mime_type: "audio/wav".to_string(),
        filename: None,
        language: None,
    };
    provider.transcribe(request).await.unwrap().text
}

/// A tenth of a second of 16 kHz mono silence.
fn silent_wav() -> Vec<u8> {
    let samples = vec![0u8; 3200];
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&16_000u32.to_le_bytes());
    wav.extend_from_slice(&32_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

// Whisper env-fallback path intentionally not asserted.

#[tokio::test]
async fn build_transcription_ollama_uses_the_configured_server_and_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/audio/transcriptions"))
        .and(uploads_model("whisper-custom"))
        .respond_with(transcript())
        .mount(&server)
        .await;
    let config = TranscriptionConfig {
        base_url: Some(server.uri()),
        model: Some("whisper-custom".into()),
        ..transcription(TranscriptionProviderKind::Ollama, None)
    };
    assert_eq!(transcribe(&config, &LlmConfig::default()).await, "hello");
}

#[tokio::test]
async fn build_transcription_deepgram_sends_the_configured_key_and_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/listen"))
        .and(header("authorization", "Token dg-test"))
        .and(query_param("model", "nova-custom"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "results": { "channels": [{ "alternatives": [{ "transcript": "hello" }] }] }
        })))
        .mount(&server)
        .await;
    let config = TranscriptionConfig {
        base_url: Some(server.uri()),
        model: Some("nova-custom".into()),
        ..transcription(TranscriptionProviderKind::Deepgram, Some("dg-test"))
    };
    assert_eq!(transcribe(&config, &LlmConfig::default()).await, "hello");
}

// Deepgram transcription env-fallback path intentionally not asserted.

/// Runs the ignored test `child` in a copy of this test binary whose
/// environment has no `OPENROUTER_API_KEY`, so no test changes the shared
/// process environment.
fn run_without_openrouter_key(child: &str) {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([child, "--exact", "--ignored", "--nocapture"])
        .env_remove("OPENROUTER_API_KEY")
        .status()
        .unwrap();
    assert!(status.success(), "{child} failed in its child process");
}

fn openrouter_transcription(api_key: Option<&str>) -> TranscriptionConfig {
    TranscriptionConfig {
        provider: TranscriptionProviderKind::OpenRouter,
        api_key: api_key.map(Into::into),
        base_url: None,
        model: None,
        language: Some("de".into()),
        prompt: None,
        max_chunk_secs: Some(120),
    }
}

#[tokio::test]
async fn build_transcription_openrouter_reuses_the_llm_key() {
    let llm = LlmConfig {
        provider: LlmProviderKind::OpenRouter,
        api_key: Some(Secret::new("sk-or-chat")),
        ..LlmConfig::default()
    };
    let provider = build_provider(&openrouter_transcription(None), &llm)
        .await
        .unwrap();
    assert_eq!(provider.name(), "openrouter");
    assert!(
        provider.accepted_formats().is_some(),
        "wrapped so other formats are converted"
    );
}

#[tokio::test]
async fn build_transcription_openrouter_prefers_its_own_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer sk-or-stt"))
        .respond_with(transcript())
        .mount(&server)
        .await;
    let config = TranscriptionConfig {
        base_url: Some(server.uri()),
        ..openrouter_transcription(Some("sk-or-stt"))
    };
    let llm = LlmConfig {
        provider: LlmProviderKind::OpenRouter,
        api_key: Some(Secret::new("sk-or-chat")),
        ..LlmConfig::default()
    };
    assert_eq!(transcribe(&config, &llm).await, "hello");
}

#[test]
fn build_transcription_openrouter_without_a_key_names_openrouter() {
    run_without_openrouter_key("transcription_openrouter_without_a_key_child");
}

#[tokio::test]
#[ignore = "run by build_transcription_openrouter_without_a_key_names_openrouter without OPENROUTER_API_KEY"]
async fn transcription_openrouter_without_a_key_child() {
    if std::env::var_os("OPENROUTER_API_KEY").is_some() {
        eprintln!("skipped: OPENROUTER_API_KEY is set");
        return;
    }
    let llm = LlmConfig {
        provider: LlmProviderKind::Anthropic,
        ..LlmConfig::default()
    };
    let err = build_provider(&openrouter_transcription(None), &llm)
        .await
        .err()
        .expect("must error");
    assert!(err.to_string().contains("OpenRouter"), "{err}");
}
