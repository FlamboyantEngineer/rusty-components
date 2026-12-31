//! What the voice bar says of a session (RC-CHAT-VOICE-3.3, 3.4).

use super::{ChatVoiceMetrics, ChatVoiceMicrophone, ChatVoiceState, ChatVoiceStatus};
use crate::strings;

/// What the microphone does, where that is worth saying.
fn microphone(microphone: ChatVoiceMicrophone) -> Option<&'static str> {
    match microphone {
        ChatVoiceMicrophone::Off => Some("Microphone off"),
        ChatVoiceMicrophone::Requesting => Some("Waiting for microphone permission\u{2026}"),
        ChatVoiceMicrophone::Capturing => None,
        ChatVoiceMicrophone::Muted => Some("Microphone muted"),
        ChatVoiceMicrophone::Denied => Some("Microphone access was refused"),
        ChatVoiceMicrophone::Missing => Some("No microphone found"),
    }
}

/// Whether the session cannot hear the reader for a reason they have to see to.
pub(super) fn needs_microphone(status: &ChatVoiceStatus) -> bool {
    status.state.is_active()
        && matches!(
            status.microphone,
            ChatVoiceMicrophone::Denied | ChatVoiceMicrophone::Missing
        )
}

/// Why the microphone cannot be muted: it does not hear anyway.
pub(super) fn closed_microphone(status: &ChatVoiceStatus) -> &'static str {
    microphone(status.microphone).unwrap_or(strings::VOICE_NOT_CONNECTED)
}

/// The bar's line. `speaking` adds who speaks, which is for the eye: it changes too often to be
/// read out over the very voices it is about.
pub(super) fn headline(status: &ChatVoiceStatus, speaking: bool) -> String {
    let microphone = microphone(status.microphone);
    let state = match status.state {
        ChatVoiceState::Off => return "Voice is off".to_owned(),
        ChatVoiceState::Ending => return "Ending voice\u{2026}".to_owned(),
        ChatVoiceState::Disconnected => return "Voice disconnected".to_owned(),
        ChatVoiceState::Failed => return "Voice stopped".to_owned(),
        ChatVoiceState::Connecting => {
            let waits = status.microphone != ChatVoiceMicrophone::Off;
            let shown = microphone.filter(|_| waits);
            return shown.unwrap_or("Connecting voice\u{2026}").to_owned();
        }
        ChatVoiceState::Reconnecting => "Reconnecting voice\u{2026}",
        ChatVoiceState::Standby => "On standby",
        ChatVoiceState::Live => {
            let hears = status.microphone == ChatVoiceMicrophone::Capturing;
            match (
                speaking && status.user_speaking && hears,
                speaking && status.assistant_speaking,
            ) {
                (true, true) => "You and the assistant are speaking",
                (true, false) => "You are speaking",
                (false, true) => "The assistant is speaking",
                (false, false) => match microphone {
                    Some(note) => return note.to_owned(),
                    None => "Listening",
                },
            }
        }
    };
    match microphone {
        Some(note) => format!("{state} \u{b7} {note}"),
        None => state.to_owned(),
    }
}

/// What is shared besides the voice.
pub(super) fn shared(status: &ChatVoiceStatus) -> Vec<&'static str> {
    let shared = [
        (status.camera, strings::VOICE_CAMERA_SHARED),
        (status.screen_share, strings::VOICE_SCREEN_SHARED),
    ];
    shared
        .into_iter()
        .filter_map(|(on, words)| on.then_some(words))
        .collect()
}

/// What a screen reader hears when it changes: the state, the microphone, what is shared and what
/// went wrong, never a level or who speaks.
pub(super) fn announcement(status: &ChatVoiceStatus) -> String {
    let mut words = vec![headline(status, false)];
    words.extend(shared(status).into_iter().map(str::to_owned));
    if status.speaker_muted {
        words.push("Speaker muted".to_owned());
    }
    words.extend(status.error.clone());
    words.join(". ")
}

