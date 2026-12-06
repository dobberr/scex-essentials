//! Styled `[SCEX]` text components, clickable chat buttons, and formatting helpers.

use mod_api::text::{TextClick, TextHover, TextStyle};
use mod_api::{CommandSource, ServerHost, Text};

pub const COLOR_BRAND_BRACKET: &str = "#38BDF8";
pub const COLOR_BRAND_NAME: &str = "#22D3EE";
pub const COLOR_MUTED: &str = "#94A3B8";
pub const COLOR_INFO: &str = "#E2E8F0";
pub const COLOR_SUCCESS: &str = "#4ADE80";
pub const COLOR_WARN: &str = "#FBBF24";
pub const COLOR_ERROR: &str = "#F87171";
pub const COLOR_ACCENT: &str = "#A78BFA";
pub const COLOR_HIGHLIGHT: &str = "#FDE047";

/// Make a `TextStyle` with just a colour.
pub fn style_color(color: &str) -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    style
}

/// Make a bold `TextStyle` with a colour.
pub fn style_bold(color: &str) -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    style.bold = Some(true);
    style
}

/// Literal text with a colour.
pub fn colored(text: impl Into<String>, color: &str) -> Text {
    Text::literal(text).with_style(style_color(color))
}

/// Bold literal text with a colour.
pub fn bold(text: impl Into<String>, color: &str) -> Text {
    Text::literal(text).with_style(style_bold(color))
}

/// Build the `[SCEX] » ` prefix component.
pub fn prefix(brand: &str) -> Text {
    Text::literal("")
        .append(colored("[", COLOR_BRAND_BRACKET))
        .append(bold(brand, COLOR_BRAND_NAME))
        .append(colored("] ", COLOR_BRAND_BRACKET))
}

/// Informational message line.
pub fn info(brand: &str, message: impl Into<String>) -> Text {
    prefix(brand).append(colored(message, COLOR_INFO))
}

/// Success message line.
pub fn success(brand: &str, message: impl Into<String>) -> Text {
    prefix(brand).append(colored(message, COLOR_SUCCESS))
}

/// Warning message line.
pub fn warn(brand: &str, message: impl Into<String>) -> Text {
    prefix(brand).append(colored(message, COLOR_WARN))
}

/// Error message line.
pub fn error(brand: &str, message: impl Into<String>) -> Text {
    prefix(brand).append(colored(message, COLOR_ERROR))
}

/// Clickable button that executes `command` (e.g. `"/tpaccept Alice"`) on click.
pub fn run_button(
    label: impl Into<String>,
    color: &str,
    command: impl Into<String>,
    hover: impl Into<String>,
) -> Text {
    let mut style = style_bold(color);
    style.click = Some(TextClick::RunCommand(command.into()));
    style.hover = Some(TextHover::Text(Box::new(colored(hover, COLOR_INFO))));
    Text::literal(label).with_style(style)
}

/// Clickable button that fills `command` into the chat box on click.
pub fn suggest_button(
    label: impl Into<String>,
    color: &str,
    command: impl Into<String>,
    hover: impl Into<String>,
) -> Text {
    let mut style = style_color(color);
    style.underlined = Some(true);
    style.click = Some(TextClick::SuggestCommand(command.into()));
    style.hover = Some(TextHover::Text(Box::new(colored(hover, COLOR_INFO))));
    Text::literal(label).with_style(style)
}

/// Deliver feedback to whichever command source invoked a mod command.
pub fn reply(host: &mut dyn ServerHost, source: &CommandSource, line: Text) {
    match source {
        CommandSource::Player { player, .. } => {
            let _ = player.tell(host, line);
        }
        _ => {
            let _ = host.commands().feedback(line);
        }
    }
}

/// Format a UUID (`u128`) in canonical hyphenated lowercase 8-4-4-4-12 form.
pub fn format_uuid(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Parse either hyphenated or bare 32-hex UUID string.
pub fn parse_uuid(text: &str) -> Option<u128> {
    let cleaned: String = text.trim().chars().filter(|c| *c != '-').collect();
    if cleaned.len() != 32 || !cleaned.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&cleaned, 16).ok()
}

/// Format seconds in a concise human-readable duration.
pub fn format_duration_secs(total_secs: u64) -> String {
    if total_secs == 0 {
        return "0s".to_owned();
    }
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;

    let mut parts = Vec::with_capacity(4);
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if mins > 0 {
        parts.push(format!("{mins}m"));
    }
    if secs > 0 && days == 0 {
        parts.push(format!("{secs}s"));
    }
    parts.join(" ")
}

/// Human-friendly English label for dimensions.
pub fn dimension_label(dimension: &str) -> &str {
    match dimension {
        "minecraft:overworld" => "Overworld",
        "minecraft:the_nether" => "Nether",
        "minecraft:the_end" => "End",
        other => other,
    }
}

/// Current time in seconds, used for mute expiry and `/seen` timestamps.
///
/// Natively this is the real Unix time. The WASM sandbox has no wall clock
/// (`SystemTime::now` panics there), so it reads a clock fed from the world's
/// game time by [`set_clock_from_game_time`]: monotonic and saved with the world.
pub fn unix_now_secs() -> u64 {
    #[cfg(target_family = "wasm")]
    {
        return WASM_CLOCK_SECS.load(std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(not(target_family = "wasm"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

#[cfg(target_family = "wasm")]
static WASM_CLOCK_SECS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Feed the sandbox clock from the world's game time, in ticks (20 per second).
pub fn set_clock_from_game_time(game_ticks: i64) {
    #[cfg(target_family = "wasm")]
    {
        WASM_CLOCK_SECS.store(
            (game_ticks.max(0) as u64) / 20,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = game_ticks;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_roundtrip_hyphenated_and_bare() {
        let id: u128 = 0x069a79f4_44e9_4726_a5be_fca90e38aaf5;
        let text = format_uuid(id);
        assert_eq!(text, "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(parse_uuid(&text), Some(id));
        assert_eq!(parse_uuid("069a79f444e94726a5befca90e38aaf5"), Some(id));
        assert_eq!(parse_uuid("not-a-uuid"), None);
    }

    #[test]
    fn duration_formats_cleanly() {
        assert_eq!(format_duration_secs(0), "0s");
        assert_eq!(format_duration_secs(45), "45s");
        assert_eq!(format_duration_secs(125), "2m 5s");
        assert_eq!(format_duration_secs(3661), "1h 1m 1s");
        assert_eq!(format_duration_secs(90060), "1d 1h 1m");
    }
}