/// Seconds as a clock: 2:05, 1:02:05.
fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The estimate as it reads, with more digits while it is small.
fn cost(metrics: &ChatVoiceMetrics) -> Option<String> {
    let cost = metrics
        .cost
        .as_ref()
        .filter(|cost| cost.amount.is_finite())?;
    let digits = if cost.amount.abs() < 0.1 { 4 } else { 2 };
    let amount = format!("{:.digits$}", cost.amount);
    Some(strings::voice_cost(&amount, &cost.currency))
}

fn times(metrics: &ChatVoiceMetrics) -> impl Iterator<Item = String> {
    let times = [
        (metrics.active_seconds, "active"),
        (metrics.standby_seconds, "standby"),
    ];
    times
        .into_iter()
        .filter_map(|(seconds, name)| Some((seconds.filter(|s| s.is_finite())?, name)))
        .map(|(seconds, name)| format!("{} {name}", clock(seconds)))
}

/// What the session used, on a line: the times and the estimate, as far as they are known.
pub(super) fn usage_line(metrics: &ChatVoiceMetrics) -> Option<String> {
    let known: Vec<String> = times(metrics).chain(cost(metrics)).collect();
    (!known.is_empty()).then(|| known.join(" \u{b7} "))
}

/// Everything known of what the session used, a line each.
pub(super) fn usage_details(metrics: &ChatVoiceMetrics) -> Vec<String> {
    let audio = (metrics.input_audio_tokens, metrics.output_audio_tokens);
    let text = (metrics.input_text_tokens, metrics.output_text_tokens);
    let note = metrics.cost.as_ref().and_then(|cost| cost.note.clone());
    times(metrics)
        .chain(strings::voice_tokens("Audio", audio.0, audio.1))
        .chain(strings::voice_tokens("Text", text.0, text.1))
        .chain(
            metrics
                .other
                .iter()
                .map(|(name, value)| format!("{name}: {value}")),
        )
        .chain(cost(metrics))
        .chain(note)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChatVoiceCost;

    // RC-CHAT-VOICE-3.4: only what is known shows, and a cost is called an estimate.
    #[test]
    fn usage_says_only_what_is_known() {
        assert_eq!(usage_line(&ChatVoiceMetrics::default()), None);
        let metrics = ChatVoiceMetrics {
            active_seconds: Some(3725.9),
            standby_seconds: Some(5.0),
            input_audio_tokens: Some(12_000),
            cost: Some(ChatVoiceCost {
                amount: 0.0123,
                currency: "USD".to_owned(),
                note: Some("At the listed rates".to_owned()),
            }),
            ..ChatVoiceMetrics::default()
        };
        assert_eq!(
            usage_line(&metrics).as_deref(),
            Some("1:02:05 active \u{b7} 0:05 standby \u{b7} Estimate 0.0123 USD")
        );
        assert_eq!(
            usage_details(&metrics),
            [
                "1:02:05 active",
                "0:05 standby",
                "Audio tokens: 12,000 in",
                "Estimate 0.0123 USD",
                "At the listed rates"
            ]
        );
    }

    // RC-CHAT-VOICE-3.6: who speaks is never part of what is read out.
    #[test]
    fn announcements_leave_out_who_speaks() {
        let mut status = ChatVoiceStatus {
            state: ChatVoiceState::Live,
            microphone: ChatVoiceMicrophone::Capturing,
            ..ChatVoiceStatus::default()
        };
        let quiet = announcement(&status);
        status.user_speaking = true;
        status.assistant_speaking = true;
        status.input_level = 0.8;
        assert_eq!(announcement(&status), quiet);
        assert_eq!(
            headline(&status, true),
            "You and the assistant are speaking"
        );
        status.microphone = ChatVoiceMicrophone::Muted;
        assert_eq!(
            headline(&status, true),
            "The assistant is speaking \u{b7} Microphone muted"
        );
        assert_eq!(announcement(&status), "Microphone muted");
    }
}
